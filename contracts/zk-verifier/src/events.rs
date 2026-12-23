//! Contract event definitions.
//!
//! Every state change publishes one event, so a monitor does not have to poll
//! storage. Topic lists follow `compliance`: the entry point name first, then
//! the identifier acted on.

use soroban_sdk::{contractevent, Address, BytesN};

/// Published by `verify_and_consume` once a proof is accepted and its
/// nullifier recorded.
#[contractevent(topics = ["proof_consumed"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProofConsumed {
    #[topic]
    pub nullifier: BytesN<32>,
    pub consumer: Address,
    pub level: u32,
    pub expires_ledger: u32,
}

/// Published by `set_verifying_key`. Rotating the key invalidates every proof
/// made against the old circuit, so it is announced.
#[contractevent(topics = ["verifying_key_set"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifyingKeySet {
    pub ic_len: u32,
}

/// Published by `set_consumer`.
#[contractevent(topics = ["consumer_set"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsumerSet {
    #[topic]
    pub consumer: Address,
    pub allowed: bool,
}

/// Published by `propose_admin`.
#[contractevent(topics = ["propose_admin"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferProposed {
    #[topic]
    pub current: Address,
    pub proposed_admin: Address,
}

/// Published by `accept_admin`.
#[contractevent(topics = ["accept_admin"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferred {
    #[topic]
    pub previous: Address,
    pub new_admin: Address,
}

/// Published by `cancel_admin_transfer`.
#[contractevent(topics = ["cancel_admin_transfer"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferCancelled {
    #[topic]
    pub cancelled_proposed_admin: Address,
}
