# ZK Verification Latency

The PRD asks for a proof to be verified on chain in under 100 ms of simulated
latency. It is, with the p99 of the slowest path at about a third of that.

## Results

Measured 2026-12-19, 1,000 iterations per operation after 20 warm-up calls, on
release Wasm in the Soroban test host.

| Operation | p50 ms | p90 ms | p95 ms | p99 ms | max ms | CPU instructions | Memory bytes |
|---|---:|---:|---:|---:|---:|---:|---:|
| `zk-verifier verify_proof` | 7.08 | 8.45 | 8.94 | 10.26 | 15.95 | 28,250,623 | 1,669,581 |
| `zk-verifier verify_and_consume` | 10.98 | 14.46 | 15.97 | 18.40 | 23.57 | 31,280,837 | 2,794,027 |
| `compliance submit_zk_proof` | 19.46 | 24.86 | 27.24 | 32.04 | 36.34 | 34,737,353 | 5,212,281 |
| `compliance is_compliant_zk` | 0.59 | 0.87 | 1.12 | 1.56 | 2.49 | 545,026 | 1,585,193 |

`is_compliant_zk` reads the cached status: it is what later transfers pay.

Environment: Intel Core Ultra 5 125H, Ubuntu under WSL 2, Rust 1.98.1,
`soroban-sdk` 29.0.1.

## Hot paths

Host cost breakdown of one `verify_proof` call (28.0M instructions):

| Cost | Instructions | Share |
|---|---:|---:|
| BN254 pairing check | 17,528,691 | 63% |
| G2 subgroup checks | 6,824,208 | 24% |
| G1 multi-scalar multiplication (public inputs) | 2,808,946 | 10% |
| Contract Wasm execution | 123,076 | 0.4% |

**No optimization was made.** Nearly all the cost is host cryptography that
Groth16 requires: four pairs, the on-chain check of the four G2 points, and one
multiplication per public input. The contract's own code is under 1%, so
rewriting it cannot move the latency. Lowering the cost would mean fewer public
inputs (a circuit and ABI change) for a saving inside the 10% row.

## What this does not measure

- Network, consensus, RPC or transaction submission time.
- Disk access: ledger state is in memory in the test host.
- Validator hardware. Compare the instruction counts, which are deterministic,
  across machines; do not compare milliseconds.
- A production key. The proofs use the verifier's forgeable test key. The host
  work is of the same shape for any well-formed five-input key.

## Regression guard

`contracts/zk-verifier/tests/test_cost.rs` fails in `cargo test` if
`verify_proof` exceeds 35M instructions. The benchmark exits non-zero if any
p99 reaches 100 ms.

## Reproducing

```sh
stellar contract build --package zk-verifier
stellar contract build --package compliance
cargo run --release -p stellarforge-benchmark --bin zk_latency
ZK_BENCH_BREAKDOWN=1 cargo run --release -p stellarforge-benchmark --bin zk_latency
```
