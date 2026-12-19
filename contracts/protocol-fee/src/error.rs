use soroban_sdk::contracterror;

/// Failure modes of the protocol fee switch.
///
/// Discriminants are part of the contract's public interface: clients match on
/// the numeric code, so existing variants must keep their values and new ones
/// must be appended.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ProtocolFeeError {
    /// A requested fee rate exceeds `MAX_FEE_BPS`.
    FeeTooHigh = 1,
}
