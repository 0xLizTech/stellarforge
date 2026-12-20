#![cfg(test)]

//! Tests for `set_proposal_action` (#324): a proposal can carry an
//! executable action (target contract, function, XDR-encoded args) without
//! this contract executing it. See ADR-010 for the execution hook itself.

use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    Address, Bytes, Env, Event, String, Symbol,
};

use governance::{
    GovernanceContract, GovernanceContractClient, GovernanceError, ProposalActionSet,
    ProposalStatus, MAX_ACTION_ARGS_BYTES, MIN_VOTING_PERIOD_LEDGERS,
};

const VOTING_PERIOD: u32 = MIN_VOTING_PERIOD_LEDGERS;

struct Harness<'a> {
    env: Env,
    admin: Address,
    contract_id: Address,
    client: GovernanceContractClient<'a>,
}

impl Harness<'_> {
    fn propose_by(&self, proposer: &Address) -> u64 {
        self.client.propose(
            proposer,
            &String::from_str(&self.env, "Raise the protocol fee"),
            &Bytes::from_array(&self.env, &[7u8; 32]),
            &VOTING_PERIOD,
        )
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

#[test]
fn test_new_proposal_has_no_action_by_default() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);

    let proposal = h.client.get_proposal(&id).unwrap();
    assert_eq!(proposal.action_target, None);
    assert_eq!(proposal.action_function, None);
    assert_eq!(proposal.action_args, None);
}

#[test]
fn test_proposer_can_set_an_action() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "set_quorum");
    let args = Bytes::from_array(&h.env, &[1, 2, 3]);

    h.client
        .set_proposal_action(&proposer, &id, &target, &function, &args);

    let proposal = h.client.get_proposal(&id).unwrap();
    assert_eq!(proposal.action_target, Some(target));
    assert_eq!(proposal.action_function, Some(function));
    assert_eq!(proposal.action_args, Some(args));
}

#[test]
fn test_admin_can_set_an_action_on_someone_elses_proposal() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "mint");
    let args = Bytes::new(&h.env);

    h.client
        .set_proposal_action(&h.admin, &id, &target, &function, &args);

    assert_eq!(
        h.client.get_proposal(&id).unwrap().action_target,
        Some(target)
    );
}

#[test]
fn test_an_action_with_zero_arguments_is_distinguishable_from_no_action() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "mint");

    h.client
        .set_proposal_action(&proposer, &id, &target, &function, &Bytes::new(&h.env));

    let proposal = h.client.get_proposal(&id).unwrap();
    assert_eq!(proposal.action_args, Some(Bytes::new(&h.env)));
    assert_ne!(proposal.action_args, None);
}

#[test]
fn test_setting_an_action_again_replaces_the_previous_one() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let first_target = Address::generate(&h.env);
    let second_target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "mint");

    h.client.set_proposal_action(
        &proposer,
        &id,
        &first_target,
        &function,
        &Bytes::new(&h.env),
    );
    h.client.set_proposal_action(
        &proposer,
        &id,
        &second_target,
        &function,
        &Bytes::new(&h.env),
    );

    assert_eq!(
        h.client.get_proposal(&id).unwrap().action_target,
        Some(second_target)
    );
}

#[test]
fn test_setting_an_action_emits_an_event() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let target = Address::generate(&h.env);
    let function = Symbol::new(&h.env, "mint");

    h.client
        .set_proposal_action(&proposer, &id, &target, &function, &Bytes::new(&h.env));

    assert_eq!(
        h.env.events().all(),
        std::vec![ProposalActionSet {
            proposal_id: id,
            target,
            function,
        }
        .to_xdr(&h.env, &h.contract_id)],
    );
}

#[test]
fn test_setting_an_action_by_neither_proposer_nor_admin_is_rejected() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let stranger = Address::generate(&h.env);

    let res = h.client.try_set_proposal_action(
        &stranger,
        &id,
        &Address::generate(&h.env),
        &Symbol::new(&h.env, "mint"),
        &Bytes::new(&h.env),
    );
    assert_eq!(
        res,
        Err(Ok(GovernanceError::NotAuthorizedToSetAction.into()))
    );
    assert_eq!(h.client.get_proposal(&id).unwrap().action_target, None);
}

#[test]
fn test_setting_an_action_on_an_oversized_payload_is_rejected() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let oversized = Bytes::from_array(&h.env, &[0u8; (MAX_ACTION_ARGS_BYTES + 1) as usize]);

    let res = h.client.try_set_proposal_action(
        &proposer,
        &id,
        &Address::generate(&h.env),
        &Symbol::new(&h.env, "mint"),
        &oversized,
    );
    assert_eq!(res, Err(Ok(GovernanceError::ActionArgsTooLarge.into())));
}

#[test]
fn test_setting_an_action_at_exactly_the_size_cap_succeeds() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    let at_cap = Bytes::from_array(&h.env, &[0u8; MAX_ACTION_ARGS_BYTES as usize]);

    h.client.set_proposal_action(
        &proposer,
        &id,
        &Address::generate(&h.env),
        &Symbol::new(&h.env, "mint"),
        &at_cap,
    );

    assert_eq!(
        h.client.get_proposal(&id).unwrap().action_args,
        Some(at_cap)
    );
}

#[test]
fn test_setting_an_action_on_a_cancelled_proposal_is_rejected() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    h.client.cancel_proposal(&proposer, &id);

    let res = h.client.try_set_proposal_action(
        &proposer,
        &id,
        &Address::generate(&h.env),
        &Symbol::new(&h.env, "mint"),
        &Bytes::new(&h.env),
    );
    assert_eq!(res, Err(Ok(GovernanceError::ProposalNotActive.into())));
}

#[test]
fn test_setting_an_action_on_a_finalized_proposal_is_rejected() {
    let h = setup();
    let proposer = Address::generate(&h.env);
    let id = h.propose_by(&proposer);
    h.env
        .ledger()
        .with_mut(|li| li.sequence_number += VOTING_PERIOD + 1);
    h.client.finalize(&id);
    assert_eq!(
        h.client.get_proposal(&id).unwrap().status,
        ProposalStatus::Rejected
    );

    let res = h.client.try_set_proposal_action(
        &proposer,
        &id,
        &Address::generate(&h.env),
        &Symbol::new(&h.env, "mint"),
        &Bytes::new(&h.env),
    );
    assert_eq!(res, Err(Ok(GovernanceError::ProposalNotActive.into())));
}

#[test]
fn test_setting_an_action_on_an_unknown_proposal_is_rejected() {
    let h = setup();

    let res = h.client.try_set_proposal_action(
        &h.admin,
        &999,
        &Address::generate(&h.env),
        &Symbol::new(&h.env, "mint"),
        &Bytes::new(&h.env),
    );
    assert_eq!(res, Err(Ok(GovernanceError::ProposalNotFound.into())));
}
