//! SEP-41 token interface for interacting with the underlying asset.

use soroban_sdk::{
    contract, contractclient, contracttype, Address, Env, MuxedAddress, String, Symbol,
};

/// SEP-41 token client interface for the underlying RWA asset.
#[derive(Clone)]
#[contractclient(crate = "crate")]
pub trait UnderlyingTokenInterface {
    /// Returns the balance of `id`.
    fn balance(env: Env, id: Address) -> i128;

    /// Returns the total supply of the token.
    fn total_supply(env: Env) -> i128;

    /// Transfer `amount` from `from` to `to`. Caller must be `from` or authorized by `from`.
    fn transfer(env: Env, from: Address, to: MuxedAddress, amount: i128) -> ();

    /// Returns the number of decimals used to represent amounts.
    fn decimals(env: Env) -> u32;

    /// Returns the name of the token.
    fn name(env: Env) -> String;

    /// Returns the symbol of the token.
    fn symbol(env: Env) -> String;
}

pub type UnderlyingTokenClient<'a> = Client<'a>;

#[contractclient(crate = "crate")]
pub trait Client<'a> {
    fn balance(id: &Address) -> i128;

    fn total_supply() -> i128;

    fn transfer(from: &Address, to: &MuxedAddress, amount: &i128) -> ();

    fn decimals() -> u32;

    fn name() -> String;

    fn symbol() -> String;
}
