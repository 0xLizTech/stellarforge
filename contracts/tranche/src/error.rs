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
    /// `class_count` was zero or exceeded `MAX_CLASS_COUNT`.
    InvalidClassCount = 2,
    /// A per-class `size_cap_bps` value was zero.
    InvalidSizeCap = 3,
    /// The `size_cap_bps` values across all classes do not sum to exactly 10_000.
    SizeCapSumMismatch = 4,
    /// A per-class `target_yield_bps` exceeded `MAX_YIELD_BPS`.
    InvalidTargetYield = 5,
    /// The `classes` vec length did not match `class_count`.
    ClassCountMismatch = 6,
    /// `name` or `symbol` was empty for a tranche class.
    InvalidMetadata = 7,
    /// The contract is paused; state-changing calls are refused.
    ContractPaused = 8,
    /// The underlying token contract address was absent.
    InvalidUnderlying = 9,
}
