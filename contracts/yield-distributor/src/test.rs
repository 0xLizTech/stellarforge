#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events},
    Address, Env,
};

#[test]
fn test_yield_distributor_scaffold_lifecycle() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    assert_eq!(client.admin(), admin);
    assert!(!client.paused());
    assert_eq!(client.distribution_count(), 0);
    assert_eq!(client.compliance(), None);

    client.set_paused(&true);
    assert!(client.paused());
}

/// #269: Constructor must require admin authorization.
#[test]
fn test_constructor_requires_admin_auth() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let _contract_id = env.register(YieldDistributorContract, (&admin,));

    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, admin);
}

/// #269: `transfer_admin` rotates admin, emits `AdminTransferred`, and transfers authority.
#[test]
fn test_transfer_admin_rotates_authority_and_emits_event() {
    let env = Env::default();
    env.mock_all_auths();

    let admin1 = Address::generate(&env);
    let admin2 = Address::generate(&env);
    let contract_id = env.register(YieldDistributorContract, (&admin1,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    assert_eq!(client.admin(), admin1);

    client.transfer_admin(&admin2);
    assert_eq!(env.events().all().events().len(), 1);
    assert_eq!(client.admin(), admin2);

    // Subsequent admin action requires admin2 auth.
    client.set_paused(&true);
    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, admin2);
    assert!(client.paused());
}

/// #270: Property/fuzz test of distribution math across 100,000 cases.
/// Verifies payouts never exceed announced funds, including zero balances and huge supplies.
#[test]
fn test_fuzz_distribution_math_100_000_cases() {
    // Deterministic xorshift64* PRNG for reproducible 100,000-case property verification.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u64 = || -> u64 {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    };

    // Edge cases: zero balance, 100% holder, huge supply (10^18).
    assert_eq!(compute_pro_rata_payout(0, 1_000_000, 1_000_000), Ok(0));
    assert_eq!(
        compute_pro_rata_payout(
            1_000_000_000_000_000_000,
            500_000_000,
            1_000_000_000_000_000_000
        ),
        Ok(500_000_000)
    );
    assert_eq!(
        compute_pro_rata_payout(1, 100, 0),
        Err(YieldError::ZeroSharesAtSnapshot)
    );
    assert_eq!(
        compute_pro_rata_payout(1, -1, 100),
        Err(YieldError::InvalidAmount)
    );

    for case in 0..100_000u32 {
        let total_amount = (next_u64() % 1_000_000_000_000_000) as i128; // up to 10^15
        let holder_count = ((next_u64() % 7) + 1) as usize; // 1..=7 holders per case

        let mut shares = [0i128; 7];
        let mut total_shares: i128 = 0;

        for (idx, slot) in shares.iter_mut().take(holder_count).enumerate() {
            // Mix in zero-balance holders and huge-supply holders.
            let s = if case % 13 == 0 && idx == 0 {
                0
            } else if case % 17 == 0 {
                ((next_u64() % 1_000_000_000_000_000) + 1) as i128
            } else {
                ((next_u64() % 1_000_000) + 1) as i128
            };
            *slot = s;
            total_shares += s;
        }

        if total_shares == 0 {
            shares[0] = 1;
            total_shares = 1;
        }

        let mut sum_paid: i128 = 0;
        for &s in shares.iter().take(holder_count) {
            let payout = compute_pro_rata_payout(s, total_amount, total_shares)
                .expect("valid pro-rata payout");
            assert!(payout >= 0);
            if s == 0 {
                assert_eq!(payout, 0);
            }
            sum_paid += payout;
        }

        // Core invariant: total paid NEVER exceeds announced funds.
        assert!(
            sum_paid <= total_amount,
            "case {case}: sum_paid ({sum_paid}) > total_amount ({total_amount})"
        );
        // Dust is strictly bounded by holder_count - 1.
        assert!(
            total_amount - sum_paid < holder_count as i128 || total_amount == 0,
            "case {case}: excessive dust {}",
            total_amount - sum_paid
        );
    }
}
