#![no_std]

//! ZK compliance verifier: an on-chain Groth16 verifier over BN254 for the
//! Phase 4 privacy layer (PRD 5.8 and 12.2).
//!
//! An identity provider issues a credential; a holder proves, in zero
//! knowledge, "I hold a valid credential for level L, valid in ledger window
//! [S, E]". This contract checks that proof and nothing about who the holder
//! is. It does three separate jobs, one per entry point family:
//!
//! 1. **Verification** (`verify_proof`, #365): the Groth16 pairing check
//!    against the stored verifying key.
//! 2. **Replay protection** (#366): the proof's public inputs carry a ledger
//!    window, and a proof outside it is rejected. The window is capped at
//!    [`MAX_PROOF_WINDOW_LEDGERS`], so a proof cannot be made to live forever.
//! 3. **Nullifier set** (#367): each proof carries a nullifier, and
//!    `verify_and_consume` records it so the same proof cannot be accepted
//!    twice.
//!
//! # Public input layout
//!
//! A circuit compatible with this contract exposes exactly
//! [`NUM_PUBLIC_INPUTS`] public inputs, in this order, each a 32-byte
//! big-endian BN254 scalar-field element strictly below the field modulus:
//!
//! | index | name | meaning |
//! |---|---|---|
//! | 0 | nullifier | unique per credential use; opaque to this contract |
//! | 1 | level | verification level proven, 0 to 3 (fits a `u32`) |
//! | 2 | window start | first ledger sequence the proof is valid in |
//! | 3 | window end | last ledger sequence the proof is valid in (inclusive) |
//! | 4 | subject binding | [`ZkVerifierContract::binding_of`] of the address the proof is for |
//!
//! The provider and jurisdiction are not inputs: they are fixed inside the
//! circuit, and so inside the verifying key. One deployment verifies one
//! circuit.
//!
//! # Proof encoding
//!
//! A proof is 256 bytes: `A` (G1, 64) then `B` (G2, 128) then `C` (G1, 64),
//! each in the BN254 host-function encoding (CAP-74).

mod error;
mod events;
#[cfg(feature = "testutils")]
pub mod testutils;

pub use error::VerifierError;
pub use events::{
    AdminTransferCancelled, AdminTransferProposed, AdminTransferred, ConsumerSet, ProofConsumed,
    VerifyingKeySet,
};

use soroban_sdk::{
    contract, contractimpl, contracttype,
    crypto::bn254::{Bn254Fr, Bn254G1Affine, Bn254G2Affine},
    panic_with_error, symbol_short,
    xdr::ToXdr,
    Address, BytesN, Env, Symbol, Vec,
};
use stellarforge_common::{extend_instance, extend_persistent, storage::DAY_IN_LEDGERS};

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const PENDING_ADMIN_KEY: Symbol = symbol_short!("PADMIN");
const VK_KEY: Symbol = symbol_short!("VK");

/// Number of public inputs a compatible circuit exposes.
pub const NUM_PUBLIC_INPUTS: u32 = 5;

const IDX_NULLIFIER: u32 = 0;
const IDX_LEVEL: u32 = 1;
const IDX_WINDOW_START: u32 = 2;
const IDX_WINDOW_END: u32 = 3;
const IDX_BINDING: u32 = 4;

/// Longest ledger window a proof may declare: seven days of ledgers.
///
/// Bounds how long a leaked or sold proof stays useful, and bounds how long
/// `compliance` will cache the verified status it produces.
pub const MAX_PROOF_WINDOW_LEDGERS: u32 = 7 * DAY_IN_LEDGERS;

/// Ledgers a nullifier outlives its proof's window by. A nullifier only has to
/// be remembered while its proof could still pass the window check; the margin
/// absorbs the distance between a transaction's simulation and its inclusion.
const NULLIFIER_TTL_MARGIN: u32 = DAY_IN_LEDGERS;

/// The BN254 scalar field modulus `r`, big-endian. A public input at or above
/// this value is a non-canonical encoding of a smaller element; accepting it
/// would let one proof verify under many different input byte strings.
const FIELD_MODULUS_BE: [u8; 32] = [
    0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d,
    0x28, 0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
];

const PROOF_LEN: u32 = 256;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Present when the contract may call `verify_and_consume`.
    Consumer(Address),
    /// Present once a proof with this nullifier has been consumed. The value
    /// is the proof's window end, kept for inspection.
    Nullifier(BytesN<32>),
}

/// A Groth16 verifying key.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifyingKey {
    pub alpha: BytesN<64>,
    pub beta: BytesN<128>,
    pub gamma: BytesN<128>,
    pub delta: BytesN<128>,
    /// `NUM_PUBLIC_INPUTS + 1` points: the constant term, then one per input.
    pub ic: Vec<BytesN<64>>,
}

/// The decoded public inputs of a compliance proof.
struct Claim {
    nullifier: BytesN<32>,
    level: u32,
    window_start: u32,
    window_end: u32,
    binding: BytesN<32>,
}

#[contract]
pub struct ZkVerifierContract;

#[contractimpl]
impl ZkVerifierContract {
    /// Configures the contract as part of the deploy transaction. A
    /// constructor, not `initialize`, for the reason `compliance` gives: no
    /// window in which the contract exists with no admin.
    pub fn __constructor(env: Env, admin: Address, vk: VerifyingKey) {
        admin.require_auth();
        Self::validate_vk(&env, &vk);
        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&VK_KEY, &vk);
        extend_instance(&env);
    }

    /// Checks a proof against the public inputs and the current ledger,
    /// without changing state.
    ///
    /// Returns `true` when the proof verifies, and `false` when it is
    /// well-formed but does not (a tampered proof or inputs). Everything that
    /// is wrong in a way the pairing check cannot report is a typed error:
    /// malformed inputs, a window that is invalid, not yet open or closed
    /// ([`VerifierError::ProofExpired`]), and a nullifier that is already
    /// spent.
    ///
    /// This is a pure query. It does not record the nullifier, so a `true`
    /// here does not stop the same proof being used elsewhere; contracts that
    /// act on a proof must use [`ZkVerifierContract::verify_and_consume`].
    pub fn verify_proof(env: Env, proof: BytesN<256>, public_inputs: Vec<BytesN<32>>) -> bool {
        let claim = Self::parse_inputs(&env, &public_inputs);
        Self::check_window(&env, &claim);
        if Self::nullifier_spent(&env, &claim.nullifier) {
            panic_with_error!(&env, VerifierError::NullifierAlreadyUsed);
        }
        Self::pairing_holds(&env, &proof, &public_inputs)
    }

    /// Verifies a proof for `subject` and records its nullifier, returning
    /// `(level, window_end)`.
    ///
    /// Callable only by an allowed consumer (see
    /// [`ZkVerifierContract::set_consumer`]), which must authorize the call.
    /// Both restrictions close the same hole: if anyone could consume, an
    /// observer who sees a proof in a pending transaction could burn its
    /// nullifier first and the holder's own submission would fail.
    ///
    /// The proof must also be bound to `subject`: its binding input must equal
    /// [`ZkVerifierContract::binding_of`] of that address. Without it a proof
    /// is a bearer token any party could present for their own account.
    pub fn verify_and_consume(
        env: Env,
        consumer: Address,
        subject: Address,
        proof: BytesN<256>,
        public_inputs: Vec<BytesN<32>>,
    ) -> (u32, u32) {
        consumer.require_auth();
        let allowed: bool = env
            .storage()
            .persistent()
            .get(&DataKey::Consumer(consumer.clone()))
            .unwrap_or(false);
        if !allowed {
            panic_with_error!(&env, VerifierError::UnauthorizedConsumer);
        }

        let claim = Self::parse_inputs(&env, &public_inputs);
        if claim.binding != Self::binding_of(env.clone(), subject) {
            panic_with_error!(&env, VerifierError::SubjectMismatch);
        }
        Self::check_window(&env, &claim);
        if Self::nullifier_spent(&env, &claim.nullifier) {
            panic_with_error!(&env, VerifierError::NullifierAlreadyUsed);
        }
        if !Self::pairing_holds(&env, &proof, &public_inputs) {
            panic_with_error!(&env, VerifierError::InvalidProof);
        }

        let key = DataKey::Nullifier(claim.nullifier.clone());
        env.storage().persistent().set(&key, &claim.window_end);
        let keep =
            (claim.window_end - env.ledger().sequence()).saturating_add(NULLIFIER_TTL_MARGIN);
        env.storage().persistent().extend_ttl(&key, keep, keep);
        extend_instance(&env);

        events::ProofConsumed {
            nullifier: claim.nullifier,
            consumer,
            level: claim.level,
            expires_ledger: claim.window_end,
        }
        .publish(&env);

        (claim.level, claim.window_end)
    }

    /// Whether a proof with this nullifier has been consumed.
    pub fn is_nullifier_used(env: Env, nullifier: BytesN<32>) -> bool {
        Self::nullifier_spent(&env, &nullifier)
    }

    /// The value a circuit must expose as its subject-binding public input for
    /// `subject`: the SHA-256 of the address's XDR with the top byte cleared.
    /// Clearing it keeps the value below the field modulus, so it is always a
    /// canonical field element.
    pub fn binding_of(env: Env, subject: Address) -> BytesN<32> {
        let digest: BytesN<32> = env.crypto().sha256(&subject.to_xdr(&env)).into();
        let mut bytes = digest.to_array();
        bytes[0] = 0;
        BytesN::from_array(&env, &bytes)
    }

    /// The verifying key currently in force.
    pub fn verifying_key(env: Env) -> VerifyingKey {
        Self::vk(&env)
    }

    /// Replaces the verifying key, for a circuit upgrade. Every proof made
    /// against the old circuit stops verifying.
    pub fn set_verifying_key(env: Env, vk: VerifyingKey) {
        Self::require_admin(&env);
        Self::validate_vk(&env, &vk);
        env.storage().instance().set(&VK_KEY, &vk);
        extend_instance(&env);
        events::VerifyingKeySet {
            ic_len: vk.ic.len(),
        }
        .publish(&env);
    }

    /// Allows or disallows `consumer` to call `verify_and_consume`.
    pub fn set_consumer(env: Env, consumer: Address, allowed: bool) {
        Self::require_admin(&env);
        let key = DataKey::Consumer(consumer.clone());
        if allowed {
            env.storage().persistent().set(&key, &true);
            extend_persistent(&env, &key);
        } else {
            env.storage().persistent().remove(&key);
        }
        extend_instance(&env);
        events::ConsumerSet { consumer, allowed }.publish(&env);
    }

    pub fn is_consumer(env: Env, consumer: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Consumer(consumer))
            .unwrap_or(false)
    }

    /// Proposes `new_admin`; the handover completes when it calls
    /// `accept_admin`. Same two-step shape as `compliance` (#125).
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

    pub fn accept_admin(env: Env) {
        let pending: Address = match env.storage().instance().get(&PENDING_ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, VerifierError::NoPendingAdminTransfer),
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

    pub fn cancel_admin_transfer(env: Env) {
        Self::require_admin(&env);
        let pending: Address = match env.storage().instance().get(&PENDING_ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, VerifierError::NoPendingAdminTransfer),
        };
        env.storage().instance().remove(&PENDING_ADMIN_KEY);
        extend_instance(&env);
        events::AdminTransferCancelled {
            cancelled_proposed_admin: pending,
        }
        .publish(&env);
    }

    pub fn pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&PENDING_ADMIN_KEY)
    }

    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, VerifierError::NotInitialized),
        }
    }

    fn require_admin(env: &Env) {
        Self::admin(env.clone()).require_auth();
    }

    fn vk(env: &Env) -> VerifyingKey {
        match env.storage().instance().get(&VK_KEY) {
            Some(vk) => vk,
            None => panic_with_error!(env, VerifierError::NotInitialized),
        }
    }

    fn validate_vk(env: &Env, vk: &VerifyingKey) {
        if vk.ic.len() != NUM_PUBLIC_INPUTS + 1 {
            panic_with_error!(env, VerifierError::InvalidVerifyingKey);
        }
    }

    fn nullifier_spent(env: &Env, nullifier: &BytesN<32>) -> bool {
        env.storage()
            .persistent()
            .has(&DataKey::Nullifier(nullifier.clone()))
    }

    /// Decodes the public inputs, rejecting anything that is not exactly the
    /// documented layout in canonical form.
    fn parse_inputs(env: &Env, inputs: &Vec<BytesN<32>>) -> Claim {
        if inputs.len() != NUM_PUBLIC_INPUTS {
            panic_with_error!(env, VerifierError::MalformedInput);
        }
        for input in inputs.iter() {
            if input.to_array() >= FIELD_MODULUS_BE {
                panic_with_error!(env, VerifierError::MalformedInput);
            }
        }
        let small = |index: u32| -> u32 {
            let bytes = inputs.get_unchecked(index).to_array();
            if bytes[..28].iter().any(|b| *b != 0) {
                panic_with_error!(env, VerifierError::MalformedInput);
            }
            u32::from_be_bytes([bytes[28], bytes[29], bytes[30], bytes[31]])
        };
        Claim {
            nullifier: inputs.get_unchecked(IDX_NULLIFIER),
            level: small(IDX_LEVEL),
            window_start: small(IDX_WINDOW_START),
            window_end: small(IDX_WINDOW_END),
            binding: inputs.get_unchecked(IDX_BINDING),
        }
    }

    /// Rejects a proof whose window is invalid, not yet open, or closed.
    /// Both ends are inclusive.
    fn check_window(env: &Env, claim: &Claim) {
        if claim.window_end < claim.window_start
            || claim.window_end - claim.window_start > MAX_PROOF_WINDOW_LEDGERS
        {
            panic_with_error!(env, VerifierError::InvalidWindow);
        }
        let now = env.ledger().sequence();
        if now < claim.window_start {
            panic_with_error!(env, VerifierError::ProofNotYetValid);
        }
        if now > claim.window_end {
            panic_with_error!(env, VerifierError::ProofExpired);
        }
    }

    /// The Groth16 check: `e(-A, B) * e(alpha, beta) * e(vk_x, gamma) *
    /// e(C, delta) == 1`, where `vk_x = IC[0] + sum(input[i] * IC[i + 1])`.
    ///
    /// `A` and `C` are checked to be on the curve and reported as
    /// [`VerifierError::MalformedProof`]. `B` is validated by the host inside
    /// the pairing, which traps on a point that is not in the G2 subgroup; a
    /// proof whose `B` is garbage therefore aborts the transaction rather than
    /// returning `false`. Either way it is not accepted.
    fn pairing_holds(env: &Env, proof: &BytesN<256>, inputs: &Vec<BytesN<32>>) -> bool {
        let vk = Self::vk(env);
        let bn = env.crypto().bn254();

        let raw = proof.to_array();
        let a = Bn254G1Affine::from_bytes(Self::slice::<64>(env, &raw, 0));
        let b = Bn254G2Affine::from_bytes(Self::slice::<128>(env, &raw, 64));
        let c = Bn254G1Affine::from_bytes(Self::slice::<64>(env, &raw, 192));
        if !bn.g1_is_on_curve(&a) || !bn.g1_is_on_curve(&c) {
            panic_with_error!(env, VerifierError::MalformedProof);
        }

        let mut points: Vec<Bn254G1Affine> = Vec::new(env);
        let mut scalars: Vec<Bn254Fr> = Vec::new(env);
        for i in 0..NUM_PUBLIC_INPUTS {
            points.push_back(Bn254G1Affine::from_bytes(vk.ic.get_unchecked(i + 1)));
            scalars.push_back(Bn254Fr::from_bytes(inputs.get_unchecked(i)));
        }
        let vk_x = bn.g1_add(
            &Bn254G1Affine::from_bytes(vk.ic.get_unchecked(0)),
            &bn.g1_msm(points, scalars),
        );

        let mut g1s: Vec<Bn254G1Affine> = Vec::new(env);
        g1s.push_back(-a);
        g1s.push_back(Bn254G1Affine::from_bytes(vk.alpha));
        g1s.push_back(vk_x);
        g1s.push_back(c);
        let mut g2s: Vec<Bn254G2Affine> = Vec::new(env);
        g2s.push_back(b);
        g2s.push_back(Bn254G2Affine::from_bytes(vk.beta));
        g2s.push_back(Bn254G2Affine::from_bytes(vk.gamma));
        g2s.push_back(Bn254G2Affine::from_bytes(vk.delta));
        bn.pairing_check(g1s, g2s)
    }

    fn slice<const N: usize>(env: &Env, raw: &[u8; PROOF_LEN as usize], from: usize) -> BytesN<N> {
        let mut out = [0u8; N];
        out.copy_from_slice(&raw[from..from + N]);
        BytesN::from_array(env, &out)
    }
}
