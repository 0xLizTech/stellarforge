//! Contract event definitions.
//!
//! Every state change publishes one event, so a monitor does not have to poll
//! storage. Topic lists follow `compliance`: the entry point name first, then
//! the identifier acted on.

use soroban_sdk::{contractevent, Address, BytesN, Symbol};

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

/// Published when a circuit's key is registered or rotated: by the
/// constructor, `set_circuit_key` and `set_verifying_key`. `vk_hash` is the
/// SHA-256 of the key's XDR, so a monitor can compare it with the hash
/// published for a ceremony.
#[contractevent(topics = ["verifying_key_set"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifyingKeySet {
    #[topic]
    pub circuit_id: Symbol,
    pub vk_hash: BytesN<32>,
}

/// Published by `remove_circuit_key`.
#[contractevent(topics = ["circuit_key_removed"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircuitKeyRemoved {
    #[topic]
    pub circuit_id: Symbol,
}

/// Published by `set_consumer_circuit`.
#[contractevent(topics = ["consumer_circuit_set"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsumerCircuitSet {
    #[topic]
    pub consumer: Address,
    pub circuit_id: Symbol,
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
