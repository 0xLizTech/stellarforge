#![cfg(test)]

use soroban_sdk::{
    contract, contractimpl,
    testutils::{storage::Instance as _, Address as _, Events as _, Ledger, MuxedAddress as _},
    Address, Env, MuxedAddress, String,
};

use compliance::{ComplianceContract, ComplianceContractClient, KycRecord};
use contracts_vault::{
    Asset, DataKey, OptionalOracleSource, OracleSet, OracleSource, PriceData, VaultConfig,
    VaultContract, VaultContractClient, VaultError, MAX_LOCKUP_SECS, NAV_DECIMALS,
    testutils::{
        storage::{Instance as _, Persistent as _},
        Address as _, Events as _, Ledger, MockAuth, MockAuthInvoke, MuxedAddress as _,
    },
    Address, Env, Event as _, IntoVal, MuxedAddress, String,
    Address, Env, Event, MuxedAddress, String,
};

use compliance::{ComplianceContract, ComplianceContractClient, KycRecord};
use stellarforge_common::storage::INSTANCE_BUMP_AMOUNT;
use vault::{
    Approve, Asset, DataKey, Deposit, NavData, OracleSet, OracleSource, PriceData, Redeem,
    SetOracles, Transfer, TransferFrom, VaultConfig, VaultContract, VaultContractClient, VaultError,
    Asset, DataKey, Deposit, NavData, OracleSet, OracleSource, PriceData, Redeem, SecondaryOracle,
    SetOracles, Transfer, VaultConfig, VaultContract, VaultContractClient, VaultError,
    MAX_LOCKUP_SECS, NAV_DECIMALS,
};
use stellarforge_common::storage::INSTANCE_BUMP_AMOUNT;

// ─── Test Helpers & Fixtures ──────────────────────────────────────────────────

#[contract]
struct MockToken;

#[contractimpl]
impl MockToken {
    pub fn decimals(_env: Env) -> u32 {
        7
    }
    pub fn balance(_env: Env, _id: Address) -> i128 {
        1_000_000_000
    }
    pub fn transfer(_env: Env, _from: Address, _to: MuxedAddress, _amount: i128) {}
}

#[contract]
struct MockOracle;

#[contractimpl]
impl MockOracle {
    pub fn base(env: Env) -> Asset {
        env.storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("BASE"))
            .unwrap_or(Asset::Other(soroban_sdk::symbol_short!("USD")))
    }
    pub fn decimals(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("DEC"))
            .unwrap_or(7)
    }
    pub fn lastprice(env: Env, _asset: Asset) -> Option<PriceData> {
        let price = env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("PRICE"))
            .unwrap_or(10_000_000_i128);
        let ts = env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("TS"))
            .unwrap_or(env.ledger().timestamp());
        Some(PriceData {
            price,
            timestamp: ts,
        })
    }
}

struct TestHarness {
    env: Env,
    admin: Address,
    contract_id: Address,
    client: VaultContractClient<'static>,
    underlying: Address,
    compliance_id: Option<Address>,
}

impl TestHarness {
    fn set_balance(&self, holder: &Address, amount: i128) {
        self.env.as_contract(&self.contract_id, || {
            self.env
                .storage()
                .persistent()
                .set(&DataKey::Balance(holder.clone()), &amount);
            let current_total: i128 = self
                .env
                .storage()
                .persistent()
                .get(&DataKey::TotalSupply)
                .unwrap_or(0);
            self.env
                .storage()
                .persistent()
                .set(&DataKey::TotalSupply, &(current_total + amount));
        });
    }

    fn set_locked_until(&self, holder: &Address, timestamp: u64) {
        self.env.as_contract(&self.contract_id, || {
            self.env
                .storage()
                .persistent()
                .set(&DataKey::LockedUntil(holder.clone()), &timestamp);
        });
    }
}

fn setup_vault(compliance: Option<Address>, min_level: u32) -> TestHarness {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying: underlying.clone(),
        exchange_rate: 2,
        max_share_supply: 1_000_000_000,
        lockup_secs: 86400,
        name: String::from_str(&env, "Institutional RWA Vault Share"),
        symbol: String::from_str(&env, "vRWA-01"),
        compliance: compliance.clone(),
        min_compliance_level: min_level,
    };

    let contract_id = env.register(VaultContract, (&admin, &config));
    let client = VaultContractClient::new(&env, &contract_id);

    TestHarness {
        env,
        admin,
        contract_id,
        client,
        underlying,
        compliance_id: compliance,
    }
}

fn default_setup() -> TestHarness {
    setup_vault(None, 0)
}

fn setup_with_compliance() -> TestHarness {
    let env = Env::default();
    env.mock_all_auths();
    let comp_admin = Address::generate(&env);
    let comp_id = env.register(ComplianceContract, (&comp_admin,));

    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying: underlying.clone(),
        exchange_rate: 1,
        max_share_supply: 10_000_000,
        lockup_secs: 3600,
        name: String::from_str(&env, "Compliant Vault Share"),
        symbol: String::from_str(&env, "cVAULT"),
        compliance: Some(comp_id.clone()),
        min_compliance_level: 2,
    };

    let contract_id = env.register(VaultContract, (&admin, &config));
    let client = VaultContractClient::new(&env, &contract_id);

    TestHarness {
        env,
        admin,
        contract_id,
        client,
        underlying,
        compliance_id: Some(comp_id),
    }
}

// ─── 1. Configuration & Constructor Tests ─────────────────────────────────────

#[test]
fn test_constructor_initial_state() {
    let h = default_setup();
    assert_eq!(h.client.admin(), h.admin);
    assert_eq!(h.client.paused(), false);
    assert_eq!(h.client.decimals(), 7);
    assert_eq!(h.client.total_supply(), 0);
    assert_eq!(h.client.underlying_held(), 0);
    assert_eq!(
        h.client.name(),
        String::from_str(&h.env, "Institutional RWA Vault Share")
    );
    assert_eq!(h.client.symbol(), String::from_str(&h.env, "vRWA-01"));

    let cfg = h.client.config();
    assert_eq!(cfg.underlying, h.underlying);
    assert_eq!(cfg.exchange_rate, 2);
    assert_eq!(cfg.max_share_supply, 1_000_000_000);
    assert_eq!(cfg.lockup_secs, 86400);
}

#[test]
#[should_panic(expected = "Error(Contract, #2)")]
fn test_constructor_rejects_zero_exchange_rate() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 0,
        max_share_supply: 1_000,
        lockup_secs: 60,
        name: String::from_str(&env, "V"),
        symbol: String::from_str(&env, "V"),
        compliance: None,
        min_compliance_level: 0,
    };

    env.register(VaultContract, (&admin, &config));
}

#[test]
#[should_panic(expected = "Error(Contract, #3)")]
fn test_constructor_rejects_negative_max_supply() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: -1,
        lockup_secs: 60,
        name: String::from_str(&env, "V"),
        symbol: String::from_str(&env, "V"),
        compliance: None,
        min_compliance_level: 0,
    };

    env.register(VaultContract, (&admin, &config));
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_constructor_rejects_excessive_lockup() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: 1_000,
        lockup_secs: MAX_LOCKUP_SECS + 1,
        name: String::from_str(&env, "V"),
        symbol: String::from_str(&env, "V"),
        compliance: None,
        min_compliance_level: 0,
    };

    env.register(VaultContract, (&admin, &config));
}

#[test]
#[should_panic(expected = "Error(Contract, #5)")]
fn test_constructor_rejects_empty_name() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: 1_000,
        lockup_secs: 60,
        name: String::from_str(&env, ""),
        symbol: String::from_str(&env, "V"),
        compliance: None,
        min_compliance_level: 0,
    };

    env.register(VaultContract, (&admin, &config));
}

#[test]
#[should_panic(expected = "Error(Contract, #5)")]
fn test_constructor_rejects_empty_symbol() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: 1_000,
        lockup_secs: 60,
        name: String::from_str(&env, "V"),
        symbol: String::from_str(&env, ""),
        compliance: None,
        min_compliance_level: 0,
    };

    env.register(VaultContract, (&admin, &config));
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_constructor_rejects_non_token_underlying() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let fake_underlying = Address::generate(&env);

    let config = VaultConfig {
        underlying: fake_underlying,
        exchange_rate: 1,
        max_share_supply: 1_000,
        lockup_secs: 60,
        name: String::from_str(&env, "Vault"),
        symbol: String::from_str(&env, "V"),
        compliance: None,
        min_compliance_level: 0,
    };

    env.register(VaultContract, (&admin, &config));
}

#[test]
#[should_panic(expected = "Error(Contract, #16)")]
fn test_constructor_rejects_compliance_level_above_max() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: 1_000,
        lockup_secs: 60,
        name: String::from_str(&env, "Vault"),
        symbol: String::from_str(&env, "V"),
        compliance: None,
        min_compliance_level: 4,
    };

    env.register(VaultContract, (&admin, &config));
}

// ─── 2. Emergency Pause & Admin Handover Tests ────────────────────────────────

#[test]
fn test_set_paused_takes_effect_in_same_ledger() {
    let h = default_setup();
    assert_eq!(h.client.paused(), false);

    h.client.set_paused(&true);
    assert_eq!(h.client.paused(), true);

    h.client.set_paused(&false);
    assert_eq!(h.client.paused(), false);
}

#[test]
fn test_state_changes_rejected_when_paused() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 1000);

    h.client.set_paused(&true);

    let muxed_bob = MuxedAddress::from(bob.clone());
    assert_eq!(
        h.client.try_transfer(&alice, &muxed_bob, &100),
        Err(Ok(VaultError::ContractPaused.into()))
    );

    assert_eq!(
        h.client.try_approve(&alice, &bob, &500, &1000),
        Err(Ok(VaultError::ContractPaused.into()))
    );

    assert_eq!(
        h.client.try_transfer_from(&bob, &alice, &bob, &100),
        Err(Ok(VaultError::ContractPaused.into()))
    );

    assert_eq!(
        h.client.try_deposit(&alice, &100),
        Err(Ok(VaultError::ContractPaused.into()))
    );
    assert_eq!(
        h.client.try_redeem(&alice, &100),
        Err(Ok(VaultError::ContractPaused.into()))
    );
}

#[test]
fn test_transfer_admin_dual_auth() {
    let h = default_setup();
    let new_admin = Address::generate(&h.env);

    h.env.mock_auths(&[MockAuth {
        address: &h.admin,
        invoke: &MockAuthInvoke {
            contract: &h.contract_id,
            fn_name: "transfer_admin",
            args: (new_admin.clone(),).into_val(&h.env),
            sub_invokes: &[],
        },
    }]);
    assert!(h.client.try_transfer_admin(&new_admin).is_err());
    assert_eq!(h.client.admin(), h.admin);

    h.env.mock_all_auths();
    h.client.transfer_admin(&new_admin);
    assert_eq!(h.client.admin(), new_admin);
}

#[test]
fn test_fee_accounting_and_management_accrual() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let recipient = Address::generate(&h.env);
    h.client
        .set_fees(&500, &500, &100, &Some(recipient.clone()));
    // Fees charged by deposit/redeem are whatever apply_fees last applied —
    // still zero immediately after set_fees, which only proposes (#341).
    h.env.ledger().set_timestamp(1);
    assert_eq!(h.client.deposit(&alice, &100), 100);
    assert_eq!(h.client.underlying_held(), 100);
    h.client.redeem(&alice, &100);

    h.env.ledger().set_timestamp(48 * 60 * 60 + 1);
    h.client.apply_fees();

    h.env.ledger().set_timestamp(48 * 60 * 60 + 1_000);
    // 5% deposit fee: 100 received, 5 sent to recipient, 95 held and shares issued.
    assert_eq!(h.client.deposit(&alice, &100), 190);
    assert_eq!(h.client.underlying_held(), 95);
    assert_eq!(h.client.balance(&alice), 190);

    h.env.ledger().set_timestamp(48 * 60 * 60 + 1_000 + 31_536_000);
    // 1% annual management fee on 190 shares, rounded down to 1 share.
    // Redeem 100 shares (50 underlying): a 5% fee sends 2 to the recipient.
    assert_eq!(h.client.redeem(&alice, &100), 48);
    assert_eq!(h.client.balance(&recipient), 1);
    assert_eq!(h.client.underlying_held(), 45);
}

#[test]
fn test_fee_configuration_enforces_rate_limit_and_recipient() {
    let h = default_setup();
    let recipient = Address::generate(&h.env);
    assert_eq!(
        h.client.try_set_fees(&501, &0, &0, &Some(recipient)),
        Err(Ok(VaultError::InvalidFeeRate.into()))
    );
    assert_eq!(
        h.client.try_set_fees(&1, &0, &0, &None),
        Err(Ok(VaultError::MissingFeeRecipient.into()))
    );
    assert_eq!(
        h.client
            .try_set_fees(&1, &0, &0, &Some(h.contract_id.clone())),
        Err(Ok(VaultError::InvalidFeeRecipient.into()))
    );
}

/// Issue #341: a fee change is never live immediately — only a timelocked
/// proposal followed by a separate, later `apply_fees` call can make one
/// take effect. This is deliberately not the old `set_fees`-applies-
/// immediately behavior `test_fee_accounting_and_management_accrual` used to
/// exercise before this issue.
#[test]
fn test_fee_change_requires_a_timelock() {
    let h = default_setup();
    let recipient = Address::generate(&h.env);

    // Nothing proposed yet: applying or cancelling both fail.
    assert_eq!(
        h.client.try_apply_fees(),
        Err(Ok(VaultError::NoPendingFeeChange.into()))
    );
    assert_eq!(
        h.client.try_cancel_fee_change(),
        Err(Ok(VaultError::NoPendingFeeChange.into()))
    );

    h.env.ledger().set_timestamp(10_000);
    h.client
        .set_fees(&500, &500, &100, &Some(recipient.clone()));
    assert_eq!(h.client.fee_config().deposit_bps, 0, "not live yet");
    let pending = h.client.pending_fee_change().unwrap();
    assert_eq!(pending.deposit_bps, 500);
    assert_eq!(pending.ready_at, 10_000 + 48 * 60 * 60);

    // Too early: applying fails, the immediate change this issue closes.
    h.env.ledger().set_timestamp(10_000 + 48 * 60 * 60 - 1);
    assert_eq!(
        h.client.try_apply_fees(),
        Err(Ok(VaultError::FeeChangeNotReady.into()))
    );
    assert_eq!(h.client.fee_config().deposit_bps, 0);

    // Exactly at the deadline: applying succeeds, and a second apply with
    // nothing pending fails.
    h.env.ledger().set_timestamp(10_000 + 48 * 60 * 60);
    h.client.apply_fees();
    assert_eq!(h.client.fee_config().deposit_bps, 500);
    assert!(h.client.pending_fee_change().is_none());
    assert_eq!(
        h.client.try_apply_fees(),
        Err(Ok(VaultError::NoPendingFeeChange.into()))
    );
}

/// A later `set_fees` call replaces an earlier, still-pending proposal
/// outright rather than queueing both, and `cancel_fee_change` withdraws one
/// before it ever takes effect.
#[test]
fn test_fee_change_proposal_replace_and_cancel() {
    let h = default_setup();
    let recipient = Address::generate(&h.env);

    h.env.ledger().set_timestamp(0);
    h.client
        .set_fees(&100, &0, &0, &Some(recipient.clone()));
    h.client
        .set_fees(&200, &0, &0, &Some(recipient.clone()));
    assert_eq!(h.client.pending_fee_change().unwrap().deposit_bps, 200);

    h.client.cancel_fee_change();
    assert!(h.client.pending_fee_change().is_none());
    h.env.ledger().set_timestamp(48 * 60 * 60);
    assert_eq!(
        h.client.try_apply_fees(),
        Err(Ok(VaultError::NoPendingFeeChange.into()))
    );
    assert_eq!(h.client.fee_config().deposit_bps, 0, "cancelled proposal never applied");
}

// ─── 3. Amount, Balance & Allowance Validations ───────────────────────────────

#[test]
fn test_transfer_rejects_zero_or_negative_amount() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 1000);

    let muxed = MuxedAddress::from(bob);
    assert_eq!(
        h.client.try_transfer(&alice, &muxed, &0),
        Err(Ok(VaultError::InvalidAmount.into()))
    );
    assert_eq!(
        h.client.try_transfer(&alice, &muxed, &-50),
        Err(Ok(VaultError::InvalidAmount.into()))
    );
}

#[test]
fn test_approve_rejects_negative_amount() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);

    assert_eq!(
        h.client.try_approve(&alice, &bob, &-10, &100),
        Err(Ok(VaultError::InvalidAmount.into()))
    );
}

#[test]
fn test_approve_rejects_past_expiration() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);

    h.env.ledger().set_sequence_number(50);
    assert_eq!(
        h.client.try_approve(&alice, &bob, &100, &49),
        Err(Ok(VaultError::InvalidExpiration.into()))
    );

    // Revocation with 0 amount is allowed even in the past.
    assert!(h.client.try_approve(&alice, &bob, &0, &10).is_ok());
}

#[test]
fn test_transfer_rejects_insufficient_balance() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 100);

    let muxed = MuxedAddress::from(bob);
    assert_eq!(
        h.client.try_transfer(&alice, &muxed, &101),
        Err(Ok(VaultError::InsufficientBalance.into()))
    );
}

#[test]
fn test_transfer_from_rejects_insufficient_allowance() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let spender = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 1000);

    h.client.approve(&alice, &spender, &200, &1000);

    assert_eq!(
        h.client.try_transfer_from(&spender, &alice, &bob, &201),
        Err(Ok(VaultError::InsufficientAllowance.into()))
    );
}

#[test]
fn test_sep41_share_token_events_and_allowance_flow() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let spender = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 1000);

    // 1. Approve
    h.env.ledger().set_sequence_number(100);
    h.client.approve(&alice, &spender, &500, &200);
    assert_eq!(h.client.allowance(&alice, &spender), 500);

    // 2. TransferFrom
    h.client.transfer_from(&spender, &alice, &bob, &300);
    assert_eq!(h.client.balance(&alice), 700);
    assert_eq!(h.client.balance(&bob), 300);
    assert_eq!(h.client.allowance(&alice, &spender), 200);

    // Verify metadata getters
    assert_eq!(h.client.decimals(), 7);
    assert_eq!(h.client.name(), String::from_str(&h.env, "Institutional RWA Vault Share"));
    assert_eq!(h.client.symbol(), String::from_str(&h.env, "vRWA-01"));
}

// ─── 4. Lock-up Exact Boundary Tests ──────────────────────────────────────────

#[test]
fn test_lockup_exact_boundary_enforcement() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 500);

    let lock_expiry = 10_000_u64;
    h.set_locked_until(&alice, lock_expiry);

    let muxed = MuxedAddress::from(bob.clone());

    // 1 second before lock expiry: MUST be refused with SharesLocked.
    h.env.ledger().set_timestamp(lock_expiry - 1);
    assert_eq!(
        h.client.try_transfer(&alice, &muxed, &100),
        Err(Ok(VaultError::SharesLocked.into()))
    );

    // Exactly at lock expiry: MUST succeed.
    h.env.ledger().set_timestamp(lock_expiry);
    assert!(h.client.try_transfer(&alice, &muxed, &100).is_ok());
    assert_eq!(h.client.balance(&alice), 400);
    assert_eq!(h.client.balance(&bob), 100);
}

#[test]
fn test_transfer_from_refused_for_locked_owner() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let spender = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 500);

    let lock_expiry = 50_000_u64;
    h.set_locked_until(&alice, lock_expiry);

    h.client.approve(&alice, &spender, &300, &1000);

    h.env.ledger().set_timestamp(lock_expiry - 1);
    assert_eq!(
        h.client.try_transfer_from(&spender, &alice, &bob, &100),
        Err(Ok(VaultError::SharesLocked.into()))
    );

    h.env.ledger().set_timestamp(lock_expiry);
    assert!(h
        .client
        .try_transfer_from(&spender, &alice, &bob, &100)
        .is_ok());
    assert_eq!(h.client.balance(&bob), 100);
    assert_eq!(h.client.allowance(&alice, &spender), 200);
}

// ─── 5. Compliance Screening Tests ────────────────────────────────────────────

#[test]
fn test_compliance_screening_enforced() {
    let h = setup_with_compliance();
    let comp_client = ComplianceContractClient::new(&h.env, h.compliance_id.as_ref().unwrap());

    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 1000);

    let muxed_bob = MuxedAddress::from(bob.clone());

    // Neither is compliant -> fails.
    assert_eq!(
        h.client.try_transfer(&alice, &muxed_bob, &100),
        Err(Ok(VaultError::NotCompliant.into()))
    );
    assert_eq!(h.client.balance(&alice), 1000);
    assert_eq!(h.client.balance(&bob), 0);

    // Set Alice compliant (level 2) but Bob unverified -> fails.
    comp_client.set_kyc(
        &alice,
        &KycRecord {
            jurisdiction: String::from_str(&h.env, "US"),
            level: 2,
            expires_at: 0, // never expires
        },
    );
    assert_eq!(
        h.client.try_transfer(&alice, &muxed_bob, &100),
        Err(Ok(VaultError::NotCompliant.into()))
    );
    assert_eq!(h.client.balance(&alice), 1000);
    assert_eq!(h.client.balance(&bob), 0);

    // Set Bob to level 1 (below min level 2) -> fails.
    comp_client.set_kyc(
        &bob,
        &KycRecord {
            jurisdiction: String::from_str(&h.env, "US"),
            level: 1,
            expires_at: 0,
        },
    );
    assert_eq!(
        h.client.try_transfer(&alice, &muxed_bob, &100),
        Err(Ok(VaultError::NotCompliant.into()))
    );
    assert_eq!(h.client.balance(&alice), 1000);
    assert_eq!(h.client.balance(&bob), 0);

    // Set Bob to level 2 -> transfer succeeds.
    comp_client.set_kyc(
        &bob,
        &KycRecord {
            jurisdiction: String::from_str(&h.env, "US"),
            level: 2,
            expires_at: 0,
        },
    );
    assert!(h.client.try_transfer(&alice, &muxed_bob, &100).is_ok());
    assert_eq!(h.client.balance(&alice), 900);
    assert_eq!(h.client.balance(&bob), 100);

    // Revoke Alice -> transfer fails and changes no state.
    comp_client.revoke_kyc(&alice);
    assert_eq!(
        h.client.try_transfer(&alice, &muxed_bob, &100),
        Err(Ok(VaultError::NotCompliant.into()))
    );
    assert_eq!(h.client.balance(&alice), 900);
    assert_eq!(h.client.balance(&bob), 100);
}

#[test]
fn test_deposit_requires_compliance_when_configured() {
    let h = setup_with_compliance();
    let comp_client = ComplianceContractClient::new(&h.env, h.compliance_id.as_ref().unwrap());
    let alice = Address::generate(&h.env);

    assert_eq!(
        h.client.try_deposit(&alice, &100),
        Err(Ok(VaultError::NotCompliant.into()))
    );
    assert_eq!(h.client.balance(&alice), 0);
    assert_eq!(h.client.total_supply(), 0);
    assert_eq!(h.client.underlying_held(), 0);

    comp_client.set_kyc(
        &alice,
        &KycRecord {
            jurisdiction: String::from_str(&h.env, "US"),
            level: 1,
            expires_at: 0,
        },
    );
    assert_eq!(
        h.client.try_deposit(&alice, &100),
        Err(Ok(VaultError::NotCompliant.into()))
    );

    comp_client.set_kyc(
        &alice,
        &KycRecord {
            jurisdiction: String::from_str(&h.env, "US"),
            level: 2,
            expires_at: 0,
        },
    );
    assert_eq!(h.client.deposit(&alice, &100), 100);
    assert_eq!(h.client.balance(&alice), 100);
    assert_eq!(h.client.underlying_held(), 100);
}

#[test]
fn test_unscreened_when_no_compliance_configured() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.set_balance(&alice, 500);

    let muxed = MuxedAddress::from(bob.clone());
    assert!(h.client.try_transfer(&alice, &muxed, &250).is_ok());
    assert_eq!(h.client.balance(&bob), 250);
}

// ─── 6. Muxed Address & Self-Transfer Tests ───────────────────────────────────

#[test]
fn test_muxed_transfer_credits_base_account() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    let muxed = MuxedAddress::generate(&h.env);
    let bob = muxed.address();
    h.set_balance(&alice, 1000);

    h.set_balance(&alice, 1000);

    let muxed = <MuxedAddress as soroban_sdk::testutils::MuxedAddress>::generate(&h.env);
    let bob = muxed.address();
    let muxed_id = muxed.id().unwrap();

    h.client.transfer(&alice, &muxed, &300);
    let transfer_events = h.env.events().all();

    assert_eq!(h.client.balance(&alice), 700);
    assert_eq!(h.client.balance(&bob), 300);

    assert_eq!(
        transfer_events,
        std::vec![Transfer {
            from: alice,
            to: bob,
            amount: 300,
            to_muxed_id: Some(muxed_id),
        }
        .to_xdr(&h.env, &h.contract_id)],
    );
}

#[test]
fn test_self_transfer_is_noop() {
    let h = default_setup();
    let alice = Address::generate(&h.env);
    h.set_balance(&alice, 1000);

    let muxed = MuxedAddress::from(alice.clone());
    h.client.transfer(&alice, &muxed, &300);

    assert_eq!(h.client.balance(&alice), 1000);
    assert!(
        h.env.events().all().events().is_empty(),
        "self-transfer no-op published an event"
    );
}

// ─── 7. Storage TTL Policy ───────────────────────────────────────────────────

#[test]
fn test_storage_instance_ttl_bumped() {
    let h = default_setup();
    let instance_ttl = h
        .env
        .as_contract(&h.contract_id, || h.env.storage().instance().get_ttl());
    assert_eq!(instance_ttl, INSTANCE_BUMP_AMOUNT);
}

// ─── 8. Deposit, Redeem & Oracle NAV Tests (#58 & #59) ───────────────────────

#[test]
fn test_deposit_and_lockup() {
    let h = default_setup();
    let alice = Address::generate(&h.env);

    assert_eq!(h.client.balance(&alice), 0);
    assert_eq!(h.client.underlying_held(), 0);

    h.env.ledger().set_timestamp(1_000);
    let shares = h.client.deposit(&alice, &100);

    assert_eq!(shares, 200);
    assert_eq!(h.client.balance(&alice), 200);
    assert_eq!(h.client.total_supply(), 200);
    assert_eq!(h.client.underlying_held(), 100);
    assert_eq!(h.client.locked_until(&alice), 87400);

    h.env.ledger().set_timestamp(2_000);
    h.client.deposit(&alice, &50);
    assert_eq!(h.client.balance(&alice), 300);
    assert_eq!(h.client.total_supply(), 300);
    assert_eq!(h.client.underlying_held(), 150);
    assert_eq!(h.client.locked_until(&alice), 88400);
}

#[test]
fn test_deposit_validations() {
    let h = default_setup();
    let alice = Address::generate(&h.env);

    assert_eq!(
        h.client.try_deposit(&alice, &0),
        Err(Ok(VaultError::InvalidAmount.into()))
    );
    assert_eq!(
        h.client.try_deposit(&alice, &-10),
        Err(Ok(VaultError::InvalidAmount.into()))
    );

    h.client.set_paused(&true);
    assert_eq!(
        h.client.try_deposit(&alice, &100),
        Err(Ok(VaultError::ContractPaused.into()))
    );
}

#[test]
fn test_deposit_cap_enforcement() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: 100,
        lockup_secs: 0,
        name: String::from_str(&env, "Capped"),
        symbol: String::from_str(&env, "CAP"),
        compliance: None,
        min_compliance_level: 0,
    };

    let contract_id = env.register(VaultContract, (&admin, &config));
    let client = VaultContractClient::new(&env, &contract_id);
    let alice = Address::generate(&env);

    assert_eq!(client.deposit(&alice, &100), 100);
    assert_eq!(
        client.try_deposit(&alice, &1),
        Err(Ok(VaultError::ExceedsMaxSupply.into()))
    );
}

#[test]
fn test_deposit_cap_exact_boundary() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    // Cap at 500 shares, exchange_rate = 2 (underlying amount * 2 = shares)
    let config = VaultConfig {
        underlying,
        exchange_rate: 2,
        max_share_supply: 500,
        lockup_secs: 0,
        name: String::from_str(&env, "BoundaryVault"),
        symbol: String::from_str(&env, "BVLT"),
        compliance: None,
        min_compliance_level: 0,
    };

    let contract_id = env.register(VaultContract, (&admin, &config));
    let client = VaultContractClient::new(&env, &contract_id);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    // Initial deposit: 200 underlying -> 400 shares (under cap)
    assert_eq!(client.deposit(&alice, &200), 400);
    assert_eq!(client.total_supply(), 400);

    // Deposit exactly reaching cap: 50 underlying -> 100 shares -> total_supply = 500 (at cap passes)
    assert_eq!(client.deposit(&bob, &50), 100);
    assert_eq!(client.total_supply(), 500);

    // Next deposit of even 1 underlying (2 shares) or cap plus 1 fails with ExceedsMaxSupply
    assert_eq!(
        client.try_deposit(&bob, &1),
        Err(Ok(VaultError::ExceedsMaxSupply.into()))
    );
    assert_eq!(client.total_supply(), 500);
}

#[test]
fn test_redeem_and_redeemable() {
    let h = default_setup();
    let alice = Address::generate(&h.env);

    h.env.ledger().set_timestamp(1_000);
    h.client.deposit(&alice, &100);

    assert_eq!(h.client.redeemable(&alice), 0);
    assert_eq!(
        h.client.try_redeem(&alice, &100),
        Err(Ok(VaultError::SharesLocked.into()))
    );

    h.env.ledger().set_timestamp(87401);
    assert_eq!(h.client.redeemable(&alice), 200);

    assert_eq!(
        h.client.try_redeem(&alice, &15),
        Err(Ok(VaultError::NotMultipleOfExchangeRate.into()))
    );

    let units = h.client.redeem(&alice, &100);
    assert_eq!(units, 50);
    assert_eq!(h.client.balance(&alice), 100);
    assert_eq!(h.client.total_supply(), 100);
    assert_eq!(h.client.underlying_held(), 50);
    assert_eq!(h.client.redeemable(&alice), 100);

    // Verify pro-rata underlying return reconciles share supply and underlying holdings (#219)
    let remaining_units = h.client.redeem(&alice, &100);
    assert_eq!(remaining_units, 50);
    assert_eq!(h.client.balance(&alice), 0);
    assert_eq!(h.client.total_supply(), 0);
    assert_eq!(h.client.underlying_held(), 0);
    assert_eq!(h.client.redeemable(&alice), 0);
}

#[test]
fn test_set_oracles_and_nav() {
    let h = default_setup();
    let oracle1 = h.env.register(MockOracle, ());
    let oracle2 = h.env.register(MockOracle, ());

    let asset = Asset::Other(soroban_sdk::symbol_short!("USD"));

    let oracle_set = OracleSet {
        primary: OracleSource {
            oracle: oracle1.clone(),
            asset: asset.clone(),
        },
        secondary: OptionalOracleSource::Present(OracleSource {
        secondary: soroban_sdk::Vec::from_array(
            &h.env,
            [OracleSource {
                oracle: oracle2.clone(),
                asset,
            }],
        ),
        secondary: SecondaryOracle::Some(OracleSource {
            oracle: oracle2.clone(),
            asset,
        }),
        secondary: Some(oracle2.clone()),
        max_staleness_secs: 86400,
        max_divergence_bps: 500,
    };

    h.client.set_oracles(&Some(oracle_set));
    let stored = h.client.oracles().unwrap();
    assert_eq!(stored.primary.oracle, oracle1);

    let empty_nav_per_share = h.client.nav_per_share();
    assert_eq!(empty_nav_per_share.value, 0);
    assert_eq!(empty_nav_per_share.decimals, NAV_DECIMALS);

    let alice = Address::generate(&h.env);
    h.env.ledger().set_timestamp(1_000);
    h.client.deposit(&alice, &100);

    let nav = h.client.nav();
    assert_eq!(nav.value, 100);
    assert_eq!(nav.decimals, NAV_DECIMALS);

    let total_assets = h.client.total_assets();
    assert_eq!(total_assets, 100_0000000);

    let nav_per_share = h.client.nav_per_share();
    assert_eq!(nav_per_share.value, 5_000_000);
    assert_eq!(nav_per_share.decimals, NAV_DECIMALS);

    let extra_holder = Address::generate(&h.env);
    h.set_balance(&extra_holder, 200);
    assert_eq!(h.client.nav_per_share().value, 2_500_000);
}

#[test]
fn test_oracle_divergence_and_staleness() {
    let h = default_setup();
    let oracle1 = h.env.register(MockOracle, ());
    let oracle2 = h.env.register(MockOracle, ());

    h.env.as_contract(&oracle1, || {
        h.env
            .storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("PRICE"), &10_000_000_i128);
    });
    h.env.as_contract(&oracle2, || {
        h.env
            .storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("PRICE"), &12_000_000_i128);
    });

    let asset = Asset::Other(soroban_sdk::symbol_short!("USD"));
    let oracle_set = OracleSet {
        primary: OracleSource {
            oracle: oracle1.clone(),
            asset: asset.clone(),
        },
        secondary: OptionalOracleSource::Present(OracleSource {
        secondary: soroban_sdk::Vec::from_array(
            &h.env,
            [OracleSource {
                oracle: oracle2,
                asset,
            }],
        ),
        secondary: SecondaryOracle::Some(OracleSource {
            oracle: oracle2,
            asset,
        }),
        secondary: Some(oracle2),
        max_staleness_secs: 86400,
        max_divergence_bps: 100,
    };

    h.client.set_oracles(&Some(oracle_set));

    assert_eq!(
        h.client.try_nav(),
        Err(Ok(VaultError::OracleDivergence.into()))
    );

    let oracle_single = OracleSet {
        primary: OracleSource {
            oracle: oracle1.clone(),
            asset: Asset::Other(soroban_sdk::symbol_short!("USD")),
        },
        secondary: OptionalOracleSource::Absent,
        secondary: soroban_sdk::Vec::new(&h.env),
        secondary: SecondaryOracle::None,
        max_staleness_secs: 60,
        max_divergence_bps: 100,
    };
    h.client.set_oracles(&Some(oracle_single));

    h.env.as_contract(&oracle1, || {
        h.env
            .storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("TS"), &100_u64);
    });
    h.env.ledger().set_timestamp(1_000);

    assert_eq!(h.client.try_nav(), Err(Ok(VaultError::StalePrice.into())));
}
