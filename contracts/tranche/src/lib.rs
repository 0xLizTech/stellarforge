#![no_std]
use soroban_sdk::{contract, contracterror, contractimpl, contracttype, panic_with_error, symbol_short, Address, BytesN, Env, Symbol};

const ADMIN: Symbol = symbol_short!("ADMIN");
const REPORTER: Symbol = symbol_short!("REPORTER");
const MAX_LOSS: Symbol = symbol_short!("MAXLOSS");
const TOTAL_LOSS: Symbol = symbol_short!("LOSS");

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum TrancheError { InvalidAmount = 1, ReportTooLarge = 2 }

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultReport { pub reporter: Address, pub amount: i128, pub evidence_hash: BytesN<32>, pub ledger: u32 }

#[contract]
pub struct TrancheContract;

#[contractimpl]
impl TrancheContract {
    pub fn __constructor(env: Env, admin: Address, loss_reporter: Address, max_loss_per_report: i128) {
        admin.require_auth(); loss_reporter.require_auth();
        if max_loss_per_report <= 0 { panic_with_error!(&env, TrancheError::InvalidAmount); }
        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&REPORTER, &loss_reporter);
        env.storage().instance().set(&MAX_LOSS, &max_loss_per_report);
        env.storage().instance().set(&TOTAL_LOSS, &0_i128);
    }

    /// Replaces the authorized reporter with consent from admin and incoming reporter.
    pub fn set_loss_reporter(env: Env, reporter: Address) {
        let admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        admin.require_auth(); reporter.require_auth();
        env.storage().instance().set(&REPORTER, &reporter);
        env.events().publish((symbol_short!("tranche"), symbol_short!("reporter")), reporter);
    }

    /// Records a bounded realized loss from the sole authorized reporter.
    pub fn report_default(env: Env, amount: i128, evidence_hash: BytesN<32>) -> DefaultReport {
        let reporter: Address = env.storage().instance().get(&REPORTER).unwrap();
        reporter.require_auth();
        if amount <= 0 { panic_with_error!(&env, TrancheError::InvalidAmount); }
        let max: i128 = env.storage().instance().get(&MAX_LOSS).unwrap();
        if amount > max { panic_with_error!(&env, TrancheError::ReportTooLarge); }
        let total: i128 = env.storage().instance().get(&TOTAL_LOSS).unwrap_or(0);
        env.storage().instance().set(&TOTAL_LOSS, &total.saturating_add(amount));
        let report = DefaultReport { reporter: reporter.clone(), amount, evidence_hash, ledger: env.ledger().sequence() };
        env.events().publish((symbol_short!("tranche"), symbol_short!("default"), reporter), report.clone());
        report
    }
    pub fn total_reported_loss(env: Env) -> i128 { env.storage().instance().get(&TOTAL_LOSS).unwrap_or(0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::Address as _;
    #[test]
    fn bounded_authorized_report_is_recorded() {
        let env = Env::default(); env.mock_all_auths();
        let admin = Address::generate(&env); let reporter = Address::generate(&env);
        let id = env.register(TrancheContract, (&admin, &reporter, &100_i128));
        let client = TrancheContractClient::new(&env, &id);
        let hash = BytesN::from_array(&env, &[7; 32]);
        assert_eq!(client.report_default(&40, &hash).amount, 40);
        assert_eq!(client.total_reported_loss(), 40);
    }
    #[test]
    #[should_panic(expected = "Error(Contract, #2)")]
    fn one_report_cannot_exceed_the_bound() {
        let env = Env::default(); env.mock_all_auths();
        let admin = Address::generate(&env); let reporter = Address::generate(&env);
        let id = env.register(TrancheContract, (&admin, &reporter, &100_i128));
        TrancheContractClient::new(&env, &id).report_default(&101, &BytesN::from_array(&env, &[0; 32]));
    }
}
