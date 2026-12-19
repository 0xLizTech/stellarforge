//! Contract event definitions for the vault contract.
//!
//! Topic lists and data formats match Stellar token conventions (SEP-41)
//! and `rwa-asset`, ensuring existing indexers and explorers consume them unmodified.

use soroban_sdk::{contractevent, Address, Vec};

/// Published by `transfer`, in SEP-41's current format: the amount, plus the
/// recipient's muxed id when `to` was a muxed address.
#[contractevent(topics = ["transfer"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Transfer {
    #[topic]
    pub from: Address,
    #[topic]
    pub to: Address,
    pub amount: i128,
    pub to_muxed_id: Option<u64>,
}

/// Published by `transfer_from`. SEP-41 specifies the amount alone here,
/// because `transfer_from` takes no muxed address.
#[contractevent(topics = ["transfer"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransferFrom {
    #[topic]
    pub from: Address,
    #[topic]
    pub to: Address,
    pub amount: i128,
}

/// SEP-41 format: data is `[amount, live_until_ledger]`.
#[contractevent(topics = ["approve"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approve {
    #[topic]
    pub owner: Address,
    #[topic]
    pub spender: Address,
    pub amount: i128,
    pub live_until_ledger: u32,
}

#[contractevent(topics = ["paused"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paused {
    pub paused: bool,
}

#[contractevent(topics = ["transfer_admin"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferred {
    #[topic]
    pub previous: Address,
    pub new_admin: Address,
}

/// Published by `deposit`: `from` as topic, and data `{ amount, shares, locked_until }`.
#[contractevent(topics = ["deposit"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deposit {
    #[topic]
    pub from: Address,
    pub amount: i128,
    pub shares: i128,
    pub locked_until: u64,
}

/// Published by `redeem`: `holder` as topic, and data `{ shares, amount }`.
#[contractevent(topics = ["redeem"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Redeem {
    #[topic]
    pub holder: Address,
    pub shares: i128,
    pub amount: i128,
}

/// Published when a fee is assessed and paid out of a deposit or redemption.
///
/// `payer` is the account whose underlying assets or shares the fee was taken
/// from, `amount` is denominated in the asset being moved, and `recipient` is
/// the treasury or fee collector that received it. Indexers can track protocol
/// revenue by filtering on the `fee` topic.
#[contractevent(topics = ["fee"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fee {
    #[topic]
    pub payer: Address,
    pub amount: i128,
    pub recipient: Address,
}

/// Published by `set_oracles`: `admin` as topic, and data with list of configured oracle addresses.
#[contractevent(topics = ["set_oracles"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetOracles {
    #[topic]
    pub admin: Address,
    pub oracles: Vec<Address>,
}

/// Fee totals charged by a deposit or redemption.
#[contractevent(topics = ["vault_fee"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultFee {
    #[topic]
    pub payer: Address,
    pub recipient: Address,
    pub amount: i128,
    pub operation: soroban_sdk::Symbol,
}

/// Shares minted to the management fee recipient.
#[contractevent(topics = ["management_fee"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManagementFee {
    #[topic]
    pub recipient: Address,
    pub shares: i128,
    pub elapsed_secs: u64,
}

/// Updated fee rates and their shared revenue recipient, once a proposed
/// change actually takes effect via `apply_fees` (issue #341). Deliberately
/// kept distinct from `FeeChangeProposed`: an indexer watching for fees that
/// are *live* should key on this event, not the proposal.
#[contractevent(topics = ["fees_configured"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeesConfigured {
    pub deposit_bps: u32,
    pub redemption_bps: u32,
    pub management_bps: u32,
    pub recipient: Option<Address>,
}

/// Published by `set_fees` (now a proposal, not an immediate change — issue
/// #341). `ready_at` is the ledger timestamp `apply_fees` becomes callable.
#[contractevent(topics = ["fee_change_proposed"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeChangeProposed {
    pub deposit_bps: u32,
    pub redemption_bps: u32,
    pub management_bps: u32,
    pub recipient: Option<Address>,
    pub ready_at: u64,
}

/// Published by `cancel_fee_change`, withdrawing a proposal before it takes
/// effect — mirrors `RegistryContract::cancel_admin_transfer`'s shape.
#[contractevent(topics = ["fee_change_cancelled"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeChangeCancelled {
    pub deposit_bps: u32,
    pub redemption_bps: u32,
    pub management_bps: u32,
}
