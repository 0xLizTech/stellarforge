#![no_std]

//! Protocol fee switch (issue #339).
//!
//! A single, protocol-wide fee rate that other contracts (the vault, and in
//! future the tranche contract) read and apply when they move value, instead
//! of each hard-coding or separately governing its own global cut. Kept as
//! its own tiny contract, the same way `governance`'s vote weight is read
//! through `WeightSourceInterface` rather than folded into the reader: any
//! contract that needs the current rate depends on this interface, not on
//! this crate's storage layout or admin model.
//!
//! The admin here is expected to be the `governance` contract's address (or,
//! before governance exists, a multisig standing in for it) — this crate does
//! not special-case either, it only requires `admin.require_auth()`, exactly
//! like every other admin-gated contract in this workspace.

mod error;
mod events;

pub use error::ProtocolFeeError;
pub use events::{FeeBpsSet, TreasurySet};

use soroban_sdk::{
    contract, contractclient, contractimpl, panic_with_error, symbol_short, Address, Env, Symbol,
};
use stellarforge_common::extend_instance;

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const TREASURY_KEY: Symbol = symbol_short!("TREASURY");
const FEE_BPS_KEY: Symbol = symbol_short!("FEE_BPS");

/// Upper bound on the protocol fee rate, in basis points (50 bps = 0.50%).
///
/// Matches issue #339's acceptance criterion directly: the cap is a constant,
/// not a governance-settable parameter, so raising it requires a contract
/// upgrade, not just a vote.
pub const MAX_FEE_BPS: u32 = 50;

/// Read-only interface for contracts that apply the protocol fee.
///
/// Decoupled from `ProtocolFeeContract`'s own storage and admin logic on
/// purpose: a reader only ever needs the current rate and where to send it.
#[contractclient(name = "ProtocolFeeClient")]
pub trait ProtocolFeeInterface {
    fn fee_bps(env: Env) -> u32;
    fn treasury(env: Env) -> Address;
}

#[contract]
pub struct ProtocolFeeContract;

#[contractimpl]
impl ProtocolFeeContract {
    /// Configures the contract as part of the deploy transaction.
    ///
    /// Default fee is zero (issue #339's "default is zero" objective): this
    /// is the implicit state of an unset `FEE_BPS_KEY`, not a value written
    /// here, so `fee_bps()` is well-defined before `set_fee_bps` is ever
    /// called.
    pub fn __constructor(env: Env, admin: Address, treasury: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&TREASURY_KEY, &treasury);
        extend_instance(&env);
    }

    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&ADMIN_KEY).unwrap()
    }

    pub fn treasury(env: Env) -> Address {
        env.storage().instance().get(&TREASURY_KEY).unwrap()
    }

    /// Current protocol fee rate in basis points. Zero until an admin raises it.
    pub fn fee_bps(env: Env) -> u32 {
        env.storage().instance().get(&FEE_BPS_KEY).unwrap_or(0)
    }

    /// Sets the protocol fee rate. Admin-gated; capped at `MAX_FEE_BPS`.
    pub fn set_fee_bps(env: Env, new_bps: u32) {
        Self::admin(env.clone()).require_auth();
        if new_bps > MAX_FEE_BPS {
            panic_with_error!(&env, ProtocolFeeError::FeeTooHigh);
        }
        let previous_bps = Self::fee_bps(env.clone());
        env.storage().instance().set(&FEE_BPS_KEY, &new_bps);
        extend_instance(&env);

        events::FeeBpsSet {
            previous_bps,
            new_bps,
        }
        .publish(&env);
    }

    /// Repoints where the fee is paid to. Admin-gated.
    pub fn set_treasury(env: Env, treasury: Address) {
        Self::admin(env.clone()).require_auth();
        env.storage().instance().set(&TREASURY_KEY, &treasury);
        extend_instance(&env);

        events::TreasurySet { treasury }.publish(&env);
    }
}
