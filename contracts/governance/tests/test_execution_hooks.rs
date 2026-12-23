#![cfg(test)]

//! Governance execution hooks: a passed proposal's configured action is
//! queued, sits behind a fixed timelock a guardian may cancel within, and
//! only then executes a cross-contract call restricted to an admin-
//! configured allowlist (#325, #326, #327, #328). Design in
//! docs/architecture/010-governance-execution-hooks.md.

use soroban_sdk::{
    testutils::{Address as _, Events, Ledger, MockAuth, MockAuthInvoke},
    Address, Bytes, Env, IntoVal, String, Symbol, Val, Vec,
};

use governance::{
    ExecutionCancelled, GovernanceContract, GovernanceContractClient, GovernanceError,
    ProposalActionSet, ProposalQueued, ProposalStatus, EXECUTION_TIMELOCK_LEDGERS,
    MIN_VOTING_PERIOD_LEDGERS,
};
use rwa_asset::{AssetMetadata, RwaAssetContract, RwaAssetContractClient};

const VOTING_PERIOD: u32 = MIN_VOTING_PERIOD_LEDGERS;

struct Harness<'a> {
    env: Env,
    admin: Address,
    contract_id: Address,
    client: GovernanceContractClient<'a>,
}

impl Harness<'_> {
    fn propose(&self) -> u64 {
        let proposer = Address::generate(&self.env);
        self.client.propose(
            &proposer,
            &String::from_str(&self.env, "Raise the protocol fee"),
            &Bytes::from_array(&self.env, &[7u8; 32]),
            &VOTING_PERIOD,
        )
    }

    fn advance_past_deadline(&self) {
        self.env
            .ledger()
            .with_mut(|li| li.sequence_number += VOTING_PERIOD + 1);
    }

    fn advance_ledgers(&self, n: u32) {
        self.env.ledger().with_mut(|li| li.sequence_number += n);
    }

    /// Creates a proposal, configures `target`/`function`/`args` as its
    /// action (set by the admin, one of the two parties `set_proposal_action`
    /// always authorizes), votes it to a `Passed` finalization, and returns
    /// its id.
    fn pass_with_action(&self, target: &Address, function: Symbol, args: Vec<Val>) -> u64 {
        let id = self.propose();
        self.client
            .set_proposal_action(&self.admin, &id, target, &function, &args);
        self.client
            .vote(&Address::generate(&self.env), &id, &true, &100);
        self.client
            .vote(&Address::generate(&self.env), &id, &false, &1);
        self.advance_past_deadline();
        self.client.finalize(&id);
        assert_eq!(
            self.client.get_proposal(&id).unwrap().status,
            ProposalStatus::Passed
        );
        id
    }
}

fn setup() -> Harness<'static> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(GovernanceContract, (&admin,));
    let client = GovernanceContractClient::new(&env, &contract_id);

    Harness {
        env,
        admin,
        contract_id,
        client,
    }
}

fn metadata(env: &Env) -> AssetMetadata {
    AssetMetadata {
        name: String::from_str(env, "A Real Estate Fund"),
        symbol: String::from_str(env, "REIT"),
        decimals: 7,
        asset_class: String::from_str(env, "real_estate"),
        legal_doc_hash: Bytes::from_array(env, &[1u8; 32]),
        max_supply: 0,
    }
}

// ─── set_proposal_action ───────────────────────────────────────────────────

#[test]
fn test_set_proposal_action_requires_proposer_or_admin() {
    let h = setup();
    let id = h.propose();
    let stranger = Address::generate(&h.env);
    let target = Address::generate(&h.env);

    let res = h.client.try_set_proposal_action(
        &stranger,
        &id,
        &target,
        &Symbol::new(&h.env, "noop"),
        &Vec::new(&h.env),
    );
    assert_eq!(
        res,
        Err(Ok(GovernanceError::NotAuthorizedToSetAction.into()))
    );
}

#[test]
fn test_set_proposal_action_requires_active_proposal() {
    let h = setup();
    let id = h.propose();
    let target = Address::generate(&h.env);

    h.client.vote(&Address::generate(&h.env), &id, &true, &100);
    h.advance_past_deadline();
    h.client.finalize(&id);

    let res = h.client.try_set_proposal_action(
        &h.admin,
        &id,
        &target,
        &Symbol::new(&h.env, "noop"),
        &Vec::new(&h.env),
    );
    assert_eq!(res, Err(Ok(GovernanceError::ProposalNotActive.into())));
}

#[test]
fn test_set_proposal_action_stores_and_emits() {
    let h = setup();
    let id = h.propose();
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "set_holder_cap");

    h.client
        .set_proposal_action(&h.admin, &id, &target, &function, &Vec::new(&h.env));

    let p = h.client.get_proposal(&id).unwrap();
    assert_eq!(p.action_target, Some(target.clone()));
    assert_eq!(p.action_function, Some(function.clone()));

    assert_eq!(
        h.env.events().all().last().unwrap(),
        &ProposalActionSet {
            proposal_id: id,
            target,
            function,
        }
        .to_xdr(&h.env, &h.contract_id),
    );
}

// ─── Allowlist (#327) ───────────────────────────────────────────────────────

#[test]
fn test_allow_target_requires_admin() {
    let h = setup();
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "noop");
    let not_admin = Address::generate(&h.env);

    // Only `not_admin`'s signature is on the transaction, never the real
    // admin's, so `require_admin`'s `require_auth()` on the stored admin
    // address has nothing to authorize it (mirrors
    // test_weight_source::test_set_weight_source_requires_admin).
    h.env.mock_auths(&[MockAuth {
        address: &not_admin,
        invoke: &MockAuthInvoke {
            contract: &h.contract_id,
            fn_name: "allow_target",
            args: (target.clone(), function.clone()).into_val(&h.env),
            sub_invokes: &[],
        },
    }]);

    assert!(h.client.try_allow_target(&target, &function).is_err());
    assert!(!h.client.is_target_allowed(&target, &function));
}

#[test]
fn test_allow_and_disallow_target() {
    let h = setup();
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "set_holder_cap");

    assert!(!h.client.is_target_allowed(&target, &function));

    h.client.allow_target(&target, &function);
    assert!(h.client.is_target_allowed(&target, &function));

    h.client.disallow_target(&target, &function);
    assert!(!h.client.is_target_allowed(&target, &function));
}

#[test]
fn test_allow_target_is_specific_to_the_function() {
    let h = setup();
    let target = Address::generate(&h.env);

    h.client
        .allow_target(&target, &Symbol::new(&h.env, "set_holder_cap"));

    assert!(h
        .client
        .is_target_allowed(&target, &Symbol::new(&h.env, "set_holder_cap")));
    assert!(!h
        .client
        .is_target_allowed(&target, &Symbol::new(&h.env, "set_paused")));
}

// ─── Queue (#325) ───────────────────────────────────────────────────────────

#[test]
fn test_queue_requires_passed_status() {
    let h = setup();
    let id = h.propose();
    let target = Address::generate(&h.env);
    h.client.set_proposal_action(
        &h.admin,
        &id,
        &target,
        &Symbol::new(&h.env, "noop"),
        &Vec::new(&h.env),
    );

    let res = h.client.try_queue_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::ProposalNotPassed.into())));
}

#[test]
fn test_queue_requires_an_action_to_be_set() {
    let h = setup();
    let id = h.propose();
    h.client.vote(&Address::generate(&h.env), &id, &true, &100);
    h.advance_past_deadline();
    h.client.finalize(&id);

    let res = h.client.try_queue_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::NoActionSet.into())));
}

#[test]
fn test_queue_records_the_ledger_and_emits() {
    let h = setup();
    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));

    h.client.queue_proposal(&id);

    let queued_at_ledger = h.env.ledger().sequence();
    assert_eq!(h.client.queued_at(&id), Some(queued_at_ledger));

    assert_eq!(
        h.env.events().all().last().unwrap(),
        &ProposalQueued {
            proposal_id: id,
            queued_at_ledger,
        }
        .to_xdr(&h.env, &h.contract_id),
    );
}

#[test]
fn test_queue_twice_is_rejected() {
    let h = setup();
    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));
    h.client.queue_proposal(&id);

    let res = h.client.try_queue_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::AlreadyQueued.into())));
}

// ─── Execute (#325, #327) ───────────────────────────────────────────────────

#[test]
fn test_execute_before_timelock_elapses_is_rejected() {
    let h = setup();
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "noop");
    let id = h.pass_with_action(&target, function.clone(), Vec::new(&h.env));
    h.client.queue_proposal(&id);
    h.client.allow_target(&target, &function);

    let res = h.client.try_execute_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::TimelockNotElapsed.into())));
}

#[test]
fn test_execute_requires_queued() {
    let h = setup();
    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));
    // Never queued.
    let res = h.client.try_execute_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::NotQueued.into())));
}

#[test]
fn test_execute_rejects_a_target_not_on_the_allowlist() {
    let h = setup();
    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));
    h.client.queue_proposal(&id);
    h.advance_ledgers(EXECUTION_TIMELOCK_LEDGERS + 1);

    // Never allowlisted.
    let res = h.client.try_execute_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::TargetNotAllowed.into())));
}

// ─── End-to-end: governance becomes an asset's admin and changes a
// parameter on it (#328) ────────────────────────────────────────────────────

#[test]
fn test_governance_takes_over_rwa_asset_admin_and_sets_a_parameter() {
    let h = setup();
    let asset_admin = Address::generate(&h.env);
    let asset_id = h
        .env
        .register(RwaAssetContract, (&asset_admin, metadata(&h.env)));
    let asset = RwaAssetContractClient::new(&h.env, &asset_id);

    assert_eq!(asset.admin(), asset_admin);

    // Step 1: the human admin starts the standard two-step handover,
    // proposing the governance contract itself as the next admin. This is
    // the asset admin's own authority — governance plays no part in it.
    asset.propose_admin(&h.contract_id);

    // Step 2: a governance proposal whose action is `accept_admin` on the
    // asset. Passing, queuing and executing it is what actually completes
    // the handover — the dual-auth rotation's second signature is
    // satisfied by `execute_proposal` calling `accept_admin` as governance
    // acting on its own authority (ADR-010), not by a human key.
    h.client
        .allow_target(&asset_id, &Symbol::new(&h.env, "accept_admin"));
    let accept_id = h.pass_with_action(
        &asset_id,
        Symbol::new(&h.env, "accept_admin"),
        Vec::new(&h.env),
    );
    h.client.queue_proposal(&accept_id);
    h.advance_ledgers(EXECUTION_TIMELOCK_LEDGERS + 1);
    h.client.execute_proposal(&accept_id);

    assert_eq!(asset.admin(), h.contract_id);
    assert_eq!(
        h.client.get_proposal(&accept_id).unwrap().status,
        ProposalStatus::Executed
    );

    // Step 3: now that governance is the admin, a second proposal changes a
    // genuine asset parameter (the holder cap) through the same mechanism —
    // the literal acceptance criterion this issue batch asks for.
    h.client
        .allow_target(&asset_id, &Symbol::new(&h.env, "set_holder_cap"));
    let cap_args: Vec<Val> = {
        let mut v = Vec::new(&h.env);
        v.push_back(Some(42u32).into_val(&h.env));
        v
    };
    assert_eq!(asset.holder_count_cap(), None);
    let cap_id = h.pass_with_action(&asset_id, Symbol::new(&h.env, "set_holder_cap"), cap_args);
    h.client.queue_proposal(&cap_id);
    h.advance_ledgers(EXECUTION_TIMELOCK_LEDGERS + 1);
    h.client.execute_proposal(&cap_id);

    assert_eq!(asset.holder_count_cap(), Some(42));
}

// ─── Guardian (#326) ────────────────────────────────────────────────────────

#[test]
fn test_set_guardian_is_configurable_and_readable() {
    let h = setup();
    assert_eq!(h.client.guardian(), None);
    let guardian = Address::generate(&h.env);
    h.client.set_guardian(&Some(guardian.clone()));
    assert_eq!(h.client.guardian(), Some(guardian));
    h.client.set_guardian(&None);
    assert_eq!(h.client.guardian(), None);
}

#[test]
fn test_set_guardian_requires_admin() {
    let h = setup();
    let not_admin = Address::generate(&h.env);
    let would_be_guardian = Address::generate(&h.env);

    h.env.mock_auths(&[MockAuth {
        address: &not_admin,
        invoke: &MockAuthInvoke {
            contract: &h.contract_id,
            fn_name: "set_guardian",
            args: (Some(would_be_guardian.clone()),).into_val(&h.env),
            sub_invokes: &[],
        },
    }]);

    assert!(h.client.try_set_guardian(&Some(would_be_guardian)).is_err());
    assert_eq!(h.client.guardian(), None);
}

#[test]
fn test_cancel_queued_requires_a_configured_guardian() {
    let h = setup();
    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));
    h.client.queue_proposal(&id);

    let someone = Address::generate(&h.env);
    let res = h.client.try_cancel_queued(&someone, &id);
    assert_eq!(res, Err(Ok(GovernanceError::NoGuardianConfigured.into())));
}

#[test]
fn test_cancel_queued_rejects_a_non_guardian() {
    let h = setup();
    let guardian = Address::generate(&h.env);
    h.client.set_guardian(&Some(guardian));

    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));
    h.client.queue_proposal(&id);

    let impostor = Address::generate(&h.env);
    let res = h.client.try_cancel_queued(&impostor, &id);
    assert_eq!(res, Err(Ok(GovernanceError::NotGuardian.into())));
}

#[test]
fn test_guardian_can_cancel_inside_the_window() {
    let h = setup();
    let guardian = Address::generate(&h.env);
    h.client.set_guardian(&Some(guardian.clone()));

    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "noop");
    let id = h.pass_with_action(&target, function.clone(), Vec::new(&h.env));
    h.client.allow_target(&target, &function);
    h.client.queue_proposal(&id);

    h.client.cancel_queued(&guardian, &id);

    assert_eq!(
        h.client.get_proposal(&id).unwrap().status,
        ProposalStatus::Cancelled
    );
    assert_eq!(h.client.queued_at(&id), None);

    assert_eq!(
        h.env.events().all().last().unwrap(),
        &ExecutionCancelled {
            proposal_id: id,
            guardian: guardian.clone(),
        }
        .to_xdr(&h.env, &h.contract_id),
    );

    // The cancellation is decisive: execution can never resume on this
    // proposal, even once the original timelock window would have elapsed.
    h.advance_ledgers(EXECUTION_TIMELOCK_LEDGERS + 1);
    let res = h.client.try_execute_proposal(&id);
    assert_eq!(res, Err(Ok(GovernanceError::NotQueued.into())));
}

#[test]
fn test_guardian_cannot_cancel_after_the_window_closes() {
    let h = setup();
    let guardian = Address::generate(&h.env);
    h.client.set_guardian(&Some(guardian.clone()));

    let target = Address::generate(&h.env);
    let id = h.pass_with_action(&target, Symbol::new(&h.env, "noop"), Vec::new(&h.env));
    h.client.queue_proposal(&id);
    h.advance_ledgers(EXECUTION_TIMELOCK_LEDGERS + 1);

    let res = h.client.try_cancel_queued(&guardian, &id);
    assert_eq!(res, Err(Ok(GovernanceError::TimelockWindowClosed.into())));
}
