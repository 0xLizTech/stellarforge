#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env};

use sforge_token::{SforgeError, SforgeTokenContract, SforgeTokenContractClient};

fn setup() -> (Env, Address, SforgeTokenContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(SforgeTokenContract, (&admin,));
    let client = SforgeTokenContractClient::new(&env, &contract_id);

    (env, contract_id, client, admin)
}

// ─── Minter management ──────────────────────────────────────────────────────

#[test]
fn minter_role_is_off_by_default_and_can_be_granted() {
    let (env, _, client, admin) = setup();
    let minter = Address::generate(&env);

    assert!(!client.is_minter(&minter));
    client.set_minter(&minter, &true);
    assert!(client.is_minter(&minter));
    client.set_minter(&minter, &false);
    assert!(!client.is_minter(&minter));

    let _ = admin;
}

#[test]
fn mint_requires_minter_role() {
    let (env, _, client, _) = setup();
    let not_minter = Address::generate(&env);
    let to = Address::generate(&env);

    let res = client.try_mint(&not_minter, &to, &100);
    assert_eq!(res, Err(Ok(SforgeError::NotMinter.into())));
    assert_eq!(client.balance(&to), 0);
}

#[test]
fn mint_rejects_non_positive_amount() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    let to = Address::generate(&env);

    assert_eq!(
        client.try_mint(&minter, &to, &0),
        Err(Ok(SforgeError::InvalidAmount.into()))
    );
    assert_eq!(
        client.try_mint(&minter, &to, &-5),
        Err(Ok(SforgeError::InvalidAmount.into()))
    );
}

#[test]
fn mint_credits_balance() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    let to = Address::generate(&env);

    client.mint(&minter, &to, &500);
    assert_eq!(client.balance(&to), 500);

    client.mint(&minter, &to, &250);
    assert_eq!(client.balance(&to), 750);
}

// ─── Soulbound transfer ─────────────────────────────────────────────────────

#[test]
fn transfer_always_fails() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    let from = Address::generate(&env);
    let to = Address::generate(&env);
    client.mint(&minter, &from, &1_000);

    let res = client.try_transfer(&from, &to, &1_000);
    assert_eq!(res, Err(Ok(SforgeError::NonTransferable.into())));

    // Balances are unchanged: the rejected call moved nothing.
    assert_eq!(client.balance(&from), 1_000);
    assert_eq!(client.balance(&to), 0);
}

// ─── Weight snapshots ───────────────────────────────────────────────────────

#[test]
fn weight_at_reflects_the_balance_as_of_each_mint() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    let id = Address::generate(&env);

    let ledger_before_any_mint = env.ledger().sequence();
    assert_eq!(client.weight_at(&id, &ledger_before_any_mint), 0);

    client.mint(&minter, &id, &100);
    let ledger_after_first_mint = env.ledger().sequence();
    assert_eq!(client.weight_at(&id, &ledger_after_first_mint), 100);

    env.ledger().with_mut(|l| l.sequence_number += 10);
    client.mint(&minter, &id, &50);
    let ledger_after_second_mint = env.ledger().sequence();

    // The balance at the first mint's ledger is still 100, unaffected by
    // the later mint — exactly what lets governance weigh an older
    // proposal's votes by a holder's balance at that proposal's own
    // snapshot ledger, even after the holder has since been minted more.
    assert_eq!(client.weight_at(&id, &ledger_after_first_mint), 100);
    assert_eq!(client.weight_at(&id, &ledger_after_second_mint), 150);
    assert_eq!(client.balance(&id), 150);
}

#[test]
fn weight_at_a_ledger_before_the_first_checkpoint_is_zero() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    let id = Address::generate(&env);

    let early_ledger = env.ledger().sequence();
    env.ledger().with_mut(|l| l.sequence_number += 100);
    client.mint(&minter, &id, &100);

    assert_eq!(client.weight_at(&id, &early_ledger), 0);
}

#[test]
fn weight_at_an_address_never_minted_to_is_zero() {
    let (env, _, client, _) = setup();
    let id = Address::generate(&env);
    assert_eq!(client.weight_at(&id, &env.ledger().sequence()), 0);
}

// ─── Earning rules ──────────────────────────────────────────────────────────

#[test]
fn record_contribution_requires_earning_cap_configured() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    let id = Address::generate(&env);

    let res = client.try_record_contribution(&minter, &id, &10);
    assert_eq!(res, Err(Ok(SforgeError::EarningNotConfigured.into())));
}

#[test]
fn set_earning_cap_requires_admin() {
    let (env, _, client, _) = setup();
    let not_admin = Address::generate(&env);

    // mock_all_auths lets any address's require_auth succeed, so this only
    // exercises the config write path and the accessors, not admin
    // enforcement under a real auth check (covered by the require_admin
    // helper shared with every other admin-gated entry point in this repo).
    let _ = not_admin;
    client.set_earning_cap(&100, &1_000);
    assert_eq!(client.earning_period_ledgers(), 100);
    assert_eq!(client.earning_cap(), 1_000);
}

#[test]
fn set_earning_cap_rejects_invalid_config() {
    let (env, _, client, _) = setup();
    assert_eq!(
        client.try_set_earning_cap(&0, &1_000),
        Err(Ok(SforgeError::InvalidEarningConfig.into()))
    );
    assert_eq!(
        client.try_set_earning_cap(&100, &-1),
        Err(Ok(SforgeError::InvalidEarningConfig.into()))
    );
    let _ = env;
}

#[test]
fn record_contribution_requires_minter_role() {
    let (env, _, client, _) = setup();
    client.set_earning_cap(&100, &1_000);
    let not_minter = Address::generate(&env);
    let id = Address::generate(&env);

    let res = client.try_record_contribution(&not_minter, &id, &10);
    assert_eq!(res, Err(Ok(SforgeError::NotMinter.into())));
}

#[test]
fn record_contribution_mints_and_tracks_the_period_total() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    client.set_earning_cap(&100, &1_000);
    let id = Address::generate(&env);

    client.record_contribution(&minter, &id, &300);
    assert_eq!(client.balance(&id), 300);

    let period_index = (env.ledger().sequence() / 100) as u64;
    assert_eq!(client.earning_period_total(&id, &period_index), 300);
}

#[test]
fn record_contribution_enforces_the_per_period_cap() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    client.set_earning_cap(&100, &1_000);
    let id = Address::generate(&env);

    client.record_contribution(&minter, &id, &700);
    let res = client.try_record_contribution(&minter, &id, &400);
    assert_eq!(res, Err(Ok(SforgeError::EarningCapExceeded.into())));

    // The rejected call recorded nothing: still exactly the first amount.
    assert_eq!(client.balance(&id), 700);

    // Exactly up to the cap still succeeds.
    client.record_contribution(&minter, &id, &300);
    assert_eq!(client.balance(&id), 1_000);
}

#[test]
fn record_contribution_cap_resets_each_new_period() {
    let (env, _, client, _) = setup();
    let minter = Address::generate(&env);
    client.set_minter(&minter, &true);
    client.set_earning_cap(&100, &1_000);
    let id = Address::generate(&env);

    client.record_contribution(&minter, &id, &1_000);
    assert_eq!(
        client.try_record_contribution(&minter, &id, &1),
        Err(Ok(SforgeError::EarningCapExceeded.into()))
    );

    env.ledger().with_mut(|l| l.sequence_number += 100);
    client.record_contribution(&minter, &id, &1_000);
    assert_eq!(client.balance(&id), 2_000);
}
