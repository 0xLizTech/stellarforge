# Off-chain proof generation

How identity providers produce proofs for `compliance.submit_zk_proof`, and why
[`tools/zk-prover`](../../tools/zk-prover/README.md) is built the way it is.

## Findings

- A Groth16 proof needs the circuit's proving key and the holder's private
  witness. Whoever runs the prover sees the credential, so proving must happen
  on a machine the holder or their provider controls.
- The contract expects BN254 host-function encodings (CAP-74), in which a G2
  coordinate is written imaginary part first. snarkjs emits the real part
  first. The tool converts, and a contract test verifies its output.
- The subject binding is derived from the address XDR, so a proof is for one
  Stellar account or contract.

## Tradeoffs

| Option | For | Against |
|---|---|---|
| Library and CLI (implemented) | No server holding secrets, easy to embed in a provider's own systems | Each operator runs it and keeps the proving key |
| Hosted HTTP service | One integration point for holders | Holds credentials and becomes a disclosure and availability risk. Needs authentication this project does not have |
| In-browser proving | The credential never leaves the holder | Larger effort: wallet integration and distributing the proving key |

## Recommendation

Ship the library and CLI, and let providers wrap them in whatever service their
own security rules allow. Revisit in-browser proving once a production proving
key exists.

The issue asks for a "service". This delivers the command line and library it
lists as requirements, not a network daemon.

## Licensing

`snarkjs`, `circomlib` and `circom2` are GPL-3.0. They are dependencies of this
tool only: nothing from them is linked into the contracts or the SDK, and
compiled circuits are not committed. Anyone redistributing the tool with those
dependencies, or the compiled circuit, should review the GPL terms.

## Sources

- [snarkjs](https://github.com/iden3/snarkjs)
- [CAP-74: host functions for BN254](https://github.com/stellar/stellar-protocol/blob/master/core/cap-0074.md)
- [KYC circuit](kyc-circuit.md)
