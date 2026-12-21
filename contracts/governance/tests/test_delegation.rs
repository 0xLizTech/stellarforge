#![cfg(test)]

//! Integration tests for `delegate`/`undelegate` against a real
//! `RwaAssetContract` weight source (issue #337).

use soroban_sdk::{testutils::Address as _, Address, Bytes, Env, Event, String};

use governance::{
    Delegated, GovernanceContract, GovernanceContractClient, GovernanceError, Undelegated,
};
use rwa_asset::{AssetMetadata, RwaAssetContract, RwaAssetContractClient};

const VOTING_PERIOD: u32 = governance::MIN_VOTING_PERIOD_LEDGERS;

struct Harness<'a> {
    env: Env,
    contract_id: Address,
    client: GovernanceContractClient<'a>,
    token: RwaAssetContractClient<'a>,
    issuer: Address,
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

    fn fund(&self, to: &Address, amount: i128) {
        self.token.mint(&self.issuer, to, &amount);
    }
}

fn metadata(env: &Env) -> AssetMetadata {
    AssetMetadata {
        name: String::from_str(env, "StellarForge Governance Token"),
        symbol: String::from_str(env, "SFORGE"),
        decimals: 7,
        asset_class: String::from_str(env, "governance"),
        legal_doc_hash: Bytes::from_array(env, &[1u8; 32]),
        max_supply: 0,
    }
}

fn setup() -> Harness<'static> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(GovernanceContract, (&admin,));
    let client = GovernanceContractClient::new(&env, &contract_id);

    let issuer = Address::generate(&env);
    let token_id = env.register(RwaAssetContract, (&admin, &metadata(&env)));
    let token = RwaAssetContractClient::new(&env, &token_id);
    token.set_issuer(&issuer, &true);

    client.set_weight_source(&Some(token_id));

    Harness {
        env,
        contract_id,
        client,
        token,
        issuer,
    }
}

#[test]
fn test_delegated_weight_counts_toward_the_delegates_vote() {
    let h = setup();
    let id = h.propose();

    let delegator = Address::generate(&h.env);
    let delegate = Address::generate(&h.env);
    h.fund(&delegator, 300);
    h.fund(&delegate, 100);

    h.client.delegate(&delegator, &delegate);
    assert_eq!(h.client.delegated_weight(&delegate), 300);

    // Delegate votes with its own balance plus what was delegated to it.
    h.client.vote(&delegate, &id, &true, &1_000);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 400);
}

#[test]
fn test_a_delegator_cannot_also_vote_directly() {
    let h = setup();
    let id = h.propose();

    let delegator = Address::generate(&h.env);
    let delegate = Address::generate(&h.env);
    h.fund(&delegator, 300);

    h.client.delegate(&delegator, &delegate);

    let res = h.client.try_vote(&delegator, &id, &true, &300);
    assert_eq!(res, Err(Ok(GovernanceError::VoterHasDelegated.into())));
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 0);
}

#[test]
fn test_undelegate_removes_exactly_what_was_added_and_restores_direct_voting() {
    let h = setup();
    let id = h.propose();

    let delegator = Address::generate(&h.env);
    let delegate = Address::generate(&h.env);
    h.fund(&delegator, 300);
    h.fund(&delegate, 100);

    h.client.delegate(&delegator, &delegate);
    h.client.undelegate(&delegator);

    assert_eq!(h.client.delegated_weight(&delegate), 0);
    assert_eq!(h.client.delegate_of(&delegator), None);

    // Delegate now votes with only its own balance.
    h.client.vote(&delegate, &id, &true, &1_000);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 100);

    // The delegator can vote directly again.
    h.client.vote(&delegator, &id, &true, &1_000);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 400);
}

#[test]
fn test_cannot_delegate_to_self() {
    let h = setup();
    let delegator = Address::generate(&h.env);

    let res = h.client.try_delegate(&delegator, &delegator);
    assert_eq!(res, Err(Ok(GovernanceError::CannotDelegateToSelf.into())));
}

#[test]
fn test_cannot_delegate_twice_without_undelegating_first() {
    let h = setup();
    let delegator = Address::generate(&h.env);
    let first_delegate = Address::generate(&h.env);
    let second_delegate = Address::generate(&h.env);

    h.client.delegate(&delegator, &first_delegate);

    let res = h.client.try_delegate(&delegator, &second_delegate);
    assert_eq!(res, Err(Ok(GovernanceError::AlreadyDelegated.into())));
}

#[test]
fn test_undelegate_with_nothing_active_is_rejected() {
    let h = setup();
    let delegator = Address::generate(&h.env);

    let res = h.client.try_undelegate(&delegator);
    assert_eq!(res, Err(Ok(GovernanceError::NoActiveDelegation.into())));
}

#[test]
fn test_delegate_counts_the_balance_held_at_delegation_time_not_later_transfers() {
    // Same point-in-time compromise `vote`'s own capping documents: a
    // delegator who transfers tokens away after delegating does not shrink
    // what they already contributed to their delegate.
    let h = setup();
    let id = h.propose();

    let delegator = Address::generate(&h.env);
    let delegate = Address::generate(&h.env);
    let third_party = Address::generate(&h.env);
    h.fund(&delegator, 300);

    h.client.delegate(&delegator, &delegate);
    h.token.transfer(&delegator, &third_party, &300);

    h.client.vote(&delegate, &id, &true, &1_000);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 300);
}

#[test]
fn test_delegate_and_undelegate_emit_events() {
    let h = setup();
    let delegator = Address::generate(&h.env);
    let delegate = Address::generate(&h.env);
    h.fund(&delegator, 300);

    h.client.delegate(&delegator, &delegate);
    assert_eq!(
        h.env.events().all(),
        std::vec![Delegated {
            delegator: delegator.clone(),
            delegate: delegate.clone(),
            weight: 300,
        }
        .to_xdr(&h.env, &h.contract_id)],
    );

    h.client.undelegate(&delegator);
    assert_eq!(
        h.env.events().all(),
        std::vec![Undelegated {
            delegator,
            delegate,
            weight: 300,
        }
        .to_xdr(&h.env, &h.contract_id)],
    );
}

#[test]
fn test_delegating_with_no_weight_source_configured_contributes_zero() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let contract_id = env.register(GovernanceContract, (&admin,));
    let client = GovernanceContractClient::new(&env, &contract_id);

    let delegator = Address::generate(&env);
    let delegate = Address::generate(&env);

    client.delegate(&delegator, &delegate);
    assert_eq!(client.delegated_weight(&delegate), 0);

    // Uncapped voting is unaffected by the (zero) delegated weight.
    let proposer = Address::generate(&env);
    let id = client.propose(
        &proposer,
        &String::from_str(&env, "Raise the protocol fee"),
        &Bytes::from_array(&env, &[7u8; 32]),
        &VOTING_PERIOD,
    );
    let res = client.try_vote(&delegator, &id, &true, &500);
    assert_eq!(res, Err(Ok(GovernanceError::VoterHasDelegated.into())));
}
