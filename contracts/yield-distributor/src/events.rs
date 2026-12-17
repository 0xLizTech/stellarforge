//! Contract event definitions for `yield-distributor`.
//!
//! Every state-changing operation emits a structured `#[contractevent]` so
//! indexers and auditors can reconstruct the full distribution and claim history.

use soroban_sdk::{contractevent, Address};

/// Emitted when an admin announces a new yield distribution.
#[contractevent(topics = ["dist_ann"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DistributionAnnounced {
    #[topic]
    pub id: u32,
    #[topic]
    pub token: Address,
    pub share_token: Address,
    pub total_amount: i128,
    pub snapshot_ledger: u32,
    pub total_shares_at_snapshot: i128,
}

/// Emitted when a holder claims their pro-rata share of a distribution.
#[contractevent(topics = ["dist_clm"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DistributionClaimed {
    #[topic]
    pub id: u32,
    #[topic]
    pub claimant: Address,
    pub token: Address,
    pub amount: i128,
}

/// Emitted when the admin toggles the contract pause state.
#[contractevent(topics = ["paused"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paused {
    #[topic]
    pub admin: Address,
    pub paused: bool,
}

/// Emitted when the admin sets or clears the optional compliance contract.
#[contractevent(topics = ["comp_upd"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComplianceUpdated {
    #[topic]
    pub admin: Address,
    pub compliance: Option<Address>,
}
