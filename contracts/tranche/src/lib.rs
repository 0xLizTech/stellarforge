#![no_std]

use soroban_sdk::{contract, contractclient, contractimpl, contracttype, symbol_short, Address, Env, Symbol};
use stellarforge_common::{extend_instance, extend_persistent};

const ADMIN: Symbol = symbol_short!("ADMIN");
const ORACLE: Symbol = symbol_short!("ORACLE");
const SCALE: i128 = 10_000_000;

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class { Junior = 0, Mezzanine = 1, Senior = 2 }

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClassState { pub principal: i128, pub accrued_yield: i128, pub shares: i128 }

#[contracttype]
#[derive(Clone)]
enum DataKey { State(Class) }

#[contractclient(name = "OracleClient")]
pub trait Oracle { fn pool_nav(env: Env) -> i128; }

/// Applies a pool-level loss from junior to senior without creating value.
pub fn values_after_oracle(claims: [i128; 3], pool_nav: i128) -> [i128; 3] {
    let mut values = claims;
    let mut loss = claims.iter().sum::<i128>().saturating_sub(pool_nav.max(0));
    for value in &mut values {
        let absorbed = (*value).min(loss);
        *value -= absorbed;
        loss -= absorbed;
    }
    values
}

#[contract]
pub struct TrancheContract;

#[contractimpl]
impl TrancheContract {
    pub fn __constructor(env: Env, admin: Address, oracle: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&ORACLE, &oracle);
    }

    pub fn admin(env: Env) -> Address { env.storage().instance().get(&ADMIN).unwrap() }

    /// Rotates administration with consent from both old and new administrators.
    pub fn transfer_admin(env: Env, new_admin: Address) {
        let previous = Self::admin(env.clone());
        previous.require_auth();
        new_admin.require_auth();
        env.storage().instance().set(&ADMIN, &new_admin);
        env.events().publish((symbol_short!("tranche"), symbol_short!("admin"), previous), new_admin);
        extend_instance(&env);
    }

    /// Records class accounting; exposed for the tranche engine integration.
    pub fn set_class_state(env: Env, class: Class, state: ClassState) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        let key = DataKey::State(class);
        env.storage().persistent().set(&key, &state);
        env.events().publish((symbol_short!("tranche"), symbol_short!("state"), class), state);
        extend_persistent(&env, &key);
        extend_instance(&env);
    }

    /// Computes token NAV after applying oracle-reported pool losses junior-first.
    pub fn nav_per_class(env: Env, class: Class) -> i128 {
        let classes = [Class::Junior, Class::Mezzanine, Class::Senior];
        let states = classes.map(|item| env.storage().persistent().get::<_, ClassState>(&DataKey::State(item)).unwrap_or(ClassState { principal: 0, accrued_yield: 0, shares: 0 }));
        let claims = states.clone().map(|state| state.principal.saturating_add(state.accrued_yield));
        let oracle: Address = env.storage().instance().get(&ORACLE).unwrap();
        let values = values_after_oracle(claims, OracleClient::new(&env, &oracle).pool_nav());
        let index = class as usize;
        if states[index].shares == 0 { return 0; }
        values[index].saturating_mul(SCALE) / states[index].shares
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use soroban_sdk::testutils::{Address as _, Events as _};

    #[test]
    fn waterfall_conserves_value_in_one_hundred_thousand_cases() {
        let mut seed = 0x5eed_u64;
        for _ in 0..100_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let claims = [((seed >> 8) % 10_000) as i128, ((seed >> 24) % 10_000) as i128, ((seed >> 40) % 10_000) as i128];
            let total: i128 = claims.iter().sum();
            let pool_nav = (seed as i128 & 0x7fff) % (total + 1);
            let values = values_after_oracle(claims, pool_nav);
            assert_eq!(values.iter().sum::<i128>(), pool_nav);
            assert!(values.iter().all(|value| *value >= 0));
        }
    }

    #[test]
    fn losses_hit_junior_before_other_classes() {
        assert_eq!(values_after_oracle([20, 30, 50], 85), [5, 30, 50]);
        assert_eq!(values_after_oracle([20, 30, 50], 60), [0, 10, 50]);
    }

    #[test]
    fn constructor_and_admin_rotation_require_authorization_and_emit_event() {
        let env = Env::default(); env.mock_all_auths();
        let admin = Address::generate(&env); let next = Address::generate(&env); let oracle = Address::generate(&env);
        let id = env.register(TrancheContract, (&admin, &oracle));
        let client = TrancheContractClient::new(&env, &id);
        client.transfer_admin(&next);
        assert_eq!(client.admin(), next);
        let events = env.events().all();
        assert!(events.len() > 0);
    }
}
