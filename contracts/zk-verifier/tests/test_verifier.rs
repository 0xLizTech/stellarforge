#![cfg(all(test, feature = "testutils"))]

//! Tests for the Groth16 verifier (#365), its ledger-window replay protection
//! (#366), its nullifier set (#367) and its per-circuit key storage (#364).
//!
//! The key and proofs come from `zk_verifier::testutils`, which is
//! self-consistent but not a real trusted setup; see that module.

use soroban_sdk::{
    testutils::{storage::Persistent as _, Address as _, Events, Ledger},
    xdr::ToXdr,
    Address, BytesN, Env, Event, Symbol, Vec,
};

use stellarforge_common::storage::DAY_IN_LEDGERS;
use zk_verifier::{
    testutils::{prove, public_inputs, verifying_key},
    AdminTransferCancelled, AdminTransferProposed, AdminTransferred, CircuitKeyRemoved,
    ConsumerCircuitSet, ConsumerSet, DataKey, ProofConsumed, VerifierError, VerifyingKey,
    VerifyingKeySet, ZkVerifierContract, ZkVerifierContractClient, DEFAULT_CIRCUIT,
    MAX_PROOF_WINDOW_LEDGERS,
};

const NOW: u32 = 1_000;

struct Harness<'a> {
    env: Env,
    admin: Address,
    consumer: Address,
    subject: Address,
    contract_id: Address,
    client: ZkVerifierContractClient<'a>,
}

fn setup<'a>() -> Harness<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = NOW);

    let admin = Address::generate(&env);
    let consumer = Address::generate(&env);
    let subject = Address::generate(&env);
    let vk = verifying_key(&env);
    let contract_id = env.register(ZkVerifierContract, (&admin, &vk));
    let client = ZkVerifierContractClient::new(&env, &contract_id);
    client.set_consumer(&consumer, &true);

    Harness {
        env,
        admin,
        consumer,
        subject,
        contract_id,
        client,
    }
}

impl Harness<'_> {
    /// Inputs and a matching proof for the harness subject, valid in
    /// `[NOW - 10, NOW + 100]`.
    fn claim(&self, nullifier: u32, level: u32) -> (BytesN<256>, Vec<BytesN<32>>) {
        self.claim_in(nullifier, level, NOW - 10, NOW + 100)
    }

    fn claim_in(
        &self,
        nullifier: u32,
        level: u32,
        start: u32,
        end: u32,
    ) -> (BytesN<256>, Vec<BytesN<32>>) {
        let inputs = public_inputs(&self.env, nullifier, level, start, end, &self.subject);
        (prove(&self.env, &inputs), inputs)
    }

    fn consume(&self, proof: &BytesN<256>, inputs: &Vec<BytesN<32>>) -> (u32, u32) {
        self.client
            .verify_and_consume(&self.consumer, &self.subject, proof, inputs)
    }
}

// ─── verify_proof (#365) ────────────────────────────────────────────────────

#[test]
fn test_valid_proof_passes() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    assert!(h.client.verify_proof(&proof, &inputs));
}

#[test]
fn test_verify_proof_does_not_change_state() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    assert!(h.client.verify_proof(&proof, &inputs));
    assert!(h.client.verify_proof(&proof, &inputs));
    assert!(!h.client.is_nullifier_used(&inputs.get_unchecked(0)));
}

#[test]
fn test_tampered_public_input_fails() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);

    // Claim a higher level than the proof was made for.
    let mut tampered = inputs.clone();
    let mut level = [0u8; 32];
    level[31] = 3;
    tampered.set(1, BytesN::from_array(&h.env, &level));

    assert!(!h.client.verify_proof(&proof, &tampered));
    // The honest inputs still pass: the failure is the tampering.
    assert!(h.client.verify_proof(&proof, &inputs));
}

#[test]
fn test_tampered_nullifier_fails() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    let mut tampered = inputs.clone();
    let mut nullifier = [0u8; 32];
    nullifier[31] = 2;
    tampered.set(0, BytesN::from_array(&h.env, &nullifier));
    assert!(!h.client.verify_proof(&proof, &tampered));
}

#[test]
fn test_proof_made_for_other_inputs_fails() {
    let h = setup();
    let (proof_a, _) = h.claim(1, 1);
    let (_, inputs_b) = h.claim(2, 1);
    assert!(!h.client.verify_proof(&proof_a, &inputs_b));
}

#[test]
fn test_tampered_proof_point_fails() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);

    // Replace C with another valid curve point (the G1 generator, (1, 2)).
    let mut bytes = proof.to_array();
    bytes[192..256].fill(0);
    bytes[223] = 1;
    bytes[255] = 2;
    let tampered = BytesN::from_array(&h.env, &bytes);

    assert!(!h.client.verify_proof(&tampered, &inputs));
}

#[test]
fn test_proof_point_off_the_curve_is_malformed() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);

    // (1, 3) is not on y^2 = x^3 + 3.
    let mut bytes = proof.to_array();
    bytes[192..256].fill(0);
    bytes[223] = 1;
    bytes[255] = 3;
    let tampered = BytesN::from_array(&h.env, &bytes);

    assert_eq!(
        h.client.try_verify_proof(&tampered, &inputs),
        Err(Ok(VerifierError::MalformedProof.into()))
    );
}

#[test]
fn test_wrong_number_of_inputs_is_malformed() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    let mut short = Vec::new(&h.env);
    for i in 0..4 {
        short.push_back(inputs.get_unchecked(i));
    }
    assert_eq!(
        h.client.try_verify_proof(&proof, &short),
        Err(Ok(VerifierError::MalformedInput.into()))
    );
}

#[test]
fn test_input_at_or_above_the_field_modulus_is_malformed() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    // r itself, and 2^256 - 1: both non-canonical.
    let r: [u8; 32] = [
        0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58,
        0x5d, 0x28, 0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00,
        0x00, 0x01,
    ];
    for bad in [r, [0xff; 32]] {
        let mut tampered = inputs.clone();
        tampered.set(0, BytesN::from_array(&h.env, &bad));
        assert_eq!(
            h.client.try_verify_proof(&proof, &tampered),
            Err(Ok(VerifierError::MalformedInput.into()))
        );
    }
}

#[test]
fn test_level_that_does_not_fit_u32_is_malformed() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    let mut big = [0u8; 32];
    big[27] = 1; // 2^32
    let mut tampered = inputs.clone();
    tampered.set(1, BytesN::from_array(&h.env, &big));
    assert_eq!(
        h.client.try_verify_proof(&proof, &tampered),
        Err(Ok(VerifierError::MalformedInput.into()))
    );
}

// ─── Ledger window (#366) ───────────────────────────────────────────────────

#[test]
fn test_expired_proof_is_rejected() {
    let h = setup();
    let (proof, inputs) = h.claim_in(1, 1, NOW - 50, NOW + 5);
    assert!(h.client.verify_proof(&proof, &inputs));

    h.env.ledger().with_mut(|l| l.sequence_number = NOW + 6);
    assert_eq!(
        h.client.try_verify_proof(&proof, &inputs),
        Err(Ok(VerifierError::ProofExpired.into()))
    );
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::ProofExpired.into()))
    );
}

#[test]
fn test_proof_not_yet_valid_is_rejected() {
    let h = setup();
    let (proof, inputs) = h.claim_in(1, 1, NOW + 1, NOW + 50);
    assert_eq!(
        h.client.try_verify_proof(&proof, &inputs),
        Err(Ok(VerifierError::ProofNotYetValid.into()))
    );

    h.env.ledger().with_mut(|l| l.sequence_number = NOW + 1);
    assert!(h.client.verify_proof(&proof, &inputs));
}

#[test]
fn test_window_bounds_are_inclusive() {
    let h = setup();
    let (proof, inputs) = h.claim_in(1, 1, NOW, NOW);
    // A one-ledger window, and now is that ledger.
    assert!(h.client.verify_proof(&proof, &inputs));
    h.env.ledger().with_mut(|l| l.sequence_number = NOW + 1);
    assert_eq!(
        h.client.try_verify_proof(&proof, &inputs),
        Err(Ok(VerifierError::ProofExpired.into()))
    );
}

#[test]
fn test_inverted_window_is_invalid() {
    let h = setup();
    let (proof, inputs) = h.claim_in(1, 1, NOW + 10, NOW - 10);
    assert_eq!(
        h.client.try_verify_proof(&proof, &inputs),
        Err(Ok(VerifierError::InvalidWindow.into()))
    );
}

#[test]
fn test_window_longer_than_the_cap_is_invalid() {
    let h = setup();
    let (proof, inputs) = h.claim_in(1, 1, NOW, NOW + MAX_PROOF_WINDOW_LEDGERS + 1);
    assert_eq!(
        h.client.try_verify_proof(&proof, &inputs),
        Err(Ok(VerifierError::InvalidWindow.into()))
    );
    // Exactly the cap is allowed.
    let (proof, inputs) = h.claim_in(1, 1, NOW, NOW + MAX_PROOF_WINDOW_LEDGERS);
    assert!(h.client.verify_proof(&proof, &inputs));
}

// ─── Nullifier set (#367) ───────────────────────────────────────────────────

#[test]
fn test_consume_returns_level_and_expiry_and_records_the_nullifier() {
    let h = setup();
    let (proof, inputs) = h.claim(7, 2);
    assert!(!h.client.is_nullifier_used(&inputs.get_unchecked(0)));

    assert_eq!(h.consume(&proof, &inputs), (2, NOW + 100));
    assert!(h.client.is_nullifier_used(&inputs.get_unchecked(0)));
}

#[test]
fn test_reusing_a_proof_fails() {
    let h = setup();
    let (proof, inputs) = h.claim(7, 2);
    h.consume(&proof, &inputs);

    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::NullifierAlreadyUsed.into()))
    );
    // The read-only check reports the spent nullifier too, rather than
    // calling the proof good.
    assert_eq!(
        h.client.try_verify_proof(&proof, &inputs),
        Err(Ok(VerifierError::NullifierAlreadyUsed.into()))
    );
}

#[test]
fn test_same_nullifier_in_a_new_proof_is_still_a_duplicate() {
    let h = setup();
    let (proof, inputs) = h.claim(7, 1);
    h.consume(&proof, &inputs);

    // A fresh proof (different level, different window) reusing the nullifier.
    let (proof2, inputs2) = h.claim_in(7, 3, NOW - 5, NOW + 200);
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof2, &inputs2),
        Err(Ok(VerifierError::NullifierAlreadyUsed.into()))
    );
}

#[test]
fn test_distinct_nullifiers_are_independent() {
    let h = setup();
    let (p1, i1) = h.claim(1, 1);
    let (p2, i2) = h.claim(2, 1);
    h.consume(&p1, &i1);
    h.consume(&p2, &i2);
    assert!(h.client.is_nullifier_used(&i1.get_unchecked(0)));
    assert!(h.client.is_nullifier_used(&i2.get_unchecked(0)));
}

#[test]
fn test_nullifier_survives_for_the_whole_window() {
    let h = setup();
    let (proof, inputs) = h.claim(7, 1);
    h.consume(&proof, &inputs);

    let key = DataKey::Nullifier(inputs.get_unchecked(0));
    let ttl = h.env.as_contract(&h.contract_id, || {
        h.env.storage().persistent().get_ttl(&key)
    });
    // Alive past the window end (100 ledgers away), with the margin on top.
    assert!(ttl >= 100 + DAY_IN_LEDGERS, "nullifier ttl {ttl} too short");

    h.env.ledger().with_mut(|l| l.sequence_number = NOW + 100);
    assert!(h.client.is_nullifier_used(&inputs.get_unchecked(0)));
}

#[test]
fn test_a_failed_proof_does_not_burn_its_nullifier() {
    let h = setup();
    let (proof_a, _) = h.claim(1, 1);
    let (_, inputs_b) = h.claim(2, 1);

    // A mismatched proof is rejected as invalid...
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof_a, &inputs_b),
        Err(Ok(VerifierError::InvalidProof.into()))
    );
    // ...and the nullifier it named is still free for the real proof.
    assert!(!h.client.is_nullifier_used(&inputs_b.get_unchecked(0)));
}

#[test]
fn test_consume_publishes_an_event() {
    let h = setup();
    let (proof, inputs) = h.claim(7, 2);
    h.consume(&proof, &inputs);

    let expected = ProofConsumed {
        nullifier: inputs.get_unchecked(0),
        consumer: h.consumer.clone(),
        level: 2,
        expires_ledger: NOW + 100,
    };
    assert_eq!(
        h.env.events().all(),
        std::vec![expected.to_xdr(&h.env, &h.contract_id)]
    );
}

// ─── Subject binding and consumers ──────────────────────────────────────────

#[test]
fn test_proof_for_another_subject_is_rejected() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    let thief = Address::generate(&h.env);
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &thief, &proof, &inputs),
        Err(Ok(VerifierError::SubjectMismatch.into()))
    );
    assert!(!h.client.is_nullifier_used(&inputs.get_unchecked(0)));
}

#[test]
fn test_binding_is_a_canonical_field_element_and_per_address() {
    let h = setup();
    let a = h.client.binding_of(&h.subject);
    let b = h.client.binding_of(&Address::generate(&h.env));
    assert_ne!(a, b);
    assert_eq!(a.to_array()[0], 0);
}

#[test]
fn test_only_an_allowed_consumer_can_consume() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    let stranger = Address::generate(&h.env);
    assert_eq!(
        h.client
            .try_verify_and_consume(&stranger, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::UnauthorizedConsumer.into()))
    );
    assert!(!h.client.is_nullifier_used(&inputs.get_unchecked(0)));
}

#[test]
fn test_removing_a_consumer_revokes_access() {
    let h = setup();
    assert!(h.client.is_consumer(&h.consumer));
    h.client.set_consumer(&h.consumer, &false);
    assert!(!h.client.is_consumer(&h.consumer));

    let (proof, inputs) = h.claim(1, 1);
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::UnauthorizedConsumer.into()))
    );
}

#[test]
fn test_consume_requires_the_consumers_authorization() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    h.consume(&proof, &inputs);

    let auths = h.env.auths();
    assert!(
        auths.iter().any(|(addr, _)| *addr == h.consumer),
        "verify_and_consume did not require the consumer's auth"
    );
}

// ─── Configuration and admin ────────────────────────────────────────────────

#[test]
fn test_constructor_stores_the_admin_and_verifying_key() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let vk = verifying_key(&env);
    let client =
        ZkVerifierContractClient::new(&env, &env.register(ZkVerifierContract, (&admin, &vk)));

    assert_eq!(client.admin(), admin);
    assert_eq!(client.verifying_key(), vk);
    assert_eq!(client.pending_admin(), None);
    // No address may consume proofs until the admin allows it.
    assert!(!client.is_consumer(&admin));
}

#[test]
#[should_panic(expected = "Error(Contract, #2)")]
fn test_constructor_rejects_a_key_with_the_wrong_ic_length() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let mut vk = verifying_key(&env);
    vk.ic.pop_back();
    env.register(ZkVerifierContract, (&admin, &vk));
}

#[test]
fn test_set_verifying_key_rotates_the_circuit() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    assert!(h.client.verify_proof(&proof, &inputs));

    // A different alpha: proofs from the old circuit stop verifying.
    let mut vk = h.client.verifying_key();
    vk.alpha = vk.ic.get_unchecked(1);
    h.client.set_verifying_key(&vk);
    // Read straight after the call: the event buffer holds only the latest
    // invocation.
    assert_eq!(
        h.env.events().all(),
        std::vec![VerifyingKeySet {
            circuit_id: DEFAULT_CIRCUIT,
            vk_hash: hash_of(&h.env, &vk),
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert_eq!(h.client.verifying_key(), vk);
    assert!(!h.client.verify_proof(&proof, &inputs));
}

#[test]
fn test_set_verifying_key_rejects_the_wrong_ic_length() {
    let h = setup();
    let mut vk = h.client.verifying_key();
    vk.ic.pop_back();
    assert_eq!(
        h.client.try_set_verifying_key(&vk),
        Err(Ok(VerifierError::InvalidVerifyingKey.into()))
    );
}

#[test]
fn test_admin_calls_require_the_admin() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = verifying_key(&env);
    let contract_id = env.register(ZkVerifierContract, (&admin, &vk));
    let client = ZkVerifierContractClient::new(&env, &contract_id);

    // No auth is mocked, so every admin entry point must fail.
    let someone = Address::generate(&env);
    assert!(client.try_set_consumer(&someone, &true).is_err());
    assert!(client.try_set_verifying_key(&vk).is_err());
    assert!(client.try_set_circuit_key(&circuit(&env), &vk).is_err());
    assert!(client.try_remove_circuit_key(&circuit(&env)).is_err());
    assert!(client
        .try_set_consumer_circuit(&someone, &DEFAULT_CIRCUIT)
        .is_err());
    assert!(client.try_propose_admin(&someone).is_err());
}

#[test]
fn test_set_consumer_publishes_an_event() {
    let h = setup();
    let other = Address::generate(&h.env);
    h.client.set_consumer(&other, &true);
    assert_eq!(
        h.env.events().all(),
        std::vec![ConsumerSet {
            consumer: other,
            allowed: true
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
}

#[test]
fn test_two_step_admin_handover() {
    let h = setup();
    let next = Address::generate(&h.env);

    h.client.propose_admin(&next);
    assert_eq!(
        h.env.events().all(),
        std::vec![AdminTransferProposed {
            current: h.admin.clone(),
            proposed_admin: next.clone()
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert_eq!(h.client.pending_admin(), Some(next.clone()));

    h.client.accept_admin();
    assert_eq!(
        h.env.events().all(),
        std::vec![AdminTransferred {
            previous: h.admin.clone(),
            new_admin: next.clone()
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert_eq!(h.client.admin(), next);
    assert_eq!(h.client.pending_admin(), None);
}

#[test]
fn test_cancelled_handover_cannot_be_accepted() {
    let h = setup();
    let next = Address::generate(&h.env);
    h.client.propose_admin(&next);
    h.client.cancel_admin_transfer();
    assert_eq!(
        h.env.events().all(),
        std::vec![AdminTransferCancelled {
            cancelled_proposed_admin: next
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert_eq!(
        h.client.try_accept_admin(),
        Err(Ok(VerifierError::NoPendingAdminTransfer.into()))
    );
    assert_eq!(
        h.client.try_cancel_admin_transfer(),
        Err(Ok(VerifierError::NoPendingAdminTransfer.into()))
    );
}

// ─── Keys by circuit id (#364) ──────────────────────────────────────────────

fn hash_of(env: &Env, vk: &VerifyingKey) -> BytesN<32> {
    env.crypto().sha256(&vk.clone().to_xdr(env)).into()
}

/// A well-formed key that the test prover's proofs do not verify against.
fn other_key(env: &Env) -> VerifyingKey {
    let mut vk = verifying_key(env);
    vk.alpha = vk.ic.get_unchecked(1);
    vk
}

fn circuit(env: &Env) -> Symbol {
    Symbol::new(env, "kyc_us_v1")
}

#[test]
fn test_constructor_stores_the_default_circuit_and_emits_an_event() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let vk = verifying_key(&env);
    let contract_id = env.register(ZkVerifierContract, (&admin, &vk));

    assert_eq!(
        env.events().all(),
        std::vec![VerifyingKeySet {
            circuit_id: DEFAULT_CIRCUIT,
            vk_hash: hash_of(&env, &vk),
        }
        .to_xdr(&env, &contract_id)]
    );
    let client = ZkVerifierContractClient::new(&env, &contract_id);
    assert_eq!(client.circuit_key(&DEFAULT_CIRCUIT), Some(vk));
}

#[test]
fn test_register_and_rotate_a_circuit_key() {
    let h = setup();
    let id = circuit(&h.env);
    let (proof, inputs) = h.claim(1, 1);
    assert_eq!(h.client.circuit_key(&id), None);

    let vk = verifying_key(&h.env);
    h.client.set_circuit_key(&id, &vk);
    assert_eq!(
        h.env.events().all(),
        std::vec![VerifyingKeySet {
            circuit_id: id.clone(),
            vk_hash: hash_of(&h.env, &vk),
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert!(h.client.verify_proof_for(&id, &proof, &inputs));

    h.client.set_circuit_key(&id, &other_key(&h.env));
    assert_eq!(h.client.circuit_key(&id), Some(other_key(&h.env)));
    assert!(!h.client.verify_proof_for(&id, &proof, &inputs));
    // Rotating one circuit leaves the others alone.
    assert!(h.client.verify_proof(&proof, &inputs));
}

#[test]
fn test_set_circuit_key_rejects_the_wrong_ic_length() {
    let h = setup();
    let mut vk = verifying_key(&h.env);
    vk.ic.pop_back();
    assert_eq!(
        h.client.try_set_circuit_key(&circuit(&h.env), &vk),
        Err(Ok(VerifierError::InvalidVerifyingKey.into()))
    );
}

#[test]
fn test_an_unknown_circuit_is_rejected() {
    let h = setup();
    let id = circuit(&h.env);
    let (proof, inputs) = h.claim(1, 1);
    let unknown = Err(Ok(VerifierError::UnknownCircuit.into()));

    assert_eq!(
        h.client.try_verify_proof_for(&id, &proof, &inputs),
        Err(Ok(VerifierError::UnknownCircuit.into()))
    );
    assert_eq!(h.client.try_remove_circuit_key(&id), unknown);
    assert_eq!(h.client.try_set_consumer_circuit(&h.consumer, &id), unknown);
}

#[test]
fn test_consume_uses_the_consumers_assigned_circuit() {
    let h = setup();
    let id = circuit(&h.env);
    let (proof, inputs) = h.claim(1, 2);
    h.client.set_circuit_key(&id, &other_key(&h.env));
    h.client.set_consumer_circuit(&h.consumer, &id);
    assert_eq!(
        h.env.events().all(),
        std::vec![ConsumerCircuitSet {
            consumer: h.consumer.clone(),
            circuit_id: id.clone(),
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert_eq!(h.client.consumer_circuit(&h.consumer), id);

    // The proof is good for the default circuit, not for the assigned one.
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::InvalidProof.into()))
    );

    h.client.set_circuit_key(&id, &verifying_key(&h.env));
    assert_eq!(h.consume(&proof, &inputs), (2, NOW + 100));
}

#[test]
fn test_assigning_the_default_circuit_clears_the_assignment() {
    let h = setup();
    let id = circuit(&h.env);
    h.client.set_circuit_key(&id, &other_key(&h.env));
    h.client.set_consumer_circuit(&h.consumer, &id);
    h.client.set_consumer_circuit(&h.consumer, &DEFAULT_CIRCUIT);

    assert_eq!(h.client.consumer_circuit(&h.consumer), DEFAULT_CIRCUIT);
    let (proof, inputs) = h.claim(1, 2);
    assert_eq!(h.consume(&proof, &inputs), (2, NOW + 100));
}

#[test]
fn test_removing_a_circuit_refuses_its_consumers() {
    let h = setup();
    let id = circuit(&h.env);
    h.client.set_circuit_key(&id, &verifying_key(&h.env));
    h.client.set_consumer_circuit(&h.consumer, &id);

    h.client.remove_circuit_key(&id);
    assert_eq!(
        h.env.events().all(),
        std::vec![CircuitKeyRemoved {
            circuit_id: id.clone()
        }
        .to_xdr(&h.env, &h.contract_id)]
    );
    assert_eq!(h.client.circuit_key(&id), None);

    // No fallback to the default circuit.
    let (proof, inputs) = h.claim(1, 1);
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::UnknownCircuit.into()))
    );
}

#[test]
fn test_the_default_circuit_cannot_be_removed() {
    let h = setup();
    assert_eq!(
        h.client.try_remove_circuit_key(&DEFAULT_CIRCUIT),
        Err(Ok(VerifierError::DefaultCircuitRequired.into()))
    );
}

#[test]
fn test_rotation_does_not_free_a_spent_nullifier() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    h.consume(&proof, &inputs);
    h.client.set_verifying_key(&verifying_key(&h.env));
    assert_eq!(
        h.client
            .try_verify_and_consume(&h.consumer, &h.subject, &proof, &inputs),
        Err(Ok(VerifierError::NullifierAlreadyUsed.into()))
    );
}
