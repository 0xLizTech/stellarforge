# zk-verifier

An on-chain Groth16 verifier over BN254 for the Phase 4 privacy layer
(PRD 5.8, 12.2). It checks that a holder proved, in zero knowledge, "I hold a
valid credential at level L, valid in ledger window [S, E]", without learning
who the holder is. `compliance` consumes it to accept a proof in place of a
plain KYC record.

Design and decisions: [ADR-008](../../docs/architecture/008-zk-compliance-proofs.md).
Findings, assumptions and residual risks:
[threat model](../../docs/threat-models/zk-verifier.md).

## What a proof must contain

A compatible circuit exposes exactly five public inputs, each a 32-byte
big-endian BN254 scalar-field element strictly below the field modulus:

| # | Input | Meaning |
|---|---|---|
| 0 | nullifier | Unique per credential use. Recorded on consumption; a repeat is rejected |
| 1 | level | Verification level proven (0 to 3) |
| 2 | window start | First ledger sequence the proof is valid in |
| 3 | window end | Last ledger sequence it is valid in (inclusive) |
| 4 | subject binding | `binding_of(subject)`: SHA-256 of the address XDR, top byte cleared |

The proof is 256 bytes: `A` (G1, 64) then `B` (G2, 128) then `C` (G1, 64),
in the BN254 host-function encoding. Provider and jurisdiction are fixed
inside the circuit, hence the verifying key.

## Circuit keys

Keys are stored by circuit id. The constructor registers `default`, which can
be rotated but not removed. The admin may register further circuits and assign
one to each consumer; an unassigned consumer uses `default`. See
[ADR-009](../../docs/architecture/009-zk-verifying-key-registry.md). Before a
key holds real value, follow the
[trusted setup plan](../../docs/zk/trusted-setup-plan.md).

The repository's circuit for this layout is described in
[`docs/zk/kyc-circuit.md`](../../docs/zk/kyc-circuit.md), and
[`tools/zk-prover`](../../tools/zk-prover/README.md) produces its proofs.

## Entry points

| Function | Auth | Description |
|---|---|---|
| `__constructor(admin, vk)` | admin | Runs at deploy. `vk` must have `NUM_PUBLIC_INPUTS + 1` (6) IC points |
| `verify_proof(proof, public_inputs)` | none | Pure query. `true` if the proof verifies, `false` if well-formed but wrong; a typed error for malformed input, a window that is invalid, not yet open or closed, or a spent nullifier. Does not record the nullifier |
| `verify_and_consume(consumer, subject, proof, public_inputs)` | consumer | Verifies for `subject`, records the nullifier, returns `(level, window_end)`. `consumer` must be allowed and must authorize the call |
| `is_nullifier_used(nullifier)` | none | Whether a proof with this nullifier was consumed |
| `binding_of(subject)` | none | The value a circuit must expose as input 4 for `subject` |
| `verifying_key()` | none | The key in force |
| `set_verifying_key(vk)` | admin | Rotate the `default` key. Invalidates proofs of the old key |
| `set_circuit_key(circuit_id, vk)` | admin | Register or rotate the key of a circuit |
| `remove_circuit_key(circuit_id)` | admin | Remove a circuit other than `default`. Its consumers are refused |
| `circuit_key(circuit_id)` | none | The key registered for a circuit, if any |
| `verify_proof_for(circuit_id, proof, public_inputs)` | none | `verify_proof` against a named circuit |
| `set_consumer_circuit(consumer, circuit_id)` / `consumer_circuit(consumer)` | admin / none | Which circuit a consumer's proofs are checked against |
| `set_consumer(consumer, allowed)` / `is_consumer(consumer)` | admin / none | Manage who may call `verify_and_consume` |
| `propose_admin` / `accept_admin` / `cancel_admin_transfer` / `pending_admin` / `admin` | | Two-step admin handover |

## Errors (`VerifierError`)

| Code | Variant | Raised when |
|---|---|---|
| 1 | `NotInitialized` | Admin or key state is absent |
| 2 | `InvalidVerifyingKey` | The key does not have 6 IC points |
| 3 | `MalformedInput` | Wrong input count, a non-canonical field element, or level / ledger fields that do not fit a `u32` |
| 4 | `MalformedProof` | Proof point `A` or `C` is not on the curve |
| 5 | `InvalidWindow` | Window end before start, or longer than `MAX_PROOF_WINDOW_LEDGERS` (7 days) |
| 6 | `ProofNotYetValid` | Current ledger is before the window start |
| 7 | `ProofExpired` | Current ledger is after the window end |
| 8 | `NullifierAlreadyUsed` | The nullifier was already consumed |
| 9 | `InvalidProof` | The pairing check failed (`verify_and_consume` only; `verify_proof` returns `false`) |
| 10 | `SubjectMismatch` | The proof is bound to a different address |
| 11 | `UnauthorizedConsumer` | The caller is not an allowed consumer |
| 12 | `NoPendingAdminTransfer` | `accept_admin`/`cancel_admin_transfer` with nothing proposed |
| 13 | `UnknownCircuit` | No key is registered for the circuit id |
| 14 | `DefaultCircuitRequired` | Attempt to remove the `default` circuit |

Discriminants are frozen once deployed (ADR-003): new variants are appended.

## Events

| Event | Published by |
|---|---|
| `ProofConsumed` | `verify_and_consume`: nullifier (topic), consumer, level, expiry ledger |
| `VerifyingKeySet` | constructor, `set_circuit_key`, `set_verifying_key`: circuit id (topic), key hash |
| `CircuitKeyRemoved` | `remove_circuit_key` |
| `ConsumerCircuitSet` | `set_consumer_circuit` |
| `ConsumerSet` | `set_consumer` |
| `AdminTransferProposed`, `AdminTransferred`, `AdminTransferCancelled` | the admin handover entry points |

## Testing

```bash
cargo test -p zk-verifier --features testutils
```

The `testutils` feature exposes `zk_verifier::testutils`: a verifying key and
a prover that are self-consistent but **not a real trusted setup**, since the
contracts' unit tests run no Groth16 prover and the host has no G2 scalar
multiplication. They exercise the contract's logic and must never be
deployed. A real circuit and ceremony are required before this contract holds
real value; see the threat model.
