use soroban_sdk::contracterror;

/// Errors shared by adapters that execute price-sensitive swaps.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum SwapProtectionError {
    InvalidMinimumOutput = 1,
    DeadlineExpired = 2,
    SlippageExceeded = 3,
}

/// Rejects unbounded, expired, or under-delivering swaps before settlement.
pub fn validate_swap_protection(
    now: u64,
    amount_out: i128,
    min_amount_out: i128,
    deadline: u64,
) -> Result<(), SwapProtectionError> {
    if min_amount_out <= 0 {
        return Err(SwapProtectionError::InvalidMinimumOutput);
    }
    if now > deadline {
        return Err(SwapProtectionError::DeadlineExpired);
    }
    if amount_out < min_amount_out {
        return Err(SwapProtectionError::SlippageExceeded);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_output_at_the_bound_before_deadline() {
        assert_eq!(validate_swap_protection(100, 95, 95, 101), Ok(()));
    }

    #[test]
    fn rejects_late_or_under_delivering_swaps() {
        assert_eq!(
            validate_swap_protection(102, 100, 95, 101),
            Err(SwapProtectionError::DeadlineExpired)
        );
        assert_eq!(
            validate_swap_protection(100, 94, 95, 101),
            Err(SwapProtectionError::SlippageExceeded)
        );
    }
}
