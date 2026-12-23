use soroban_sdk::contracterror;

/// Failure modes of the compliance engine.
///
/// Discriminants are part of the contract's public interface: clients match on
/// the numeric code, so existing variants must keep their values and new ones
/// must be appended. Renumbering silently changes what a deployed client
/// believes went wrong.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ComplianceError {
    /// Reserved. Raised by the former `initialize` entry point, which a
    /// constructor replaced; a deployed contract is configured exactly once,
    /// by the deploy transaction itself, so nothing can raise this now.
    /// Retained rather than removed because discriminants are frozen
    /// (see ADR-003) and 1 must not be reused for anything else.
    AlreadyInitialized = 1,
    /// Admin state was absent when an entry point needed it. Unreachable in
    /// normal operation now that the constructor sets it during deployment;
    /// kept as a defined failure rather than an `unwrap` so the cause is
    /// legible if it ever does happen.
    NotInitialized = 2,
    /// `set_kyc` was given a level above `MAX_LEVEL`.
    InvalidLevel = 3,
    /// `set_kyc` was given a record whose expiry has already passed.
    AlreadyExpired = 4,
    /// `set_kyc` was given a jurisdiction that is not an ISO 3166-1 alpha-2 code.
    InvalidJurisdiction = 5,
    /// The contract is paused; state-changing calls are refused.
    ContractPaused = 6,
    /// `set_kyc_batch`/`revoke_kyc_batch` was given more records/subjects than
    /// `MAX_BATCH_SIZE`.
    BatchTooLarge = 7,
    /// `accept_admin` was called with no transfer pending, or after it was
    /// cancelled or already accepted. Previously misnumbered `6`, colliding
    /// with `ContractPaused` and `BatchTooLarge` (three variants sharing one
    /// on-chain error code, and a hard `E0081` compile error under current
    /// Rust). Moved here rather than left colliding: nothing has been
    /// deployed with the old value, so ADR-003's discriminant freeze (which
    /// protects a *deployed* contract's clients) does not apply yet.
    NoPendingAdminTransfer = 8,
    /// A ZK entry point needed the verifier and `set_zk_verifier` has not
    /// been called.
    ZkVerifierNotSet = 9,
    /// A verified proof carried a level above `MAX_LEVEL`. The verifier does
    /// not know the scale, so this contract enforces it, as `set_kyc` does.
    InvalidZkLevel = 10,
}
