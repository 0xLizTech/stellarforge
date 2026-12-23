//! Contract event definitions.

use soroban_sdk::{contractevent, Address};

#[contractevent(topics = ["minter_set"], data_format = "map")]
#[derive(Clone, Debug, PartialEq)]
pub struct MinterSet {
    #[topic]
    pub minter: Address,
    pub approved: bool,
}

#[contractevent(topics = ["mint"], data_format = "map")]
#[derive(Clone, Debug, PartialEq)]
pub struct Minted {
    #[topic]
    pub minter: Address,
    #[topic]
    pub to: Address,
    pub amount: i128,
    /// `to`'s balance immediately after this mint, the same value a
    /// `weight_at` query for the ledger this event was emitted in returns.
    pub new_balance: i128,
}

#[contractevent(topics = ["contribution"], data_format = "map")]
#[derive(Clone, Debug, PartialEq)]
pub struct ContributionRecorded {
    #[topic]
    pub id: Address,
    pub amount: i128,
    /// The earning period this contribution was counted against, so an
    /// indexer can reconstruct per-period totals without replaying every
    /// `record_contribution` call.
    pub period_index: u64,
}

#[contractevent(topics = ["earning_cap"], data_format = "map")]
#[derive(Clone, Debug, PartialEq)]
pub struct EarningCapSet {
    pub period_ledgers: u32,
    pub cap_amount: i128,
}
