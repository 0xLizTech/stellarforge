# Groth16 and PLONK verifier prototypes

Findings from two prototype verifiers over BN254, built to choose the proof
system in [ADR-012](../architecture/012-zk-proof-system.md).

**Status:** research code. Neither contract is audited, deployed or part of a
release. Do not use either to guard real value.

| | Groth16 | PLONK (KZG) |
|---|---|---|
| Source | [`contracts/prototypes/groth16-verifier`](../../contracts/prototypes/groth16-verifier/src/lib.rs) | [`contracts/prototypes/plonk-verifier`](../../contracts/prototypes/plonk-verifier/src/lib.rs) |
| Proofs accepted | snarkjs 0.7 Groth16 | snarkjs 0.7 PLONK |

Both verify known proofs of two circuits and reject changed public inputs,
changed proof elements and non-canonical field elements.

## Measurements

Measured on 2026-12-19 with Rust 1.98.1, `soroban-sdk` 29.0.1 and
`stellar-cli` 27.1.0, running the compiled release WASM in the SDK test host.
One `verify` call that returns `true`:

| | Groth16 | PLONK |
|---|---|---|
| CPU instructions, 1 public input | 26,356,938 | 25,380,467 |
| CPU instructions, 5 public inputs | 27,753,258 | 26,147,325 |
| Share of the per-transaction limit, 5 inputs | 6.9% | 6.5% |
| Memory, 5 public inputs | 1,503,274 B | 1,555,059 B |
| Contract WASM | 4,773 B | 10,265 B |
| Proof | 256 B | 768 B |
| Verifying key, 5 public inputs | 832 B | 744 B |

The mainnet limits are 400,000,000 instructions and 40 MiB of memory per
transaction
([Stellar documentation](https://developers.stellar.org/docs/build/guides/storage/storage-strategies),
read on 2026-12-19). They are network settings and can change.

### Where the instructions go

The largest items from the host's cost tracker, 5 public inputs, in millions.
The tracker was read in a separate run, so totals differ from the table above
by less than 0.1%.

| Cost type | Groth16 | PLONK |
|---|---|---|
| Pairing | 17.5 (4 pairs) | 11.4 (2 pairs) |
| G2 subgroup checks | 6.8 | 3.4 |
| G1 multi-scalar multiplication | 2.8 | 7.0 |
| G1 scalar multiplication | 0 | 1.2 |
| Scalar field conversion and arithmetic | under 0.1 | 0.8 |
| WASM execution | 0.1 | 0.6 |

PLONK is not the more expensive one here. It does more group and field work,
but needs two pairs instead of four, and the host charges more for the two
extra pairs than for that work.

Going from 1 to 5 public inputs added about 1.4 million instructions for
Groth16 and 0.8 million for PLONK. Cost does not depend on the number of
constraints.

## Limits

- The numbers come from the SDK test host, not a network. Simulate on testnet
  before setting resource fees. Latency was not measured, so the 100 ms target
  in the [PRD](../prd/PRODUCT_REQUIREMENTS.md) is unverified.
- Only 1 and 5 public inputs were measured.
- The contracts check the proof equation and nothing else. There is no
  nullifier, expiry window, subject binding, caller authorization, pause or key
  rotation. See the [statement specification](kyc-statement.md) for what a
  consumer has to check.
- The verifying key is fixed at deployment and trusted as given.
- A point that is off the curve, or a G2 point outside its subgroup, aborts the
  transaction in the host instead of returning a typed error.
- The PLONK verifier accepts only the snarkjs transcript. Proofs from other
  PLONK libraries, or UltraPLONK and UltraHonk proofs, will not verify.
- BN254 gives roughly 100 bits of security, below the 128 bits it was first
  estimated at ([Kim and Barbulescu](https://eprint.iacr.org/2015/1027)).
- The test circuits are toys and their setup was run by one party, so anyone
  holding its randomness could forge proofs.

## Tradeoffs

| | Groth16 | PLONK |
|---|---|---|
| Trusted setup | A ceremony for every circuit, repeated after any change | One universal ceremony, reused by every circuit up to its size |
| Proof | Smaller | Three times larger |
| Verifier | About half the code, little to get wrong | Transcript and linearisation must match the prover exactly |
| Verification cost | Within 6% of PLONK | Within 6% of Groth16 |

## Recommendation

Use Groth16, and make the issuer key a public input so that adding an issuer
does not need a new ceremony. See
[ADR-012](../architecture/012-zk-proof-system.md).

## Reproducing

```bash
# Tests
cargo test -p groth16-verifier-prototype -p plonk-verifier-prototype \
  --features groth16-verifier-prototype/testutils,plonk-verifier-prototype/testutils

# Measurements
stellar contract build --manifest-path contracts/prototypes/groth16-verifier/Cargo.toml
stellar contract build --manifest-path contracts/prototypes/plonk-verifier/Cargo.toml
cargo test -p groth16-verifier-prototype -p plonk-verifier-prototype \
  --features groth16-verifier-prototype/testutils,plonk-verifier-prototype/testutils \
  -- --ignored --nocapture
```

The committed proofs come from
[`tools/zk-fixtures`](../../tools/zk-fixtures/README.md).

## Sources

- [Groth, "On the Size of Pairing-based Non-interactive Arguments"](https://eprint.iacr.org/2016/260)
- [Gabizon, Williamson, Ciobotaru, "PLONK"](https://eprint.iacr.org/2019/953)
- [CAP-0074: host functions for BN254](https://github.com/stellar/stellar-protocol/blob/master/core/cap-0074.md)
- [EIP-197: point encoding](https://eips.ethereum.org/EIPS/eip-197)
- [snarkjs](https://github.com/iden3/snarkjs)
