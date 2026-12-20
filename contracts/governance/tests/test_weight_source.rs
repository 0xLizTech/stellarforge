#![cfg(test)]

//! Integration tests exercising `vote`'s snapshot weight check against a
//! real `SforgeTokenContract` rather than a stub, so the cross-contract
//! `weight_at` read is covered end to end (#336).

use soroban_sdk::{
    testutils::{Address as _, Events, MockAuth, MockAuthInvoke},
    Address, Bytes, Env, Event, IntoVal, String,
};

use governance::{
    GovernanceContract, GovernanceContractClient, GovernanceError, VoteCast, WeightSourceSet,
};
use sforge_token::{SforgeTokenContract, SforgeTokenContractClient};

const VOTING_PERIOD: u32 = governance::MIN_VOTING_PERIOD_LEDGERS;

struct Harness<'a> {
    env: Env,
    contract_id: Address,
    client: GovernanceContractClient<'a>,
    token_id: Address,
    token: SforgeTokenContractClient<'a>,
    minter: Address,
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

    /// Mints `amount` of SFORGE to `to`, so it has weight at the current
    /// ledger onward.
    fn fund(&self, to: &Address, amount: i128) {
        self.token.mint(&self.minter, to, &amount);
    }

    fn created_at_ledger(&self, proposal_id: u64) -> u32 {
        self.client
            .get_proposal(&proposal_id)
            .unwrap()
            .created_at_ledger
    }

    fn advance_ledger(&self, by: u32) {
        self.env.ledger().with_mut(|li| li.sequence_number += by);
    }
}

fn setup() -> Harness<'static> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(GovernanceContract, (&admin,));
    let client = GovernanceContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env.register(SforgeTokenContract, (&token_admin,));
    let token = SforgeTokenContractClient::new(&env, &token_id);
    let minter = Address::generate(&env);
    token.set_minter(&minter, &true);

    Harness {
        env,
        contract_id,
        client,
        token_id,
        token,
        minter,
    }
}

// ─── Configuration ──────────────────────────────────────────────────────────

#[test]
fn test_weight_source_is_configurable_and_readable() {
    let h = setup();
    assert_eq!(h.client.weight_source(), None);

    h.client.set_weight_source(&Some(h.token_id.clone()));
    assert_eq!(h.client.weight_source(), Some(h.token_id));

    h.client.set_weight_source(&None);
    assert_eq!(h.client.weight_source(), None);
}

#[test]
fn test_set_weight_source_requires_admin() {
    let h = setup();
    let not_admin = Address::generate(&h.env);

    // Only `not_admin`'s signature is on the transaction, never the real
    // admin's, so `require_admin`'s `require_auth()` on the stored admin
    // address has nothing to authorize it.
    h.env.mock_auths(&[MockAuth {
        address: &not_admin,
        invoke: &MockAuthInvoke {
            contract: &h.contract_id,
            fn_name: "set_weight_source",
            args: (Some(h.token_id.clone()),).into_val(&h.env),
            sub_invokes: &[],
        },
    }]);

    assert!(h
        .client
        .try_set_weight_source(&Some(h.token_id.clone()))
        .is_err());
    assert_eq!(h.client.weight_source(), None);
}

#[test]
fn test_set_weight_source_emits_event() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));

    assert_eq!(
        h.env.events().all(),
        std::vec![WeightSourceSet {
            weight_source: Some(h.token_id.clone()),
        }
        .to_xdr(&h.env, &h.contract_id)],
    );
}

// ─── Snapshot verification ─────────────────────────────────────────────────

#[test]
fn test_vote_is_unverified_when_no_weight_source_is_configured() {
    let h = setup();
    let id = h.propose();
    let voter = Address::generate(&h.env);

    // The voter holds no tokens at all, and the vote still carries its full
    // declared weight, matching this contract's behaviour before a weight
    // source is ever configured.
    h.client.vote(&voter, &id, &true, &1_000);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 1_000);
}

#[test]
fn test_vote_succeeds_when_declared_weight_matches_the_snapshot() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));
    let id = h.propose();

    let voter = Address::generate(&h.env);
    h.fund(&voter, 300);

    h.client.vote(&voter, &id, &true, &300);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 300);
}

#[test]
fn test_vote_rejects_a_declared_weight_above_the_snapshot() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));
    let id = h.propose();

    let voter = Address::generate(&h.env);
    h.fund(&voter, 300);

    // Declares 1,000 but holds only 300 at the snapshot ledger: rejected
    // outright rather than silently capped.
    let res = h.client.try_vote(&voter, &id, &true, &1_000);
    assert_eq!(res, Err(Ok(GovernanceError::WeightMismatch.into())));
    assert!(!h.client.has_voted(&id, &voter));
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 0);
}

#[test]
fn test_vote_rejects_a_declared_weight_below_the_snapshot() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));
    let id = h.propose();

    let voter = Address::generate(&h.env);
    h.fund(&voter, 300);

    // Under-declaring is a mismatch too, not a conservative-but-valid vote:
    // the declared weight must equal the real snapshot weight exactly.
    let res = h.client.try_vote(&voter, &id, &true, &299);
    assert_eq!(res, Err(Ok(GovernanceError::WeightMismatch.into())));
}

#[test]
fn test_vote_cast_event_reports_the_matched_weight() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));
    let id = h.propose();

    let voter = Address::generate(&h.env);
    h.fund(&voter, 50);
    h.client.vote(&voter, &id, &true, &50);

    assert_eq!(
        h.env.events().all(),
        std::vec![VoteCast {
            proposal_id: id,
            voter,
            support: true,
            weight: 50,
        }
        .to_xdr(&h.env, &h.contract_id)],
    );
}

#[test]
fn test_a_voter_with_zero_weight_is_rejected_once_verification_is_configured() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));
    let id = h.propose();

    // Never funded, so weight_at is 0 at every ledger.
    let voter = Address::generate(&h.env);
    let res = h.client.try_vote(&voter, &id, &true, &1_000);
    assert_eq!(res, Err(Ok(GovernanceError::WeightMismatch.into())));

    // A rejected vote must not have consumed the voter's one shot at this
    // proposal, since nothing was tallied.
    assert!(!h.client.has_voted(&id, &voter));
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 0);
}

#[test]
fn test_snapshot_at_proposal_creation_closes_the_transfer_and_vote_again_path() {
    // SFORGE is soulbound (no `transfer`), and weight is read as of the
    // proposal's own creation ledger rather than live, so the hazard the
    // old balance-capping design could not close — vote, move the same
    // tokens, vote again from the recipient — no longer has a contract to
    // execute the "move" leg through, and a late mint after the snapshot
    // ledger is invisible to it regardless.
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));

    let first_voter = Address::generate(&h.env);
    h.fund(&first_voter, 500);

    let id = h.propose();
    let created_at = h.created_at_ledger(id);
    assert_eq!(h.token.weight_at(&first_voter, &created_at), 500);

    h.client.vote(&first_voter, &id, &true, &500);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 500);

    // Minted only after the proposal's snapshot ledger: this voter's weight
    // as of `created_at` is still 0, so any positive declared weight is a
    // mismatch.
    h.advance_ledger(1);
    let second_voter = Address::generate(&h.env);
    h.fund(&second_voter, 500);
    assert_eq!(h.token.weight_at(&second_voter, &created_at), 0);

    let res = h.client.try_vote(&second_voter, &id, &true, &500);
    assert_eq!(res, Err(Ok(GovernanceError::WeightMismatch.into())));
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 500);
}

#[test]
fn test_verification_survives_voting_after_the_source_is_later_removed() {
    let h = setup();
    h.client.set_weight_source(&Some(h.token_id.clone()));
    let id = h.propose();

    let verified_voter = Address::generate(&h.env);
    h.fund(&verified_voter, 10);
    h.client.vote(&verified_voter, &id, &true, &10);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 10);

    h.client.set_weight_source(&None);

    let unverified_voter = Address::generate(&h.env);
    h.client.vote(&unverified_voter, &id, &true, &1_000);
    assert_eq!(h.client.get_proposal(&id).unwrap().votes_for, 1_010);
}
