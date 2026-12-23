//! Compliance contract interface for KYC/AML screening.

use soroban_sdk::{contract, contractclient, Address, Env, String};

/// Compliance contract client for KYC record verification.
#[derive(Clone)]
#[contractclient(crate = "crate")]
pub trait ComplianceInterface {
    /// Checks if an address is compliant at the required level.
    fn get_kyc(env: Env, account: Address) -> Option<(u32, u64, String)>;
}

pub type ComplianceClient<'a> = Client<'a>;

#[contractclient(crate = "crate")]
pub trait Client<'a> {
    fn get_kyc(account: &Address) -> Option<(u32, u64, String)>;
}
