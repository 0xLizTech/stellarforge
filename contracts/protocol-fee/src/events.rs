//! Contract event definitions.
//!
//! The fee rate is the one number every other contract that applies the
//! protocol fee needs to stay in sync on; a change must be observable as it
//! happens, not only by re-reading `fee_bps()`.

use soroban_sdk::contractevent;

#[contractevent(topics = ["fee_bps_set"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeBpsSet {
    pub previous_bps: u32,
    pub new_bps: u32,
}

#[contractevent(topics = ["treasury_set"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasurySet {
    pub treasury: soroban_sdk::Address,
}
