#![no_std]

//! `SFORGE` token — non-transferable governance voting power (ADR-011).
//!
//! Scaffold only (issue #332): the crate builds and has an admin-authorized
//! constructor, the same minimum every other contract in this workspace
//! starts from (see `registry::RegistryContract::__constructor`). The token's
//! actual earn/decay/soulbound behavior, described in ADR-011, is a separate,
//! later issue — this one exists so that work has a crate to land in.

mod error;
mod events;

pub use error::SforgeTokenError;

use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, Symbol};
use stellarforge_common::extend_instance;

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");

#[contract]
pub struct SforgeTokenContract;

#[contractimpl]
impl SforgeTokenContract {
    /// Configures the contract as part of the deploy transaction.
    ///
    /// A constructor rather than a separate `initialize` entry point, for the
    /// same reason as the rest of the workspace (ADR-003): a separate call
    /// would leave a window in which the contract exists with no admin and
    /// anyone may name themselves. `require_auth` on `admin` still applies, so
    /// a deployer cannot hand the role to a key whose holder has not signed
    /// for it.
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN_KEY, &admin);
        extend_instance(&env);
    }

    /// The configured admin. Exists now so a constructor test has something
    /// observable to assert on without the admin's own authorization record.
    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&ADMIN_KEY).unwrap()
    }
}
