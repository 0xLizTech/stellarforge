//! Contract event definitions for the tranche contract.
//!
//! Topic lists and data formats match Stellar token conventions (SEP-41)
//! and other StellarForge contracts for consistent on-chain indexing.

use soroban_sdk::{contractevent, Address};

/// Published by `deposit`: user deposits underlying assets into a tranche class.
/// Topics include the depositor address and the tranche class id.
/// Data includes the deposit amount in underlying tokens and the class tokens minted.
#[contractevent(topics = ["deposit"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deposit {
    #[topic]
    pub from: Address,
    #[topic]
    pub class_id: u32,
    pub amount: i128,
    pub class_tokens: i128,
}

/// Published by `transfer`: class tokens transferred between addresses.
/// Topics include from and to addresses.
/// Data includes the class id and amount transferred.
#[contractevent(topics = ["transfer"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Transfer {
    #[topic]
    pub from: Address,
    #[topic]
    pub to: Address,
    pub class_id: u32,
    pub amount: i128,
}

/// Published by `approve`: delegate spending of class tokens.
/// Topics include owner and spender addresses.
/// Data includes the class id, amount, and expiration ledger.
#[contractevent(topics = ["approve"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approve {
    #[topic]
    pub owner: Address,
    #[topic]
    pub spender: Address,
    pub class_id: u32,
    pub amount: i128,
    pub live_until_ledger: u32,
}

/// Published by `set_paused`: contract pauses or unpauses.
#[contractevent(topics = ["paused"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paused {
    pub paused: bool,
}

/// Published by `transfer_admin`: admin role is transferred.
#[contractevent(topics = ["transfer_admin"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferred {
    #[topic]
    pub previous: Address,
    pub new_admin: Address,
}

/// Published by `set_class_cap`: tranche class cap is configured or updated.
#[contractevent(topics = ["set_class_cap"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClassCapSet {
    pub class_id: u32,
    pub cap: i128,
}
