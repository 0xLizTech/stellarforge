#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractimpl, contracttype, panic_with_error,
    symbol_short, Address, Env, Symbol,
};
use stellarforge_common::extend_instance;

const ADMIN: Symbol = symbol_short!("ADMIN");
const ROUTER: Symbol = symbol_short!("ROUTER");
const COMPLY: Symbol = symbol_short!("COMPLY");

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Trader(Address),
    Asset(Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum AdapterError {
    UnauthorizedTrader = 1,
    AssetNotAllowed = 2,
    ComplianceRejected = 3,
    InvalidAmount = 4,
}

#[contractclient(name = "ComplianceClient")]
pub trait Compliance {
    fn is_allowed(env: Env, account: Address, asset: Address) -> bool;
}

#[contractclient(name = "RouterClient")]
pub trait Router {
    fn swap(
        env: Env,
        trader: Address,
        token_in: Address,
        token_out: Address,
        amount_in: i128,
    ) -> i128;
}

#[contract]
pub struct LiquidityPoolAdapter;

#[contractimpl]
impl LiquidityPoolAdapter {
    /// Initializes the adapter with independently controlled router and compliance contracts.
    pub fn __constructor(env: Env, admin: Address, router: Address, compliance: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&ROUTER, &router);
        env.storage().instance().set(&COMPLY, &compliance);
    }

    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&ADMIN).unwrap()
    }

    /// Allows or blocks a trader at the adapter boundary.
    pub fn set_trader_allowed(env: Env, trader: Address, allowed: bool) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        env.storage().persistent().set(&DataKey::Trader(trader.clone()), &allowed);
        env.events().publish((symbol_short!("trader"), trader), allowed);
        extend_instance(&env);
    }

    /// Allows or blocks a token as either side of a swap.
    pub fn set_asset_allowed(env: Env, asset: Address, allowed: bool) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        env.storage().persistent().set(&DataKey::Asset(asset.clone()), &allowed);
        env.events().publish((symbol_short!("asset"), asset), allowed);
        extend_instance(&env);
    }

    /// Executes an allowlisted swap after compliance approves both token sides.
    pub fn swap(
        env: Env,
        trader: Address,
        token_in: Address,
        token_out: Address,
        amount_in: i128,
    ) -> i128 {
        trader.require_auth();
        if amount_in <= 0 {
            panic_with_error!(&env, AdapterError::InvalidAmount);
        }
        if !env.storage().persistent().get(&DataKey::Trader(trader.clone())).unwrap_or(false) {
            panic_with_error!(&env, AdapterError::UnauthorizedTrader);
        }
        let input_allowed = env.storage().persistent().get(&DataKey::Asset(token_in.clone())).unwrap_or(false);
        let output_allowed = env.storage().persistent().get(&DataKey::Asset(token_out.clone())).unwrap_or(false);
        if !input_allowed || !output_allowed {
            panic_with_error!(&env, AdapterError::AssetNotAllowed);
        }
        let compliance: Address = env.storage().instance().get(&COMPLY).unwrap();
        let screening = ComplianceClient::new(&env, &compliance);
        if !screening.is_allowed(&trader, &token_in) || !screening.is_allowed(&trader, &token_out) {
            panic_with_error!(&env, AdapterError::ComplianceRejected);
        }
        let router: Address = env.storage().instance().get(&ROUTER).unwrap();
        let amount_out = RouterClient::new(&env, &router)
            .swap(&trader, &token_in, &token_out, &amount_in);
        env.events().publish(
            (symbol_short!("swap"), trader, token_in, token_out),
            (amount_in, amount_out),
        );
        extend_instance(&env);
        amount_out
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::{Address as _, AuthorizedFunction, AuthorizedInvocation};
    use soroban_sdk::{IntoVal, Symbol};

    #[test]
    fn constructor_requires_admin_authorization() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let router = Address::generate(&env);
        let compliance = Address::generate(&env);
        let id = env.register(LiquidityPoolAdapter, (&admin, &router, &compliance));
        assert_eq!(
            env.auths(),
            std::vec![(admin.clone(), AuthorizedInvocation {
                function: AuthorizedFunction::Contract((
                    id,
                    Symbol::new(&env, "__constructor"),
                    (admin, router, compliance).into_val(&env),
                )),
                sub_invocations: std::vec![],
            })]
        );
    }

    #[test]
    #[should_panic(expected = "Error(Contract, #1)")]
    fn blocks_a_trader_before_external_calls() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let router = Address::generate(&env);
        let compliance = Address::generate(&env);
        let trader = Address::generate(&env);
        let token_in = Address::generate(&env);
        let token_out = Address::generate(&env);
        let id = env.register(LiquidityPoolAdapter, (&admin, &router, &compliance));
        LiquidityPoolAdapterClient::new(&env, &id)
            .swap(&trader, &token_in, &token_out, &100);
    }
}
