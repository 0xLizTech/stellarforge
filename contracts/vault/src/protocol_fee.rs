//! Binding to the external protocol-wide fee switch contract (#339, #340).
//!
//! Declared as a client interface following ADR-004 (the same pattern as
//! [`crate::compliance::ComplianceInterface`] and `governance`'s
//! `WeightSourceInterface`): the vault only needs the shape of these two
//! calls, and an operator may point it at any contract implementing them
//! without rebuilding this crate.

use soroban_sdk::{contractclient, Address, Env};

#[contractclient(name = "ProtocolFeeClient")]
pub trait ProtocolFeeInterface {
    /// Current protocol-wide fee rate, in basis points.
    fn fee_bps(env: Env) -> u32;
    /// Where the protocol fee is paid.
    fn treasury(env: Env) -> Address;
}
