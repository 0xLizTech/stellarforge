use soroban_sdk::contracterror;

/// Failure modes of the tranche contract.
///
/// Discriminants are part of the contract's public interface: clients match on
/// the numeric code, so existing variants must keep their values and new ones
/// must be appended. Renumbering silently changes what a deployed client
/// believes went wrong (see ADR-003).
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum TrancheError {
    /// Configuration or admin state was absent when an entry point needed it.
    NotInitialized = 1,
    /// The contract is paused; state-changing calls are refused.
    ContractPaused = 2,
    /// Amount was zero or negative.
    InvalidAmount = 3,
    /// Holder's balance is below the requested amount.
    InsufficientBalance = 4,
    /// Spender's allowance is below the requested amount.
    InsufficientAllowance = 5,
    /// An arithmetic operation overflowed `i128`.
    Overflow = 6,
    /// The tranche class id is invalid or not found.
    InvalidTrancheClass = 7,
    /// Depositing to this tranche class would exceed its configured cap.
    ExceedsTrancheClassCap = 8,
    /// Underlying token transfer failed.
    TransferFailed = 9,
    /// A party to the transfer lacks the required verification level.
    NotCompliant = 10,
    /// The class cap is configured as negative or invalid.
    InvalidClassCap = 11,
    /// The underlying asset address is invalid or not a token.
    InvalidUnderlying = 12,
    /// Initial configuration or minting allocation was invalid.
    InvalidConfiguration = 13,
}
