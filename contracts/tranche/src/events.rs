//! Contract event definitions for the tranche contract.
//!
//! Each event type is emitted exactly once per state-changing operation.
//! Topic strings are stable: changing them is a breaking change for indexers.

use soroban_sdk::{contractevent, Address};

/// Emitted by `initialize` after a valid [`PoolConfig`] is accepted and stored.
///
/// Indexers use this to discover new tranche pool deployments and their initial
/// configuration without scanning storage.
///
/// [`PoolConfig`]: crate::PoolConfig
#[contractevent(topics = ["pool_configured"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PoolConfigured {
    /// The admin that called `initialize`.
    #[topic]
    pub admin: Address,
    /// Number of tranche classes in this pool.
    pub class_count: u32,
    /// Underlying token contract address.
    pub underlying: Address,
}

/// Emitted by `set_paused`.
#[contractevent(topics = ["paused"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paused {
    pub paused: bool,
}
