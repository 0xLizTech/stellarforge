#![no_std]

use soroban_sdk::{contract, contractclient, contracterror, contractimpl, contracttype, panic_with_error, symbol_short, Address, Env, Symbol};
use stellarforge_common::{extend_instance, extend_persistent};

const ADMIN: Symbol = symbol_short!("ADMIN");
const COMPLY: Symbol = symbol_short!("COMPLY");
const PAUSED: Symbol = symbol_short!("PAUSED");
const WINDDOWN: Symbol = symbol_short!("WINDDOWN");
const BPS: i128 = 10_000;

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class { Junior = 0, Mezzanine = 1, Senior = 2 }

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClassConfig { pub target_yield_bps: u32, pub min_compliance_level: u32 }

#[contracttype]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ClassState { pub principal: i128, pub accrued_yield: i128, pub impairment: i128 }

#[contracttype]
#[derive(Clone)]
enum DataKey { Config(Class), State(Class), Balance(Class, Address) }

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum TrancheError { Paused = 1, WindDown = 2, InvalidAmount = 3, NotCompliant = 4, LossExceedsPool = 5 }

#[contractclient(name = "ComplianceClient")]
pub trait Compliance { fn level(env: Env, investor: Address) -> u32; }

/// Allocates yield senior-first to target, then mezzanine, with all excess to junior.
pub fn allocate_yield(states: [ClassState; 3], configs: [ClassConfig; 3], amount: i128) -> [i128; 3] {
    let mut left = amount.max(0);
    let mut allocated = [0_i128; 3];
    for index in [2_usize, 1_usize] {
        let target = states[index].principal.saturating_mul(configs[index].target_yield_bps as i128) / BPS;
        let due = target.saturating_sub(states[index].accrued_yield).max(0);
        allocated[index] = due.min(left);
        left -= allocated[index];
    }
    allocated[0] = left;
    allocated
}

/// Applies losses junior-first and returns per-class new impairment plus unabsorbed loss.
pub fn absorb_loss(states: [ClassState; 3], amount: i128) -> ([i128; 3], i128) {
    let mut left = amount.max(0);
    let mut impairment = states.map(|state| state.impairment);
    for index in [0_usize, 1_usize, 2_usize] {
        let capacity = states[index].principal.saturating_sub(impairment[index]).max(0);
        let absorbed = capacity.min(left);
        impairment[index] += absorbed;
        left -= absorbed;
    }
    (impairment, left)
}

/// Allocates available wind-down cash by seniority; each class distributes its allocation pro-rata to holders.
pub fn wind_down_allocations(states: [ClassState; 3], available: i128) -> [i128; 3] {
    let mut left = available.max(0);
    let mut out = [0_i128; 3];
    for index in [2_usize, 1_usize, 0_usize] {
        let claim = states[index].principal.saturating_sub(states[index].impairment).saturating_add(states[index].accrued_yield).max(0);
        out[index] = claim.min(left);
        left -= out[index];
    }
    out
}

#[contract]
pub struct TrancheContract;

#[contractimpl]
impl TrancheContract {
    pub fn __constructor(env: Env, admin: Address, compliance: Address, configs: [ClassConfig; 3]) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN, &admin); env.storage().instance().set(&COMPLY, &compliance);
        env.storage().instance().set(&PAUSED, &false); env.storage().instance().set(&WINDDOWN, &false);
        for (index, class) in [Class::Junior, Class::Mezzanine, Class::Senior].iter().enumerate() {
            env.storage().persistent().set(&DataKey::Config(*class), &configs[index]);
            env.storage().persistent().set(&DataKey::State(*class), &ClassState::default());
        }
    }
    fn admin(env: &Env) -> Address { env.storage().instance().get(&ADMIN).unwrap() }

    /// Deposits principal into a class after its optional compliance-level gate.
    pub fn deposit(env: Env, investor: Address, class: Class, amount: i128) {
        investor.require_auth();
        if env.storage().instance().get(&PAUSED).unwrap_or(false) { panic_with_error!(&env, TrancheError::Paused); }
        if env.storage().instance().get(&WINDDOWN).unwrap_or(false) { panic_with_error!(&env, TrancheError::WindDown); }
        if amount <= 0 { panic_with_error!(&env, TrancheError::InvalidAmount); }
        let config: ClassConfig = env.storage().persistent().get(&DataKey::Config(class)).unwrap();
        if config.min_compliance_level > 0 {
            let compliance: Address = env.storage().instance().get(&COMPLY).unwrap();
            if ComplianceClient::new(&env, &compliance).level(&investor) < config.min_compliance_level { panic_with_error!(&env, TrancheError::NotCompliant); }
        }
        let state_key = DataKey::State(class); let mut state: ClassState = env.storage().persistent().get(&state_key).unwrap_or_default();
        state.principal = state.principal.saturating_add(amount); env.storage().persistent().set(&state_key, &state);
        let balance_key = DataKey::Balance(class, investor.clone()); let balance: i128 = env.storage().persistent().get(&balance_key).unwrap_or(0);
        env.storage().persistent().set(&balance_key, &balance.saturating_add(amount));
        env.events().publish((symbol_short!("tranche"), symbol_short!("deposit"), class, investor), amount);
        extend_persistent(&env, &state_key); extend_persistent(&env, &balance_key); extend_instance(&env);
    }

    /// Distributes yield according to class priority and stores the allocations.
    pub fn distribute_yield(env: Env, amount: i128) -> [i128; 3] {
        let admin = Self::admin(&env); admin.require_auth();
        if amount <= 0 { panic_with_error!(&env, TrancheError::InvalidAmount); }
        let classes = [Class::Junior, Class::Mezzanine, Class::Senior];
        let mut states = classes.map(|class| env.storage().persistent().get(&DataKey::State(class)).unwrap_or_default());
        let configs = classes.map(|class| env.storage().persistent().get(&DataKey::Config(class)).unwrap());
        let allocations = allocate_yield(states, configs, amount);
        for index in 0..3 { states[index].accrued_yield += allocations[index]; env.storage().persistent().set(&DataKey::State(classes[index]), &states[index]); }
        env.events().publish((symbol_short!("tranche"), symbol_short!("yield")), (amount, allocations)); allocations
    }

    /// Applies a realized loss junior-first and records per-class impairment.
    pub fn apply_loss(env: Env, amount: i128) -> [i128; 3] {
        let admin = Self::admin(&env); admin.require_auth();
        if amount <= 0 { panic_with_error!(&env, TrancheError::InvalidAmount); }
        let classes = [Class::Junior, Class::Mezzanine, Class::Senior];
        let mut states = classes.map(|class| env.storage().persistent().get(&DataKey::State(class)).unwrap_or_default());
        let (impairments, unabsorbed) = absorb_loss(states, amount);
        if unabsorbed > 0 { panic_with_error!(&env, TrancheError::LossExceedsPool); }
        for index in 0..3 { states[index].impairment = impairments[index]; env.storage().persistent().set(&DataKey::State(classes[index]), &states[index]); }
        env.events().publish((symbol_short!("tranche"), symbol_short!("loss")), (amount, impairments)); impairments
    }

    /// Pauses or resumes deposits and other normal operations.
    pub fn set_paused(env: Env, paused: bool) { let admin = Self::admin(&env); admin.require_auth(); env.storage().instance().set(&PAUSED, &paused); env.events().publish((symbol_short!("tranche"), symbol_short!("paused")), paused); }
    /// Enters irreversible wind-down and returns current seniority allocations.
    pub fn start_wind_down(env: Env, available: i128) -> [i128; 3] { let admin = Self::admin(&env); admin.require_auth(); env.storage().instance().set(&WINDDOWN, &true); env.storage().instance().set(&PAUSED, &true); let classes = [Class::Junior, Class::Mezzanine, Class::Senior]; let states = classes.map(|class| env.storage().persistent().get(&DataKey::State(class)).unwrap_or_default()); let allocations = wind_down_allocations(states, available); env.events().publish((symbol_short!("tranche"), symbol_short!("winddown")), allocations); allocations }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(principal: i128, accrued: i128, impairment: i128) -> ClassState { ClassState { principal, accrued_yield: accrued, impairment } }
    fn config(bps: u32) -> ClassConfig { ClassConfig { target_yield_bps: bps, min_compliance_level: 0 } }
    #[test]
    fn senior_and_mezzanine_targets_precede_junior_excess() { let out = allocate_yield([state(20,0,0), state(30,0,0), state(50,0,0)], [config(0), config(1000), config(1000)], 12); assert_eq!(out, [4,3,5]); }
    #[test]
    fn ten_percent_loss_hits_twenty_percent_junior_only() { let (out, left) = absorb_loss([state(20,0,0), state(20,0,0), state(60,0,0)], 10); assert_eq!(out, [10,0,0]); assert_eq!(left,0); }
    #[test]
    fn wind_down_pays_by_seniority() { let out = wind_down_allocations([state(20,0,0), state(30,0,0), state(50,0,0)], 70); assert_eq!(out, [0,20,50]); }
}
