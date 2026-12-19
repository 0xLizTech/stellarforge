use soroban_sdk::contracterror;

/// Failure modes of the ZK verifier.
///
/// Discriminants are part of the contract's public interface: clients match on
/// the numeric code, so existing variants must keep their values and new ones
/// must be appended (see ADR-003).
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VerifierError {
    /// Admin or verifying key state was absent when an entry point needed it.
    NotInitialized = 1,
    /// The verifying key given to the constructor or `set_verifying_key` does
    /// not have exactly `NUM_PUBLIC_INPUTS + 1` IC points.
    InvalidVerifyingKey = 2,
    /// The public inputs are not `NUM_PUBLIC_INPUTS` canonical field elements,
    /// or the level / ledger fields do not fit a `u32`.
    MalformedInput = 3,
    /// A proof point `A` or `C` is not on the BN254 curve.
    MalformedProof = 4,
    /// The proof's ledger window is empty or longer than
    /// `MAX_PROOF_WINDOW_LEDGERS`.
    InvalidWindow = 5,
    /// The current ledger is before the proof's window opens.
    ProofNotYetValid = 6,
    /// The current ledger is past the proof's window. This is what rejects a
    /// replayed or stale proof.
    ProofExpired = 7,
    /// The proof's nullifier has already been consumed.
    NullifierAlreadyUsed = 8,
    /// The pairing check failed: the proof does not verify against the public
    /// inputs.
    InvalidProof = 9,
    /// The proof's subject binding does not match the address it is being
    /// consumed for.
    SubjectMismatch = 10,
    /// The caller of `verify_and_consume` is not an allowed consumer.
    UnauthorizedConsumer = 11,
    /// `accept_admin` or `cancel_admin_transfer` was called with no transfer
    /// pending.
    NoPendingAdminTransfer = 12,
    /// No verifying key is registered for the circuit id.
    UnknownCircuit = 13,
    /// The default circuit's key cannot be removed, only rotated.
    DefaultCircuitRequired = 14,
}
