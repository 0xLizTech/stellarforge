//! Binding to an external historical-balance source used to snapshot vote
//! weight at proposal creation (#336).
//!
//! Declared as a client interface rather than a direct dependency on the
//! `sforge-token` crate, for the same reasons ADR-004 gives for `rwa-asset`'s
//! own binding to `compliance`: governance only needs the shape of one call,
//! and an operator may point it at any contract implementing that shape,
//! without this crate being rebuilt when the token contract changes.
//!
//! The call is `weight_at(id, ledger)`, not a live `balance(id)`: a live read
//! cannot tell "what did this voter hold when the proposal was created" from
//! "what does it hold right now," which is exactly the gap that let a holder
//! vote, transfer, and vote again from a second address under the old
//! balance-capping design. `sforge-token::weight_at` answers the first
//! question directly from its checkpoint history.

use soroban_sdk::{contractclient, Address, Env};

#[contractclient(name = "WeightSourceClient")]
pub trait WeightSourceInterface {
    /// Returns `id`'s weight in the weight-source contract as of `ledger`.
    fn weight_at(env: Env, id: Address, ledger: u32) -> i128;
}
