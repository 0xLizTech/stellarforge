#![no_std]

//! Shared building blocks for the StellarForge contracts.
//!
//! Only policy that must be identical across contracts belongs here. Contract
//! logic stays in its own crate: the protocol's composability guarantee is
//! that each contract is independently deployable, and this crate is a
//! compile-time library, never a deployed contract.

pub mod migration;
pub mod storage;
pub mod swap_guard;

pub use migration::{read_schema_version, write_schema_version, SCHEMA_VERSION_KEY};
pub use storage::{extend_instance, extend_persistent};
pub use swap_guard::{validate_swap_protection, SwapProtectionError};
