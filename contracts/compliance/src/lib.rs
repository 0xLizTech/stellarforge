#![no_std]

//! Compliance Engine — KYC/AML status registry.
//! Phase 1 skeleton: address allowlisting + jurisdiction tagging.

mod error;
mod events;

pub use error::ComplianceError;
pub use events::{
    AdminTransferCancelled, AdminTransferProposed, AdminTransferred, JurisdictionDeniedSet,
    KycRevoked, KycSet, Paused, ZkRevoked, ZkVerified, ZkVerifierSet,
};

use soroban_sdk::{
    contract, contractimpl, contracttype, panic_with_error, symbol_short, vec, Address, BytesN,
    Env, IntoVal, String, Symbol, Vec,
};
use stellarforge_common::{extend_instance, extend_persistent, storage::DAY_IN_LEDGERS};

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const PAUSED_KEY: Symbol = symbol_short!("PAUSED");
const PENDING_ADMIN_KEY: Symbol = symbol_short!("PADMIN");
const ZK_VERIFIER_KEY: Symbol = symbol_short!("ZKVER");

/// Ledgers a cached ZK status outlives its expiry by in storage. The status
/// stops counting at `expires_ledger` regardless; the margin only keeps the
/// entry readable (not archived) through the ledger it expires on.
const ZK_TTL_MARGIN: u32 = DAY_IN_LEDGERS;

/// Highest verification level on the scale: 0 none, 1 basic, 2 full,
/// 3 accredited.
pub const MAX_LEVEL: u32 = 3;

/// Largest batch `set_kyc_batch`/`revoke_kyc_batch` will accept in one call.
///
/// Each record is its own ledger write, and a transaction is held to the
/// network's per-invocation resource limits, so a batch has to stay well
/// inside them.
pub const MAX_BATCH_SIZE: u32 = 50;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    KycStatus(Address),
    /// Present and `true` when transfers to or from this ISO 3166-1 alpha-2
    /// jurisdiction are blocked regardless of verification level. Absent
    /// (not merely `false`) is the default, unblocked state.
    JurisdictionDenied(String),
    /// The cached result of a verified ZK compliance proof.
    ZkStatus(Address),
}

/// A subject's verified status, cached from an accepted ZK proof.
///
/// Holds no identity: only the level the proof established and the last ledger
/// sequence (inclusive) it holds for, which is the end of the proof's ledger
/// window.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ZkRecord {
    pub level: u32,
    pub expires_ledger: u32,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct KycRecord {
    /// ISO-3166-1 alpha-2 country code
    pub jurisdiction: String,
    /// Verification level: 0=none, 1=basic, 2=full, 3=accredited
    pub level: u32,
    /// Unix timestamp of expiry (0 = never)
    pub expires_at: u64,
}

#[contract]
pub struct ComplianceContract;

#[contractimpl]
impl ComplianceContract {
    /// Configures the contract as part of the deploy transaction.
    ///
    /// A constructor rather than a separate `initialize` entry point: the two
    /// are equivalent once the contract is running, but a separate call leaves
    /// a window in which the contract exists with no admin and anyone may name
    /// themselves. `require_auth` on `admin` still applies, so a deployer
    /// cannot hand the role to a key whose holder has not signed for it.
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&PAUSED_KEY, &false);

        extend_instance(&env);
    }

    /// Set or update KYC record for an address.
    pub fn set_kyc(env: Env, subject: Address, record: KycRecord) {
        Self::require_admin(&env);
        Self::require_not_paused(&env);
        Self::validate_record(&env, &record);
        let key = DataKey::KycStatus(subject.clone());
        env.storage().persistent().set(&key, &record);

        extend_instance(&env);
        extend_persistent(&env, &key);

        events::KycSet { subject, record }.publish(&env);
    }

    /// Set or update KYC records for up to [`MAX_BATCH_SIZE`] addresses in one
    /// call.
    ///
    /// Onboarding many holders one `set_kyc` per transaction does not scale
    /// past a handful of addresses; this amortises the admin's signature and
    /// the transaction's base fee across the whole batch.
    ///
    /// Every record is validated before any of them are written: a batch
    /// either lands in full or not at all, so operators never have to
    /// reconcile which prefix of a partially-applied batch actually took
    /// effect. One [`events::KycSet`] is published per record, exactly as if
    /// [`ComplianceContract::set_kyc`] had been called once per entry, so a
    /// listener watching for individual decisions sees the same events either
    /// way.
    pub fn set_kyc_batch(env: Env, records: Vec<(Address, KycRecord)>) {
        Self::require_admin(&env);

        if records.len() > MAX_BATCH_SIZE {
            panic_with_error!(&env, ComplianceError::BatchTooLarge);
        }
        for (_, record) in records.iter() {
            Self::validate_record(&env, &record);
        }

        extend_instance(&env);

        for (subject, record) in records.iter() {
            let key = DataKey::KycStatus(subject.clone());
            env.storage().persistent().set(&key, &record);
            extend_persistent(&env, &key);

            events::KycSet { subject, record }.publish(&env);
        }
    }

    /// Revoke KYC for up to [`MAX_BATCH_SIZE`] addresses in one call.
    ///
    /// A subject with no existing record is silently skipped, matching
    /// [`ComplianceContract::revoke_kyc`]'s own behavior: revoking an unknown
    /// subject changes nothing, so it publishes nothing.
    pub fn revoke_kyc_batch(env: Env, subjects: Vec<Address>) {
        Self::require_admin(&env);

        if subjects.len() > MAX_BATCH_SIZE {
            panic_with_error!(&env, ComplianceError::BatchTooLarge);
        }

        extend_instance(&env);

        for subject in subjects.iter() {
            let key = DataKey::KycStatus(subject.clone());
            let removed: Option<KycRecord> = env.storage().persistent().get(&key);
            if let Some(record) = removed {
                env.storage().persistent().remove(&key);
                events::KycRevoked { subject, record }.publish(&env);
            }
        }
    }

    /// Revoke KYC for an address.
    pub fn revoke_kyc(env: Env, subject: Address) {
        Self::require_admin(&env);
        Self::require_not_paused(&env);
        let key = DataKey::KycStatus(subject.clone());
        let removed: Option<KycRecord> = env.storage().persistent().get(&key);

        extend_instance(&env);

        if let Some(record) = removed {
            env.storage().persistent().remove(&key);
            events::KycRevoked { subject, record }.publish(&env);
        }
    }

    /// Returns true if the address has at minimum the required verification level
    /// and the record is not expired.
    ///
    /// A pure query: it does not touch the ledger. Contracts screening a
    /// transfer should call [`ComplianceContract::screen`] instead.
    pub fn is_compliant(env: Env, subject: Address, min_level: u32) -> bool {
        Self::evaluate(&env, subject, min_level)
    }

    /// Screens `subject` and refreshes the lifetime of the record consulted.
    ///
    /// Identical to [`ComplianceContract::is_compliant`] except that it
    /// extends the record's TTL. A KYC record is written once and thereafter
    /// only read, so it has no other opportunity to be refreshed; screening is
    /// the moment the holder is demonstrably active. This is the entry point
    /// `rwa-asset` binds to, where the caller is already paying for a ledger
    /// write, which is why the extension does not belong on the pure query.
    pub fn screen(env: Env, subject: Address, min_level: u32) -> bool {
        extend_persistent(&env, &DataKey::KycStatus(subject.clone()));
        Self::evaluate(&env, subject, min_level)
    }

    pub fn get_kyc(env: Env, subject: Address) -> Option<KycRecord> {
        env.storage().persistent().get(&DataKey::KycStatus(subject))
    }

    /// Sets the `zk-verifier` contract proofs are checked against. This
    /// contract must also be allowed there as a consumer
    /// (`ZkVerifierContract::set_consumer`), or `submit_zk_proof` is refused.
    pub fn set_zk_verifier(env: Env, verifier: Address) {
        Self::require_admin(&env);
        env.storage().instance().set(&ZK_VERIFIER_KEY, &verifier);
        extend_instance(&env);
        events::ZkVerifierSet { verifier }.publish(&env);
    }

    pub fn zk_verifier(env: Env) -> Option<Address> {
        env.storage().instance().get(&ZK_VERIFIER_KEY)
    }

    /// Establishes `subject`'s compliance from a zero-knowledge proof instead
    /// of a plain KYC record (#368).
    ///
    /// The verifier checks the proof, its ledger window and its nullifier (see
    /// the `zk-verifier` crate docs); on success the level it proved and the
    /// end of its window are cached here, so later transfers screen against
    /// the cache and carry no proof. That is the point of the expiry: the
    /// status lapses by itself when the window closes, and the holder submits
    /// a fresh proof to renew it.
    ///
    /// `subject` must authorize the call. The proof is bound to `subject`
    /// inside the verifier, so another party cannot present it for their own
    /// address, and requiring `subject`'s signature here stops a third party
    /// consuming a proof's nullifier on the holder's behalf.
    ///
    /// A fresh proof replaces whatever status was cached, including a longer
    /// or higher one. Holders who want to keep a higher level must not submit
    /// a lower one.
    pub fn submit_zk_proof(
        env: Env,
        subject: Address,
        proof: BytesN<256>,
        public_inputs: Vec<BytesN<32>>,
    ) {
        subject.require_auth();
        Self::require_not_paused(&env);
        let verifier: Address = match env.storage().instance().get(&ZK_VERIFIER_KEY) {
            Some(v) => v,
            None => panic_with_error!(&env, ComplianceError::ZkVerifierNotSet),
        };

        let (level, expires_ledger): (u32, u32) = env.invoke_contract(
            &verifier,
            &Symbol::new(&env, "verify_and_consume"),
            vec![
                &env,
                env.current_contract_address().into_val(&env),
                subject.clone().into_val(&env),
                proof.into_val(&env),
                public_inputs.into_val(&env),
            ],
        );
        if level > MAX_LEVEL {
            panic_with_error!(&env, ComplianceError::InvalidZkLevel);
        }

        let key = DataKey::ZkStatus(subject.clone());
        env.storage().persistent().set(
            &key,
            &ZkRecord {
                level,
                expires_ledger,
            },
        );
        let keep = expires_ledger
            .saturating_sub(env.ledger().sequence())
            .saturating_add(ZK_TTL_MARGIN);
        env.storage().persistent().extend_ttl(&key, keep, keep);
        extend_instance(&env);

        events::ZkVerified {
            subject,
            level,
            expires_ledger,
        }
        .publish(&env);
    }

    /// Returns true if `subject` has a cached ZK status at or above
    /// `min_level` that has not expired.
    ///
    /// A pure query, and independent of KYC records: it answers only whether
    /// a proof-backed status holds. `is_compliant` and `screen` accept either
    /// route.
    pub fn is_compliant_zk(env: Env, subject: Address, min_level: u32) -> bool {
        Self::zk_holds(&env, &subject, min_level)
    }

    pub fn get_zk_status(env: Env, subject: Address) -> Option<ZkRecord> {
        env.storage().persistent().get(&DataKey::ZkStatus(subject))
    }

    /// Removes `subject`'s cached ZK status before it expires.
    ///
    /// The counterpart of `revoke_kyc` for the proof route: without it an
    /// admin could end a record-backed holder's access but not a proof-backed
    /// one's, and the proof's window can be up to a week long. The consumed
    /// nullifier stays spent, so the same proof cannot be resubmitted.
    pub fn revoke_zk(env: Env, subject: Address) {
        Self::require_admin(&env);
        let key = DataKey::ZkStatus(subject.clone());
        extend_instance(&env);
        if env.storage().persistent().has(&key) {
            env.storage().persistent().remove(&key);
            events::ZkRevoked { subject }.publish(&env);
        }
    }

    /// Block or unblock an entire jurisdiction, regardless of any individual
    /// holder's verification level there.
    ///
    /// Issuers must be able to exclude a jurisdiction outright (sanctions, a
    /// market they are not licensed in) rather than only gate it by level,
    /// since a denied jurisdiction can hold verified, high-level KYC records
    /// and still need blocking (#141). This lives here, not in `rwa-asset`,
    /// for the reason ADR-004 gives for keeping jurisdictional rules out of
    /// the asset contract: they are the most change-prone rule in the
    /// protocol, and the asset contract has no upgrade path.
    pub fn set_jurisdiction_denied(env: Env, jurisdiction: String, denied: bool) {
        Self::require_admin(&env);
        Self::validate_jurisdiction_shape(&env, &jurisdiction);

        let key = DataKey::JurisdictionDenied(jurisdiction.clone());
        if denied {
            env.storage().persistent().set(&key, &true);
            extend_persistent(&env, &key);
        } else {
            env.storage().persistent().remove(&key);
        }
        extend_instance(&env);

        events::JurisdictionDeniedSet {
            jurisdiction,
            denied,
        }
        .publish(&env);
    }

    pub fn is_jurisdiction_denied(env: Env, jurisdiction: String) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::JurisdictionDenied(jurisdiction))
            .unwrap_or(false)
    }

    /// Hands the admin role to `new_admin`.
    /// Proposes `new_admin` as the next admin. Only the current admin may
    /// call this; `new_admin` has not authorized anything yet.
    ///
    /// Two-step handover (#125), replacing the single-transaction dual-auth
    /// `transfer_admin` ADR-002 originally specified. ADR-002 rejected this
    /// shape for Phase 1 only because the SDK could not build a transaction
    /// carrying two distinct signers (#31); #31 is closed, and ADR-006
    /// revisits the tradeoff now that it no longer applies. The underlying
    /// guarantee is unchanged: a handover to a key nobody controls still
    /// cannot complete, because `accept_admin` still requires that key's own
    /// signature. For this contract that guarantee matters most: a
    /// compromised key can mark any address permanently compliant on every
    /// asset screening against it, and a lost one leaves records unrenewable
    /// until every dependent asset's transfers fail (IR-04).
    ///
    /// Calling this again before `accept_admin` replaces the pending
    /// proposal rather than requiring `cancel_admin_transfer` first.
    pub fn propose_admin(env: Env, new_admin: Address) {
        Self::require_admin(&env);
        let current = Self::admin(env.clone());
        env.storage().instance().set(&PENDING_ADMIN_KEY, &new_admin);
        extend_instance(&env);

        events::AdminTransferProposed {
            current,
            proposed_admin: new_admin,
        }
        .publish(&env);
    }

    /// Completes a handover `propose_admin` started. Only the proposed admin
    /// may call this, and only its own signature is required: the current
    /// admin already authorized the proposal, which is where the "both
    /// sides consented" guarantee comes from now.
    pub fn accept_admin(env: Env) {
        let pending: Address = match env.storage().instance().get(&PENDING_ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, ComplianceError::NoPendingAdminTransfer),
        };
        pending.require_auth();

        let previous = Self::admin(env.clone());
        env.storage().instance().set(&ADMIN_KEY, &pending);
        env.storage().instance().remove(&PENDING_ADMIN_KEY);
        extend_instance(&env);

        events::AdminTransferred {
            previous,
            new_admin: pending,
        }
        .publish(&env);
    }

    /// Withdraws a pending proposal before it is accepted. Only the current
    /// admin may call this, which is what makes a mistaken or no-longer-wanted
    /// proposal reversible without waiting for the proposed admin to act (or
    /// refuse to).
    pub fn cancel_admin_transfer(env: Env) {
        Self::require_admin(&env);
        let pending: Address = match env.storage().instance().get(&PENDING_ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, ComplianceError::NoPendingAdminTransfer),
        };
        env.storage().instance().remove(&PENDING_ADMIN_KEY);
        extend_instance(&env);

        events::AdminTransferCancelled {
            cancelled_proposed_admin: pending,
        }
        .publish(&env);
    }

    /// The address `accept_admin` would install if called now, or `None` if
    /// no transfer is pending.
    pub fn pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&PENDING_ADMIN_KEY)
    }

    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, ComplianceError::NotInitialized),
        }
    }

    pub fn paused(env: Env) -> bool {
        env.storage().instance().get(&PAUSED_KEY).unwrap_or(false)
    }

    /// Emergency brake on new KYC decisions (IR follow-up: only `rwa-asset`
    /// could pause; a compromised compliance admin had no circuit breaker).
    ///
    /// Blocks `set_kyc`/`revoke_kyc` only. `screen`/`is_compliant` stay open
    /// while paused: they decide nothing new, and failing them closed would
    /// make every `rwa-asset` transfer fail the moment compliance pauses,
    /// turning a brake on bad writes into an outage for every holder with an
    /// already-valid record. `transfer_admin` also stays open, matching
    /// `rwa-asset`'s own exemption, so a compromised admin key can still be
    /// rotated out while paused.
    pub fn set_paused(env: Env, paused: bool) {
        Self::require_admin(&env);
        env.storage().instance().set(&PAUSED_KEY, &paused);
        extend_instance(&env);
        events::Paused { paused }.publish(&env);
    }

    fn require_admin(env: &Env) {
        Self::admin(env.clone()).require_auth();
    }

    fn require_not_paused(env: &Env) {
        if Self::paused(env.clone()) {
            panic_with_error!(env, ComplianceError::ContractPaused);
        }
    }

    /// Rejects a record that could only be an input error (IR-08).
    ///
    /// Each of these used to be stored as given and then screen wrongly, with
    /// nothing to tell the admin that the record was not what they meant.
    fn validate_record(env: &Env, record: &KycRecord) {
        // A level above the scale satisfies every `min_level` an asset could
        // configure, including tiers that do not exist yet.
        if record.level > MAX_LEVEL {
            panic_with_error!(env, ComplianceError::InvalidLevel);
        }

        // An already-expired record screens as non-compliant from the moment
        // it is written. Zero is the explicit "never expires".
        if record.expires_at != 0 && record.expires_at <= env.ledger().timestamp() {
            panic_with_error!(env, ComplianceError::AlreadyExpired);
        }

        Self::validate_jurisdiction_shape(env, &record.jurisdiction);
    }

    /// ISO 3166-1 alpha-2: exactly two ASCII uppercase letters. This checks
    /// shape, not membership, so a well-formed but unassigned code passes.
    ///
    /// Shared by `set_kyc`'s record validation and `set_jurisdiction_denied`,
    /// so a deny-list entry can never be stored in a shape `evaluate` could
    /// never match against a real record's `jurisdiction` field.
    fn validate_jurisdiction_shape(env: &Env, jurisdiction: &String) {
        let mut code = [0u8; 2];
        if jurisdiction.len() != 2 {
            panic_with_error!(env, ComplianceError::InvalidJurisdiction);
        }
        jurisdiction.copy_into_slice(&mut code);
        if !code.iter().all(u8::is_ascii_uppercase) {
            panic_with_error!(env, ComplianceError::InvalidJurisdiction);
        }
    }

    fn zk_holds(env: &Env, subject: &Address, min_level: u32) -> bool {
        let record: Option<ZkRecord> = env
            .storage()
            .persistent()
            .get(&DataKey::ZkStatus(subject.clone()));
        match record {
            None => false,
            Some(r) => r.level >= min_level && env.ledger().sequence() <= r.expires_ledger,
        }
    }

    /// A subject is compliant if a KYC record satisfies the level, or a
    /// proof-backed status does. The proof route is an alternative to the
    /// record, not an addition to it, so it is consulted only when the record
    /// route fails (and costs a transfer one extra read only then).
    fn evaluate(env: &Env, subject: Address, min_level: u32) -> bool {
        Self::evaluate_record(env, subject.clone(), min_level)
            || Self::zk_holds(env, &subject, min_level)
    }

    fn evaluate_record(env: &Env, subject: Address, min_level: u32) -> bool {
        let record: Option<KycRecord> =
            env.storage().persistent().get(&DataKey::KycStatus(subject));

        match record {
            None => false,
            Some(r) => {
                let not_expired = r.expires_at == 0 || r.expires_at > env.ledger().timestamp();
                let jurisdiction_allowed =
                    !Self::is_jurisdiction_denied(env.clone(), r.jurisdiction.clone());
                r.level >= min_level && not_expired && jurisdiction_allowed
            }
        }
    }
}
