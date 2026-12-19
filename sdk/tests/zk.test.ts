import { Address, rpc, StrKey, xdr } from "@stellar/stellar-sdk";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ComplianceClient } from "../src/client.js";
import { ComplianceError, mapContractError, ZkVerifierError } from "../src/errors.js";
import {
  encodeZkProof,
  encodeZkVerifyingKey,
  ZkVerifierClient,
  zkSubjectBinding,
} from "../src/zk.js";
import type { SnarkjsProof, ZkProofSubmission } from "../src/zk.js";
import {
  bool,
  builtInvocation,
  COMPLIANCE_ID,
  configWith,
  fails,
  HOLDER,
  invocation,
  none,
  OTHER_KP,
  SIGNER,
  SIGNER_SECRET,
  stubSimulation,
  stubWritePath,
  succeeds,
  u32,
} from "./helpers.js";

const VERIFIER_ID = StrKey.encodeContract(Buffer.alloc(32, 11));
const config = configWith(
  { zkVerifier: VERIFIER_ID, compliance: COMPLIANCE_ID },
  SIGNER_SECRET,
);

const submission: ZkProofSubmission = {
  proof: new Uint8Array(256).fill(1),
  publicInputs: [1, 2, 3, 4, 5].map((n) => new Uint8Array(32).fill(n)),
};

/** The BN254 G2 generator as snarkjs writes it: each coordinate real part first. */
const G2 = [
  [
    "10857046999023057135944570762232829481370756359578518086990519993285655852781",
    "11559732032986387107991004021392285783925812861821192530917403151452391805634",
  ],
  [
    "8495653923123431417604973247489272438418190587263600148770280649306958101930",
    "4082367875863433681332203403145435568316851327593401208105741076214120093531",
  ],
  ["1", "0"],
];
const G1 = ["1", "2", "1"];
const SNARKJS_PROOF: SnarkjsProof = { pi_a: G1, pi_b: G2, pi_c: G1 };

/**
 * The same point in the contract's encoding, copied from `G2_GENERATOR` in
 * `contracts/zk-verifier/src/testutils.rs`.
 */
const G2_HOST_HEX =
  "198e9393920d483a7260bfb731fb5d25f1aa493335a9e71297e485b7aef312c2" +
  "1800deef121f1e76426a00665e5c4479674322d4f75edadd46debd5cd992f6ed" +
  "090689d0585ff075ec9e99ad690c3395bc4b313370b38ef355acdadcd122975b" +
  "12c85ea5db8c6deb4aab71808dcb408fe3d1e7690c43d37b4ce6cc0166fa7daa";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("encodeZkProof", () => {
  it("writes A, B and C with G2 coordinates imaginary part first", () => {
    const { proof, publicInputs } = encodeZkProof(SNARKJS_PROOF, ["1", "2", "3", "4", 5n]);
    const hex = Buffer.from(proof).toString("hex");
    const g1Hex = `${"0".repeat(63)}1${"0".repeat(63)}2`;
    expect(hex).toBe(g1Hex + G2_HOST_HEX + g1Hex);
    expect(publicInputs.map((i) => BigInt(`0x${Buffer.from(i).toString("hex")}`))).toEqual([
      1n,
      2n,
      3n,
      4n,
      5n,
    ]);
  });

  it("rejects the wrong number of public signals", () => {
    expect(() => encodeZkProof(SNARKJS_PROOF, ["1"])).toThrow(/Expected 5 public signals/);
  });

  it("rejects a signal at the scalar field modulus", () => {
    const modulus =
      "21888242871839275222246405745257275088548364400416034343698204186575808495617";
    expect(() => encodeZkProof(SNARKJS_PROOF, [modulus, "1", "1", "1", "1"])).toThrow(
      /publicSignals\[0\] is not a canonical field element/,
    );
  });

  it("rejects a projective point that is not affine", () => {
    const bad = { ...SNARKJS_PROOF, pi_a: ["1", "2", "7"] };
    expect(() => encodeZkProof(bad, ["1", "1", "1", "1", "1"])).toThrow(/pi_a is not an affine/);
  });

  it("rejects a missing coordinate", () => {
    const bad = { ...SNARKJS_PROOF, pi_c: ["1"] };
    expect(() => encodeZkProof(bad, ["1", "1", "1", "1", "1"])).toThrow(/pi_c.y is missing/);
  });
});

describe("encodeZkVerifyingKey", () => {
  const key = {
    vk_alpha_1: G1,
    vk_beta_2: G2,
    vk_gamma_2: G2,
    vk_delta_2: G2,
    IC: [G1, G1, G1, G1, G1, G1],
  };

  it("encodes points at the contract's widths", () => {
    const encoded = encodeZkVerifyingKey(key);
    expect(encoded.alpha).toHaveLength(64);
    expect(Buffer.from(encoded.beta).toString("hex")).toBe(G2_HOST_HEX);
    expect(encoded.ic).toHaveLength(6);
  });

  it("rejects the wrong number of IC points", () => {
    expect(() => encodeZkVerifyingKey({ ...key, IC: [G1] })).toThrow(/Expected 6 IC points/);
  });
});

describe("zkSubjectBinding", () => {
  // Both values were produced by the contract's `binding_of`.
  it.each([
    [
      HOLDER,
      "003ddb318f9a5a1fdbee23273891a037ed056a5fb56267c97da7750dad495830",
    ],
    [
      COMPLIANCE_ID,
      "00506b56987276f11f19f9686120f2e9d3ffd64927fae51e19fa8bb0511582c6",
    ],
  ])("matches the contract for %s", (subject, expected) => {
    expect(Buffer.from(zkSubjectBinding(subject)).toString("hex")).toBe(expected);
  });
});

describe("ZkVerifierClient reads", () => {
  it("requires a configured address", () => {
    expect(() => new ZkVerifierClient(configWith({}))).toThrow(/contracts.zkVerifier/);
  });

  it("sends the proof and inputs to verify_proof", async () => {
    const spy = stubSimulation(succeeds(bool(true)));
    await expect(new ZkVerifierClient(config).verifyProof(submission)).resolves.toBe(true);
    expect(invocation(spy)).toEqual({
      fn: "verify_proof",
      args: [submission.proof, submission.publicInputs],
    });
  });

  it("puts the circuit id first for verify_proof_for", async () => {
    const spy = stubSimulation(succeeds(bool(false)));
    await expect(new ZkVerifierClient(config).verifyProofFor("kyc2", submission)).resolves.toBe(
      false,
    );
    expect(invocation(spy).args[0]).toBe("kyc2");
  });

  it("returns null for an unregistered circuit", async () => {
    stubSimulation(succeeds(none()));
    await expect(new ZkVerifierClient(config).circuitKey("nope")).resolves.toBeNull();
  });

  it("refuses a proof of the wrong length before calling the network", async () => {
    const spy = stubSimulation(succeeds(bool(true)));
    await expect(
      new ZkVerifierClient(config).verifyProof({ ...submission, proof: Buffer.alloc(255) }),
    ).rejects.toThrow(/proof must be 256 bytes/);
    expect(spy).not.toHaveBeenCalled();
  });

  it("maps a verifier error to its name", async () => {
    stubSimulation(fails("HostError: Error(Contract, #7)"));
    const error = await new ZkVerifierClient(config).verifyProof(submission).catch((e) => e);
    expect(error).toBeInstanceOf(ZkVerifierError);
    expect((error as ZkVerifierError).codeName).toBe("ProofExpired");
    expect(mapContractError("zkVerifier", 14).codeName).toBe("DefaultCircuitRequired");
  });
});

describe("ZkVerifierClient writes", () => {
  const key = {
    alpha: Buffer.alloc(64, 1),
    beta: Buffer.alloc(128, 2),
    gamma: Buffer.alloc(128, 3),
    delta: Buffer.alloc(128, 4),
    ic: [Buffer.alloc(64, 5)],
  };

  it("builds set_circuit_key with the struct's keys in sorted order", async () => {
    stubWritePath();
    const tx = await new ZkVerifierClient(config).buildSetCircuitKeyTx(SIGNER, "kyc", key);
    const { fn, args } = builtInvocation(tx);
    expect(fn).toBe("set_circuit_key");
    expect(Object.keys(args[1] as object)).toEqual(["alpha", "beta", "delta", "gamma", "ic"]);
  });

  it.each([
    ["set_verifying_key", (c: ZkVerifierClient) => c.setVerifyingKey(SIGNER, key)],
    ["set_circuit_key", (c: ZkVerifierClient) => c.setCircuitKey(SIGNER, "kyc", key)],
    ["remove_circuit_key", (c: ZkVerifierClient) => c.removeCircuitKey(SIGNER, "kyc")],
    ["set_consumer", (c: ZkVerifierClient) => c.setConsumer(SIGNER, COMPLIANCE_ID, true)],
    [
      "set_consumer_circuit",
      (c: ZkVerifierClient) => c.setConsumerCircuit(SIGNER, COMPLIANCE_ID, "kyc"),
    ],
  ])("submits %s", async (name, call) => {
    const stubs = stubWritePath();
    await expect(call(new ZkVerifierClient(config))).resolves.toMatchObject({ ledger: 42 });
    expect(builtInvocation(stubs.prepare.mock.calls[0]![0]).fn).toBe(name);
  });

  it("returns the level and expiry from verify_and_consume", async () => {
    stubWritePath({
      poll: {
        status: rpc.Api.GetTransactionStatus.SUCCESS,
        ledger: 42,
        returnValue: xdr.ScVal.scvVec([u32(2), u32(900)]),
      },
    });
    await expect(
      new ZkVerifierClient(config).verifyAndConsume(SIGNER, HOLDER, submission),
    ).resolves.toMatchObject({ level: 2, expiresLedger: 900 });
  });
});

describe("ComplianceClient proof submission", () => {
  /** The shape of a nested failure's diagnostic event, as the host prints it. */
  const hostError = (origin: string, code: number) =>
    new Error(
      `HostError: Error(Contract, #${code})\n\nEvent log (newest first):\n` +
        `   0: [Failed Diagnostic Event (not emitted)] contract:${origin}, ` +
        `topics:[error, Error(Contract, #${code})], data:["failing with contract error", ${code}]`,
    );

  it("submits the subject, proof and inputs", async () => {
    const stubs = stubWritePath();
    await new ComplianceClient(config).submitZkProof(SIGNER, submission);
    expect(builtInvocation(stubs.prepare.mock.calls[0]![0])).toEqual({
      fn: "submit_zk_proof",
      args: [SIGNER, submission.proof, submission.publicInputs],
    });
  });

  it("types an error the verifier raised as a verifier error", async () => {
    const stubs = stubWritePath();
    stubs.prepare.mockRejectedValue(hostError(VERIFIER_ID, 8));
    const error = await new ComplianceClient(config)
      .submitZkProof(SIGNER, submission)
      .catch((e) => e);
    expect(error).toBeInstanceOf(ZkVerifierError);
    expect((error as ZkVerifierError).codeName).toBe("NullifierAlreadyUsed");
  });

  it("keeps an error compliance raised as a compliance error", async () => {
    const stubs = stubWritePath();
    stubs.prepare.mockRejectedValue(hostError(COMPLIANCE_ID, 9));
    const error = await new ComplianceClient(config)
      .submitZkProof(SIGNER, submission)
      .catch((e) => e);
    expect(error).toBeInstanceOf(ComplianceError);
    expect((error as ComplianceError).codeName).toBe("ZkVerifierNotSet");
  });

  it("reads the verifier address from chain when none is configured", async () => {
    const stubs = stubWritePath();
    stubs.prepare.mockRejectedValue(hostError(VERIFIER_ID, 7));
    stubSimulation(succeeds(new Address(VERIFIER_ID).toScVal()));
    const client = new ComplianceClient(configWith({ compliance: COMPLIANCE_ID }, SIGNER_SECRET));
    await expect(client.submitZkProof(SIGNER, submission)).rejects.toBeInstanceOf(ZkVerifierError);
  });

  it("keeps the original error when the verifier lookup fails", async () => {
    const stubs = stubWritePath();
    stubs.prepare.mockRejectedValue(hostError(VERIFIER_ID, 7));
    stubSimulation(fails("RPC unavailable"));
    const client = new ComplianceClient(configWith({ compliance: COMPLIANCE_ID }, SIGNER_SECRET));
    const error = await client.submitZkProof(SIGNER, submission).catch((e) => e);
    expect(error).toBeInstanceOf(ComplianceError);
    expect((error as ComplianceError).code).toBe(7);
  });

  it("builds a sponsored submission paid for by another account", async () => {
    stubWritePath();
    stubSimulation(succeeds(none()));
    const sponsored = await new ComplianceClient(config).buildSponsoredSubmitZkProofTx(
      SIGNER,
      submission,
      { feeSource: OTHER_KP.publicKey() },
    );
    expect(sponsored.transaction.source).toBe(OTHER_KP.publicKey());
    expect(builtInvocation(sponsored.transaction).fn).toBe("submit_zk_proof");
  });

  it("decodes a cached status and its absence", async () => {
    stubSimulation(succeeds(none()));
    await expect(new ComplianceClient(config).getZkStatus(HOLDER)).resolves.toBeNull();
  });

  it.each([
    ["set_zk_verifier", (c: ComplianceClient) => c.setZkVerifier(SIGNER, VERIFIER_ID)],
    ["revoke_zk", (c: ComplianceClient) => c.revokeZk(SIGNER, HOLDER)],
  ])("submits %s", async (name, call) => {
    const stubs = stubWritePath();
    await call(new ComplianceClient(config));
    expect(builtInvocation(stubs.prepare.mock.calls[0]![0]).fn).toBe(name);
  });
});
