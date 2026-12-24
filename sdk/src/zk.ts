/**
 * Client and proof encoding for the Phase 4 `zk-verifier` contract.
 *
 * Most holders never call the verifier directly: they submit a proof to
 * `compliance` with {@link ComplianceClient.submitZkProof}, which calls it. The
 * helpers here turn a snarkjs Groth16 proof into the bytes both contracts take.
 */
import { Address, hash, nativeToScVal, scValToNative, xdr } from "@stellar/stellar-sdk";

import type { Transaction } from "@stellar/stellar-sdk";

import { ContractClient } from "./base.js";
import type { StellarForgeConfig, TxResult } from "./types.js";

/** Length of an encoded proof: `A` (G1), `B` (G2), then `C` (G1). */
export const ZK_PROOF_BYTES = 256;

/** Number of public inputs a compatible circuit exposes. */
export const ZK_PUBLIC_INPUT_COUNT = 5;

/** Circuit id whose key the verifier's constructor registers. */
export const ZK_DEFAULT_CIRCUIT = "default";

/** Longest ledger window a proof may declare: seven days of five-second ledgers. */
export const ZK_MAX_PROOF_WINDOW_LEDGERS = 120_960;

/** BN254 scalar field modulus. Public inputs must be strictly below it. */
const SCALAR_FIELD =
  21888242871839275222246405745257275088548364400416034343698204186575808495617n;

/** BN254 base field modulus. Point coordinates must be strictly below it. */
const BASE_FIELD =
  21888242871839275222246405745257275088696311157297823662689037894645226208583n;

/** A proof and its public inputs, encoded as the contracts take them. */
export interface ZkProofSubmission {
  /** {@link ZK_PROOF_BYTES} bytes. */
  proof: Uint8Array;
  /**
   * {@link ZK_PUBLIC_INPUT_COUNT} 32-byte big-endian values, in order:
   * nullifier, level, window start, window end, subject binding.
   */
  publicInputs: Uint8Array[];
}

/** A Groth16 verifying key in the contract's byte encoding. */
export interface ZkVerifyingKey {
  alpha: Uint8Array;
  beta: Uint8Array;
  gamma: Uint8Array;
  delta: Uint8Array;
  /** One constant-term point, then one per public input. */
  ic: Uint8Array[];
}

/** The `proof.json` fields snarkjs writes, with coordinates as decimal strings. */
export interface SnarkjsProof {
  pi_a: readonly string[];
  pi_b: readonly (readonly string[])[];
  pi_c: readonly string[];
}

/** The fields of a snarkjs `verification_key.json` the contract needs. */
export interface SnarkjsVerifyingKey {
  vk_alpha_1: readonly string[];
  vk_beta_2: readonly (readonly string[])[];
  vk_gamma_2: readonly (readonly string[])[];
  vk_delta_2: readonly (readonly string[])[];
  IC: readonly (readonly string[])[];
}

/** Encodes a non-negative integer below `modulus` as 32 big-endian bytes. */
function fieldBytes(value: string | bigint | undefined, modulus: bigint, label: string): Buffer {
  if (value === undefined || value === "") {
    throw new Error(`${label} is missing`);
  }
  const n = BigInt(value);
  if (n < 0n || n >= modulus) {
    throw new RangeError(`${label} is not a canonical field element`);
  }
  return Buffer.from(n.toString(16).padStart(64, "0"), "hex");
}

/** snarkjs writes points projectively; only the affine form (z = 1) can be encoded. */
function g1Bytes(point: readonly string[], label: string): Buffer {
  if (point[2] !== undefined && point[2] !== "1") {
    throw new Error(`${label} is not an affine point`);
  }
  return Buffer.concat([
    fieldBytes(point[0], BASE_FIELD, `${label}.x`),
    fieldBytes(point[1], BASE_FIELD, `${label}.y`),
  ]);
}

/** The host takes each G2 coordinate imaginary part first; snarkjs writes it real part first. */
function g2Bytes(point: readonly (readonly string[])[], label: string): Buffer {
  const [x, y, z] = point;
  if (z !== undefined && (z[0] !== "1" || z[1] !== "0")) {
    throw new Error(`${label} is not an affine point`);
  }
  return Buffer.concat([
    fieldBytes(x?.[1], BASE_FIELD, `${label}.x1`),
    fieldBytes(x?.[0], BASE_FIELD, `${label}.x0`),
    fieldBytes(y?.[1], BASE_FIELD, `${label}.y1`),
    fieldBytes(y?.[0], BASE_FIELD, `${label}.y0`),
  ]);
}

/**
 * Encodes a snarkjs proof and its `public.json` signals for submission.
 *
 * @throws If there are not exactly {@link ZK_PUBLIC_INPUT_COUNT} signals, or any
 *   value is outside its field.
 */
export function encodeZkProof(
  proof: SnarkjsProof,
  publicSignals: readonly (string | bigint)[],
): ZkProofSubmission {
  if (publicSignals.length !== ZK_PUBLIC_INPUT_COUNT) {
    throw new Error(
      `Expected ${ZK_PUBLIC_INPUT_COUNT} public signals, got ${publicSignals.length}`,
    );
  }
  return {
    proof: Buffer.concat([
      g1Bytes(proof.pi_a, "pi_a"),
      g2Bytes(proof.pi_b, "pi_b"),
      g1Bytes(proof.pi_c, "pi_c"),
    ]),
    publicInputs: publicSignals.map((signal, i) =>
      fieldBytes(signal, SCALAR_FIELD, `publicSignals[${i}]`),
    ),
  };
}

/** Encodes a snarkjs verification key for `buildSetCircuitKeyTx` or a deployment. */
export function encodeZkVerifyingKey(key: SnarkjsVerifyingKey): ZkVerifyingKey {
  if (key.IC.length !== ZK_PUBLIC_INPUT_COUNT + 1) {
    throw new Error(`Expected ${ZK_PUBLIC_INPUT_COUNT + 1} IC points, got ${key.IC.length}`);
  }
  return {
    alpha: g1Bytes(key.vk_alpha_1, "vk_alpha_1"),
    beta: g2Bytes(key.vk_beta_2, "vk_beta_2"),
    gamma: g2Bytes(key.vk_gamma_2, "vk_gamma_2"),
    delta: g2Bytes(key.vk_delta_2, "vk_delta_2"),
    ic: key.IC.map((point, i) => g1Bytes(point, `IC[${i}]`)),
  };
}

/**
 * The subject-binding public input for `subject`: SHA-256 of the address's XDR
 * with the top byte cleared. Matches the contract's `binding_of` without a
 * network call, so a prover can build its witness offline.
 */
export function zkSubjectBinding(subject: string): Uint8Array {
  const digest = Buffer.from(hash(Buffer.from(new Address(subject).toScVal().toXDR())));
  digest[0] = 0;
  return digest;
}

/** Encodes `bytes` as `ScBytes`, rejecting a wrong length before any network call. */
function fixedBytes(bytes: Uint8Array, length: number, label: string): xdr.ScVal {
  if (bytes.length !== length) {
    throw new Error(`${label} must be ${length} bytes, got ${bytes.length}`);
  }
  return nativeToScVal(Buffer.from(bytes), { type: "bytes" });
}

/**
 * The `proof` and `public_inputs` arguments shared by the verifier's entry
 * points and `compliance.submit_zk_proof`.
 */
export function zkProofArgs(submission: ZkProofSubmission): [xdr.ScVal, xdr.ScVal] {
  const { proof, publicInputs } = submission;
  if (publicInputs.length !== ZK_PUBLIC_INPUT_COUNT) {
    throw new Error(`Expected ${ZK_PUBLIC_INPUT_COUNT} public inputs, got ${publicInputs.length}`);
  }
  return [
    fixedBytes(proof, ZK_PROOF_BYTES, "proof"),
    xdr.ScVal.scvVec(publicInputs.map((input, i) => fixedBytes(input, 32, `publicInputs[${i}]`))),
  ];
}

/** Encodes a `VerifyingKey` struct. Map keys must be sorted. */
function verifyingKeyToScVal(key: ZkVerifyingKey): xdr.ScVal {
  const field = (name: string, val: xdr.ScVal): xdr.ScMapEntry =>
    new xdr.ScMapEntry({ key: nativeToScVal(name, { type: "symbol" }), val });
  return xdr.ScVal.scvMap([
    field("alpha", fixedBytes(key.alpha, 64, "alpha")),
    field("beta", fixedBytes(key.beta, 128, "beta")),
    field("delta", fixedBytes(key.delta, 128, "delta")),
    field("gamma", fixedBytes(key.gamma, 128, "gamma")),
    field("ic", xdr.ScVal.scvVec(key.ic.map((p, i) => fixedBytes(p, 64, `ic[${i}]`)))),
  ]);
}

const address = (value: string): xdr.ScVal => nativeToScVal(value, { type: "address" });
const symbol = (value: string): xdr.ScVal => nativeToScVal(value, { type: "symbol" });

/**
 * Client for a deployed `zk-verifier` contract.
 *
 * Writes other than {@link ZkVerifierClient.verifyAndConsume} are admin-only.
 * Handing the admin role over uses the shared `proposeAdmin` / `acceptAdmin`
 * pair.
 */
export class ZkVerifierClient extends ContractClient {
  /** Creates a verifier client for the configured deployment. */
  constructor(config: StellarForgeConfig) {
    super(config, config.contracts.zkVerifier, "zkVerifier");
  }

  // ── Read-only queries ────────────────────────────────────────────────────

  /**
   * Checks a proof against the `default` circuit without recording it.
   *
   * A `true` result authorizes nothing: it does not spend the nullifier or
   * check who the proof is for.
   *
   * @returns `false` for a well-formed proof that does not verify.
   * @throws {@link ZkVerifierError} for a malformed input, a window that is not
   *   open, or a spent nullifier.
   */
  async verifyProof(submission: ZkProofSubmission): Promise<boolean> {
    const result = await this.simulateReadOnly("verify_proof", zkProofArgs(submission));
    return scValToNative(result) as boolean;
  }

  /** {@link verifyProof} against the key registered for `circuitId`. */
  async verifyProofFor(circuitId: string, submission: ZkProofSubmission): Promise<boolean> {
    const result = await this.simulateReadOnly("verify_proof_for", [
      symbol(circuitId),
      ...zkProofArgs(submission),
    ]);
    return scValToNative(result) as boolean;
  }

  /** Whether a proof with this 32-byte nullifier has been consumed. */
  async isNullifierUsed(nullifier: Uint8Array): Promise<boolean> {
    const result = await this.simulateReadOnly("is_nullifier_used", [
      fixedBytes(nullifier, 32, "nullifier"),
    ]);
    return scValToNative(result) as boolean;
  }

  /** The contract's own computation of {@link zkSubjectBinding}. */
  async bindingOf(subject: string): Promise<Uint8Array> {
    const result = await this.simulateReadOnly("binding_of", [address(subject)]);
    return scValToNative(result) as Uint8Array;
  }

  /** The `default` circuit's verifying key. */
  async verifyingKey(): Promise<ZkVerifyingKey> {
    const result = await this.simulateReadOnly("verifying_key", []);
    return scValToNative(result) as ZkVerifyingKey;
  }

  /** The key registered for `circuitId`, or `null` if there is none. */
  async circuitKey(circuitId: string): Promise<ZkVerifyingKey | null> {
    const result = await this.simulateReadOnly("circuit_key", [symbol(circuitId)]);
    return (scValToNative(result) as ZkVerifyingKey | null | undefined) ?? null;
  }

  /** The circuit `consumer`'s proofs are checked against. */
  async consumerCircuit(consumer: string): Promise<string> {
    const result = await this.simulateReadOnly("consumer_circuit", [address(consumer)]);
    return scValToNative(result) as string;
  }

  /** Whether `consumer` may call `verify_and_consume`. */
  async isConsumer(consumer: string): Promise<boolean> {
    const result = await this.simulateReadOnly("is_consumer", [address(consumer)]);
    return scValToNative(result) as boolean;
  }

  /** The address permitted to manage keys and consumers. */
  async admin(): Promise<string> {
    const result = await this.simulateReadOnly("admin", []);
    return scValToNative(result) as string;
  }

  // ── Writes ───────────────────────────────────────────────────────────────

  /**
   * Verifies a proof for `subject` and spends its nullifier.
   *
   * For a consumer that is an account. A consumer contract, such as
   * `compliance`, makes this call itself.
   *
   * @param consumer - An allowed consumer, which sources and signs the transaction.
   */
  async buildVerifyAndConsumeTx(
    consumer: string,
    subject: string,
    submission: ZkProofSubmission,
  ): Promise<Transaction> {
    return this.buildWriteTx(consumer, "verify_and_consume", [
      address(consumer),
      address(subject),
      ...zkProofArgs(submission),
    ]);
  }

  /** Submits {@link buildVerifyAndConsumeTx} and returns what the proof established. */
  async verifyAndConsume(
    consumer: string,
    subject: string,
    submission: ZkProofSubmission,
  ): Promise<TxResult & { level: number; expiresLedger: number }> {
    const tx = await this.buildVerifyAndConsumeTx(consumer, subject, submission);
    const { hash: txHash, ledger, returnValue } = await this.signAndSubmit(tx, consumer);
    if (returnValue === undefined) {
      throw new Error(`Transaction ${txHash} returned no value from verify_and_consume`);
    }
    const [level, expiresLedger] = scValToNative(returnValue) as [number, number];
    return { hash: txHash, ledger, level, expiresLedger };
  }

  /** Rotates the `default` circuit's key. */
  async buildSetVerifyingKeyTx(admin: string, key: ZkVerifyingKey): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_verifying_key", [verifyingKeyToScVal(key)]);
  }

  /** Submits {@link buildSetVerifyingKeyTx}. */
  async setVerifyingKey(admin: string, key: ZkVerifyingKey): Promise<TxResult> {
    return this.submit(await this.buildSetVerifyingKeyTx(admin, key), admin);
  }

  /** Registers or rotates the key for `circuitId`. */
  async buildSetCircuitKeyTx(
    admin: string,
    circuitId: string,
    key: ZkVerifyingKey,
  ): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_circuit_key", [
      symbol(circuitId),
      verifyingKeyToScVal(key),
    ]);
  }

  /** Submits {@link buildSetCircuitKeyTx}. */
  async setCircuitKey(admin: string, circuitId: string, key: ZkVerifyingKey): Promise<TxResult> {
    return this.submit(await this.buildSetCircuitKeyTx(admin, circuitId, key), admin);
  }

  /** Removes a circuit's key. The `default` circuit cannot be removed. */
  async buildRemoveCircuitKeyTx(admin: string, circuitId: string): Promise<Transaction> {
    return this.buildWriteTx(admin, "remove_circuit_key", [symbol(circuitId)]);
  }

  /** Submits {@link buildRemoveCircuitKeyTx}. */
  async removeCircuitKey(admin: string, circuitId: string): Promise<TxResult> {
    return this.submit(await this.buildRemoveCircuitKeyTx(admin, circuitId), admin);
  }

  /** Assigns the circuit `consumer`'s proofs are checked against. */
  async buildSetConsumerCircuitTx(
    admin: string,
    consumer: string,
    circuitId: string,
  ): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_consumer_circuit", [
      address(consumer),
      symbol(circuitId),
    ]);
  }

  /** Submits {@link buildSetConsumerCircuitTx}. */
  async setConsumerCircuit(admin: string, consumer: string, circuitId: string): Promise<TxResult> {
    return this.submit(await this.buildSetConsumerCircuitTx(admin, consumer, circuitId), admin);
  }

  /** Allows or disallows `consumer` to call `verify_and_consume`. */
  async buildSetConsumerTx(
    admin: string,
    consumer: string,
    allowed: boolean,
  ): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_consumer", [address(consumer), nativeToScVal(allowed)]);
  }

  /** Submits {@link buildSetConsumerTx}. */
  async setConsumer(admin: string, consumer: string, allowed: boolean): Promise<TxResult> {
    return this.submit(await this.buildSetConsumerTx(admin, consumer, allowed), admin);
  }
}
