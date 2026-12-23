use soroban_sdk::contracterror;

/// Failure modes of the `SFORGE` governance token.
///
/// Discriminants are part of the contract's public interface: clients match
/// on the numeric code, so existing variants must keep their values and new
/// ones must be appended.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum SforgeError {
    /// Caller is not the configured admin.
    NotAdmin = 1,
    /// Caller is not a registered minter.
    NotMinter = 2,
    /// `transfer` was called. `SFORGE` is soulbound: balances only change
    /// through `mint` (directly, or via `record_contribution`), never by
    /// moving between holders.
    NonTransferable = 3,
    /// An amount was zero or negative where a positive amount is required.
    InvalidAmount = 4,
    /// An arithmetic operation overflowed.
    Overflow = 5,
    /// `record_contribution` was called before `set_earning_cap` configured
    /// a period length and cap.
    EarningNotConfigured = 6,
    /// `record_contribution` would push this contributor's running total for
    /// the current period above the configured cap.
    EarningCapExceeded = 7,
    /// `set_earning_cap` was given a zero or negative period length, or a
    /// negative cap.
    InvalidEarningConfig = 8,
}
