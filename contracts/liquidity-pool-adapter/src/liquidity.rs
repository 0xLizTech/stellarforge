use soroban_sdk::{contractclient, Address, Env};

#[contractclient(name = "PoolClient")]
pub trait Pool {
    fn deposit(env: Env, beneficiary: Address, amount_a: i128, amount_b: i128) -> i128;
    fn withdraw(env: Env, beneficiary: Address, shares: i128) -> (i128, i128);
}

#[contractclient(name = "ComplianceClient")]
pub trait Compliance {
    fn is_allowed(env: Env, beneficiary: Address) -> bool;
}

/// Forwards a two-sided deposit only after screening the beneficiary.
pub fn deposit_through_pool(
    env: &Env,
    pool: &Address,
    compliance: &Address,
    beneficiary: &Address,
    amount_a: i128,
    amount_b: i128,
) -> Result<i128, &'static str> {
    if amount_a <= 0 || amount_b <= 0 {
        return Err("deposit amounts must be positive");
    }
    if !ComplianceClient::new(env, compliance).is_allowed(beneficiary) {
        return Err("beneficiary is not compliant");
    }
    beneficiary.require_auth();
    Ok(PoolClient::new(env, pool).deposit(beneficiary, &amount_a, &amount_b))
}

/// Forwards a liquidity withdrawal only after screening the beneficiary.
pub fn withdraw_through_pool(
    env: &Env,
    pool: &Address,
    compliance: &Address,
    beneficiary: &Address,
    shares: i128,
) -> Result<(i128, i128), &'static str> {
    if shares <= 0 {
        return Err("share amount must be positive");
    }
    if !ComplianceClient::new(env, compliance).is_allowed(beneficiary) {
        return Err("beneficiary is not compliant");
    }
    beneficiary.require_auth();
    Ok(PoolClient::new(env, pool).withdraw(beneficiary, &shares))
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::Address as _;

    #[test]
    fn invalid_amounts_are_rejected_before_external_calls() {
        let env = Env::default();
        let address = Address::generate(&env);
        assert_eq!(
            deposit_through_pool(&env, &address, &address, &address, 0, 10),
            Err("deposit amounts must be positive")
        );
        assert_eq!(
            withdraw_through_pool(&env, &address, &address, &address, 0),
            Err("share amount must be positive")
        );
    }
}
