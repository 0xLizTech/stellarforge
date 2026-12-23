#![no_std]
//! Tranche contract for StellarForge Phase 3 (ADR-008, PRD 5.6).
//!
//! This crate defines the [`PoolConfig`] and [`TrancheClass`] structs that
//! parameterise a risk-stratified liquidity pool, together with the validation
//! logic that rejects invalid configurations on-chain.
//!
//! # Architecture overview
//!
//! A single deployment of this contract wraps one underlying yield-bearing
//! asset and splits depositors into ordered risk classes (Senior → Mezzanine →
//! Junior). Each class is described by a [`TrancheClass`]:
//!
//! - `name` / `symbol` — human-readable identity of the class token.
//! - `target_yield_bps` — the annualised yield target expressed in basis
//!   points (1 bps = 0.01 %). Must not exceed [`MAX_YIELD_BPS`].
//! - `size_cap_bps` — the fraction of the total pool this class may occupy,
//!   also in basis points. The sum across all classes must equal exactly
//!   10 000 bps (100 %).
//!
//! [`PoolConfig`] bundles the per-class parameters with pool-level settings
//! (underlying token, payment-waterfall order). The constructor calls
//! [`PoolConfig::validate`] and panics with a typed [`TrancheError`] on any
//! violation so that invalid pools cannot be deployed.

mod error;
mod events;

pub use error::TrancheError;
pub use events::{Paused, PoolConfigured};

use stellarforge_common::extend_instance;

use soroban_sdk::{
    contract, contractimpl, contracttype, panic_with_error, symbol_short, Address, Env, String,
    Symbol, Vec,
};

// ─── Constants ────────────────────────────────────────────────────────────────

/// Maximum number of tranche classes a single pool may define.
///
/// Three classes (Senior / Mezzanine / Junior) cover the standard product.
/// An upper bound prevents unbounded storage writes in the constructor.
pub const MAX_CLASS_COUNT: u32 = 8;

/// Maximum annualised target yield any single class may declare (50 %).
///
/// Yields above this are almost certainly a configuration mistake rather than
/// a legitimate risk premium.
pub const MAX_YIELD_BPS: u32 = 5_000;

/// The required sum of all `size_cap_bps` values: 10 000 bps = 100 %.
pub const TOTAL_BPS: u32 = 10_000;

// ─── Storage Keys ─────────────────────────────────────────────────────────────

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const CONFIG_KEY: Symbol = symbol_short!("CONFIG");
const PAUSED_KEY: Symbol = symbol_short!("PAUSED");

// ─── Data Types ───────────────────────────────────────────────────────────────

/// Parameters for a single tranche risk class.
///
/// Classes are ordered senior-first in [`PoolConfig::classes`]: index 0 is
/// paid first during waterfall distribution and absorbs losses last.
///
/// # Validation rules (enforced by [`PoolConfig::validate`])
///
/// - `name` and `symbol` must be non-empty.
/// - `target_yield_bps` must be ≤ [`MAX_YIELD_BPS`] (5 000 bps = 50 %).
/// - `size_cap_bps` must be > 0.
/// - The sum of `size_cap_bps` across all classes must equal [`TOTAL_BPS`]
///   (10 000 bps = 100 %).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct TrancheClass {
    /// Human-readable name of the class token (e.g. `"Senior"`, `"Junior"`).
    pub name: String,
    /// Short symbol for the class token (e.g. `"sTRN"`, `"jTRN"`).
    pub symbol: String,
    /// Annualised yield target in basis points (0 = unspecified; max 5 000).
    pub target_yield_bps: u32,
    /// Fraction of the total pool reserved for this class, in basis points.
    /// All `size_cap_bps` values must sum to exactly 10 000.
    pub size_cap_bps: u32,
}

/// Pool-level configuration for a tranche contract deployment.
///
/// Pass this to [`TrancheContract::initialize`] as the `config` argument.
/// The constructor validates every field via [`PoolConfig::validate`] and
/// panics with a typed [`TrancheError`] on the first violation found.
///
/// # Example (3-class pool)
///
/// ```text
/// PoolConfig {
///     underlying: <token_address>,
///     class_count: 3,
///     classes: [
///         TrancheClass { name: "Senior",     symbol: "sTRN", target_yield_bps: 400,  size_cap_bps: 5_000 },
///         TrancheClass { name: "Mezzanine",  symbol: "mTRN", target_yield_bps: 700,  size_cap_bps: 3_000 },
///         TrancheClass { name: "Junior",     symbol: "jTRN", target_yield_bps: 1_200, size_cap_bps: 2_000 },
///     ],
/// }
/// ```
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PoolConfig {
    /// The yield-bearing underlying token this pool wraps.
    pub underlying: Address,
    /// Number of risk classes (must equal `classes.len()`; 1 ≤ n ≤ [`MAX_CLASS_COUNT`]).
    pub class_count: u32,
    /// Per-class parameters, ordered senior-first (index 0 = highest priority).
    pub classes: Vec<TrancheClass>,
}

impl PoolConfig {
    /// Validates the pool configuration and panics with a typed [`TrancheError`]
    /// on the first violation.
    ///
    /// Rules checked:
    ///
    /// 1. `class_count` ∈ \[1, [`MAX_CLASS_COUNT`]\].
    /// 2. `classes.len() == class_count`.
    /// 3. For every class:
    ///    - `name` and `symbol` are non-empty.
    ///    - `target_yield_bps` ≤ [`MAX_YIELD_BPS`].
    ///    - `size_cap_bps` > 0.
    /// 4. Sum of all `size_cap_bps` == [`TOTAL_BPS`] (10 000).
    pub fn validate(&self, env: &Env) {
        // Rule 1: class_count in range.
        if self.class_count == 0 || self.class_count > MAX_CLASS_COUNT {
            panic_with_error!(env, TrancheError::InvalidClassCount);
        }

        // Rule 2: vec length matches declared count.
        if self.classes.len() != self.class_count {
            panic_with_error!(env, TrancheError::ClassCountMismatch);
        }

        let mut size_cap_sum: u32 = 0;

        for i in 0..self.classes.len() {
            let class = self.classes.get(i).unwrap();

            // Rule 3a: non-empty metadata.
            if class.name.len() == 0 || class.symbol.len() == 0 {
                panic_with_error!(env, TrancheError::InvalidMetadata);
            }

            // Rule 3b: yield cap.
            if class.target_yield_bps > MAX_YIELD_BPS {
                panic_with_error!(env, TrancheError::InvalidTargetYield);
            }

            // Rule 3c: size cap > 0.
            if class.size_cap_bps == 0 {
                panic_with_error!(env, TrancheError::InvalidSizeCap);
            }

            // Accumulate for rule 4; use saturating_add to avoid Rust panics
            // before we can emit the proper contract error.
            size_cap_sum = size_cap_sum.saturating_add(class.size_cap_bps);
        }

        // Rule 4: size caps must sum to exactly 100 %.
        if size_cap_sum != TOTAL_BPS {
            panic_with_error!(env, TrancheError::SizeCapSumMismatch);
        }
    }
}

// ─── Contract ─────────────────────────────────────────────────────────────────

#[contract]
pub struct TrancheContract;

#[contractimpl]
impl TrancheContract {
    // ── Initialisation ────────────────────────────────────────────────────────

    /// Configures the pool as part of the deploy transaction (constructor).
    ///
    /// Requires `admin.require_auth()` (IR-17, ADR-002). Rejects any
    /// [`PoolConfig`] that fails [`PoolConfig::validate`].
    ///
    /// Emits [`PoolConfigured`].
    pub fn __constructor(env: Env, admin: Address, config: PoolConfig) {
        admin.require_auth();

        config.validate(&env);

        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&PAUSED_KEY, &false);
        env.storage().instance().set(&CONFIG_KEY, &config);

        extend_instance(&env);

        events::PoolConfigured {
            admin,
            class_count: config.class_count,
            underlying: config.underlying,
        }
        .publish(&env);
    }

    // ── State Reads ───────────────────────────────────────────────────────────

    /// Returns the stored [`PoolConfig`], panicking if not yet initialised.
    pub fn config(env: Env) -> PoolConfig {
        match env.storage().instance().get(&CONFIG_KEY) {
            Some(c) => c,
            None => panic_with_error!(&env, TrancheError::NotInitialized),
        }
    }

    /// Returns the admin address, panicking if not yet initialised.
    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, TrancheError::NotInitialized),
        }
    }

    /// Returns `true` if the contract is currently paused.
    pub fn paused(env: Env) -> bool {
        env.storage().instance().get(&PAUSED_KEY).unwrap_or(false)
    }

    // ── Administration ────────────────────────────────────────────────────────

    /// Pauses or unpauses the contract (admin only).
    ///
    /// Emits [`Paused`].
    pub fn set_paused(env: Env, paused: bool) {
        Self::require_admin(&env);
        env.storage().instance().set(&PAUSED_KEY, &paused);
        extend_instance(&env);
        events::Paused { paused }.publish(&env);
    }

    // ── Internal Helpers ──────────────────────────────────────────────────────

    fn require_admin(env: &Env) {
        let admin: Address = match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(env, TrancheError::NotInitialized),
        };
        admin.require_auth();
    }
}
