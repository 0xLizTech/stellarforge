#![cfg(test)]

//! ZK proofs in the compliance contract (#368): `submit_zk_proof`,
//! `is_compliant_zk`, the cached status and its expiry.
//!
//! Proofs are checked by a real `zk-verifier` contract registered alongside
//! the compliance contract, using that crate's self-consistent test key.

use soroban_sdk::{
    testutils::{storage::Persistent as _, Address as _, Events, Ledger, MockAuth, MockAuthInvoke},
    Address, BytesN, Env, Event, IntoVal, Vec,
};

use compliance::{
    ComplianceContract, ComplianceContractClient, ComplianceError, DataKey, KycRecord, ZkRecord,
    ZkRevoked, ZkVerified, ZkVerifierSet, MAX_LEVEL,
};
use stellarforge_common::storage::DAY_IN_LEDGERS;
use zk_verifier::{
    testutils::{prove, public_inputs, verifying_key},
    ProofConsumed, VerifierError, ZkVerifierContract, ZkVerifierContractClient,
};

const NOW: u32 = 1_000;

struct Harness<'a> {
    env: Env,
    admin: Address,
    subject: Address,
    compliance_id: Address,
    verifier_id: Address,
    client: ComplianceContractClient<'a>,
    verifier: ZkVerifierContractClient<'a>,
}

/// Compliance and verifier deployed and wired together.
fn setup<'a>() -> Harness<'a> {
    let h = setup_unwired();
    h.client.set_zk_verifier(&h.verifier_id);
    h.verifier.set_consumer(&h.compliance_id, &true);
    h
}

fn setup_unwired<'a>() -> Harness<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = NOW);

    let admin = Address::generate(&env);
    let subject = Address::generate(&env);

    let compliance_id = env.register(ComplianceContract, (&admin,));
    let vk = verifying_key(&env);
    let verifier_id = env.register(ZkVerifierContract, (&admin, &vk));

    Harness {
        client: ComplianceContractClient::new(&env, &compliance_id),
        verifier: ZkVerifierContractClient::new(&env, &verifier_id),
        env,
        admin,
        subject,
        compliance_id,
        verifier_id,
    }
}

impl Harness<'_> {
    fn claim(&self, nullifier: u32, level: u32) -> (BytesN<256>, Vec<BytesN<32>>) {
        self.claim_for(&self.subject, nullifier, level, NOW - 10, NOW + 100)
    }

    fn claim_for(
        &self,
        subject: &Address,
        nullifier: u32,
        level: u32,
        start: u32,
        end: u32,
    ) -> (BytesN<256>, Vec<BytesN<32>>) {
        let inputs = public_inputs(&self.env, nullifier, level, start, end, subject);
        (prove(&self.env, &inputs), inputs)
    }

    fn submit(&self, nullifier: u32, level: u32) {
        let (proof, inputs) = self.claim(nullifier, level);
        self.client.submit_zk_proof(&self.subject, &proof, &inputs);
    }

    fn at(&self, sequence: u32) {
        self.env.ledger().with_mut(|l| l.sequence_number = sequence);
    }
}

fn kyc(env: &Env, level: u32) -> KycRecord {
    KycRecord {
        jurisdiction: soroban_sdk::String::from_str(env, "US"),
        level,
        expires_at: 0,
    }
}

// ─── The happy path ─────────────────────────────────────────────────────────

#[test]
fn test_verified_holder_is_compliant() {
    let h = setup();
    assert!(!h.client.is_compliant_zk(&h.subject, &1));

    h.submit(1, 2);

    assert!(h.client.is_compliant_zk(&h.subject, &1));
    assert!(h.client.is_compliant_zk(&h.subject, &2));
    // The proof established level 2, so level 3 is not met.
    assert!(!h.client.is_compliant_zk(&h.subject, &3));
}

#[test]
fn test_zk_status_satisfies_is_compliant_and_screen() {
    // What rwa-asset binds to is `screen`, so this is what lets a verified
    // holder transfer without a KYC record.
    let h = setup();
    assert!(h.client.get_kyc(&h.subject).is_none());
    assert!(!h.client.screen(&h.subject, &2));

    h.submit(1, 2);

    assert!(h.client.is_compliant(&h.subject, &2));
    assert!(h.client.screen(&h.subject, &2));
    assert!(!h.client.screen(&h.subject, &3));
    // It is a distinct route: there is still no KYC record.
    assert!(h.client.get_kyc(&h.subject).is_none());
}

#[test]
fn test_submit_caches_level_and_expiry() {
    let h = setup();
    h.submit(1, 2);
    assert_eq!(
        h.client.get_zk_status(&h.subject),
        Some(ZkRecord {
            level: 2,
            expires_ledger: NOW + 100
        })
    );
}

#[test]
fn test_submit_publishes_both_events() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    h.client.submit_zk_proof(&h.subject, &proof, &inputs);

    assert_eq!(
        h.env.events().all(),
        std::vec![
            ProofConsumed {
                nullifier: inputs.get_unchecked(0),
                consumer: h.compliance_id.clone(),
                level: 2,
                expires_ledger: NOW + 100,
            }
            .to_xdr(&h.env, &h.verifier_id),
            ZkVerified {
                subject: h.subject.clone(),
                level: 2,
                expires_ledger: NOW + 100,
            }
            .to_xdr(&h.env, &h.compliance_id),
        ]
    );
}

// ─── Cached status and expiry ───────────────────────────────────────────────

#[test]
fn test_cached_status_holds_through_its_last_ledger_then_lapses() {
    let h = setup();
    h.submit(1, 2);

    h.at(NOW + 100);
    assert!(h.client.is_compliant_zk(&h.subject, &2), "last ledger");
    assert!(h.client.screen(&h.subject, &2));

    h.at(NOW + 101);
    assert!(!h.client.is_compliant_zk(&h.subject, &2), "one past");
    assert!(!h.client.screen(&h.subject, &2));
}

#[test]
fn test_lapsed_status_can_be_renewed_with_a_fresh_proof() {
    let h = setup();
    h.submit(1, 2);
    h.at(NOW + 500);
    assert!(!h.client.is_compliant_zk(&h.subject, &2));

    let (proof, inputs) = h.claim_for(&h.subject, 2, 2, NOW + 400, NOW + 900);
    h.client.submit_zk_proof(&h.subject, &proof, &inputs);
    assert!(h.client.is_compliant_zk(&h.subject, &2));
}

#[test]
fn test_cached_entry_stays_readable_through_its_expiry() {
    let h = setup();
    h.submit(1, 2);
    let key = DataKey::ZkStatus(h.subject.clone());
    let ttl = h.env.as_contract(&h.compliance_id, || {
        h.env.storage().persistent().get_ttl(&key)
    });
    assert!(ttl >= 100 + DAY_IN_LEDGERS, "zk status ttl {ttl} too short");
}

#[test]
fn test_zk_status_lapsing_leaves_a_kyc_record_intact() {
    let h = setup();
    h.client.set_kyc(&h.subject, &kyc(&h.env, 2));
    h.submit(1, 3);
    assert!(h.client.screen(&h.subject, &3), "via proof");

    h.at(NOW + 101);
    assert!(h.client.screen(&h.subject, &2), "record still holds");
    assert!(!h.client.screen(&h.subject, &3), "proof level lapsed");
}

// ─── Rejections ─────────────────────────────────────────────────────────────

#[test]
fn test_reusing_a_proof_fails() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    h.client.submit_zk_proof(&h.subject, &proof, &inputs);

    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(VerifierError::NullifierAlreadyUsed.into()))
    );
}

#[test]
fn test_reuse_fails_even_after_the_status_is_revoked() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    h.client.submit_zk_proof(&h.subject, &proof, &inputs);
    h.client.revoke_zk(&h.subject);

    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(VerifierError::NullifierAlreadyUsed.into()))
    );
    assert!(!h.client.is_compliant_zk(&h.subject, &1));
}

#[test]
fn test_expired_proof_is_rejected() {
    let h = setup();
    let (proof, inputs) = h.claim_for(&h.subject, 1, 2, NOW - 50, NOW - 1);
    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(VerifierError::ProofExpired.into()))
    );
    assert!(h.client.get_zk_status(&h.subject).is_none());
}

#[test]
fn test_tampered_proof_is_rejected_and_caches_nothing() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 1);
    // Claim level 3 on a proof made for level 1.
    let mut tampered = inputs.clone();
    let mut level = [0u8; 32];
    level[31] = 3;
    tampered.set(1, BytesN::from_array(&h.env, &level));

    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &tampered),
        Err(Ok(VerifierError::InvalidProof.into()))
    );
    assert!(h.client.get_zk_status(&h.subject).is_none());
    assert!(!h.client.is_compliant_zk(&h.subject, &1));
}

#[test]
fn test_proof_bound_to_another_address_is_rejected() {
    let h = setup();
    let victim = Address::generate(&h.env);
    let (proof, inputs) = h.claim_for(&victim, 1, 2, NOW - 10, NOW + 100);

    // The thief signs for their own address but presents the victim's proof.
    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(VerifierError::SubjectMismatch.into()))
    );
    assert!(!h.client.is_compliant_zk(&h.subject, &1));
    assert!(!h.verifier.is_nullifier_used(&inputs.get_unchecked(0)));
}

#[test]
fn test_submit_requires_the_subjects_authorization() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    h.client.submit_zk_proof(&h.subject, &proof, &inputs);

    assert!(
        h.env.auths().iter().any(|(addr, _)| *addr == h.subject),
        "submit_zk_proof did not require the subject's auth"
    );
}

#[test]
fn test_submit_without_the_subjects_signature_fails() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);
    let outsider = Address::generate(&h.env);

    // Only an unrelated account signs.
    h.env.mock_auths(&[MockAuth {
        address: &outsider,
        invoke: &MockAuthInvoke {
            contract: &h.compliance_id,
            fn_name: "submit_zk_proof",
            args: (&h.subject, &proof, &inputs).into_val(&h.env),
            sub_invokes: &[],
        },
    }]);
    assert!(h
        .client
        .try_submit_zk_proof(&h.subject, &proof, &inputs)
        .is_err());
    assert!(!h.verifier.is_nullifier_used(&inputs.get_unchecked(0)));
}

/// `mock_all_auths` would hide a missing authorization in the nested call, so
/// this authorizes the subject alone. The verifier also requires the
/// consumer's auth, which `compliance` satisfies as the direct invoker; if that
/// were not so, this would fail where a real transaction would.
#[test]
fn test_submit_succeeds_with_only_the_subjects_signature() {
    let h = setup();
    let (proof, inputs) = h.claim(1, 2);

    h.env.mock_auths(&[MockAuth {
        address: &h.subject,
        invoke: &MockAuthInvoke {
            contract: &h.compliance_id,
            fn_name: "submit_zk_proof",
            args: (&h.subject, &proof, &inputs).into_val(&h.env),
            sub_invokes: &[],
        },
    }]);
    h.client.submit_zk_proof(&h.subject, &proof, &inputs);

    assert!(h.client.is_compliant_zk(&h.subject, &2));
}

#[test]
fn test_submit_fails_if_the_verifier_is_not_set() {
    let h = setup_unwired();
    let (proof, inputs) = h.claim(1, 2);
    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(ComplianceError::ZkVerifierNotSet.into()))
    );
}

#[test]
fn test_submit_fails_if_compliance_is_not_an_allowed_consumer() {
    let h = setup_unwired();
    h.client.set_zk_verifier(&h.verifier_id);
    // Never added as a consumer on the verifier.
    let (proof, inputs) = h.claim(1, 2);
    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(VerifierError::UnauthorizedConsumer.into()))
    );
}

#[test]
fn test_level_above_the_scale_is_rejected() {
    let h = setup();
    let (proof, inputs) = h.claim(1, MAX_LEVEL + 1);
    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(ComplianceError::InvalidZkLevel.into()))
    );
    assert!(h.client.get_zk_status(&h.subject).is_none());
}

// ─── Pause, revocation, configuration ───────────────────────────────────────

#[test]
fn test_pause_blocks_new_proofs_but_not_screening() {
    let h = setup();
    h.submit(1, 2);
    h.client.set_paused(&true);

    let (proof, inputs) = h.claim(2, 2);
    assert_eq!(
        h.client.try_submit_zk_proof(&h.subject, &proof, &inputs),
        Err(Ok(ComplianceError::ContractPaused.into()))
    );
    // Already-valid status keeps working, matching the KYC route.
    assert!(h.client.is_compliant_zk(&h.subject, &2));
    assert!(h.client.screen(&h.subject, &2));
}

#[test]
fn test_revoke_zk_removes_the_status_and_publishes() {
    let h = setup();
    h.submit(1, 2);

    h.client.revoke_zk(&h.subject);

    assert_eq!(
        h.env.events().all(),
        std::vec![ZkRevoked {
            subject: h.subject.clone()
        }
        .to_xdr(&h.env, &h.compliance_id)]
    );
    assert!(h.client.get_zk_status(&h.subject).is_none());
    assert!(!h.client.screen(&h.subject, &1));
}

#[test]
fn test_revoking_an_unknown_zk_subject_emits_nothing() {
    let h = setup();
    h.client.revoke_zk(&h.subject);
    assert!(h.env.events().all().events().is_empty());
}

#[test]
fn test_revoke_zk_requires_the_admin() {
    let h = setup();
    h.submit(1, 2);
    h.env.mock_auths(&[]);
    assert!(h.client.try_revoke_zk(&h.subject).is_err());
    h.env.mock_all_auths();
    assert!(h.client.is_compliant_zk(&h.subject, &2));
}

#[test]
fn test_revoking_kyc_does_not_revoke_a_proof_backed_status() {
    // The two routes are independent; `revoke_zk` is the admin's lever for the
    // proof route.
    let h = setup();
    h.client.set_kyc(&h.subject, &kyc(&h.env, 2));
    h.submit(1, 2);
    h.client.revoke_kyc(&h.subject);
    assert!(h.client.screen(&h.subject, &2));
    h.client.revoke_zk(&h.subject);
    assert!(!h.client.screen(&h.subject, &2));
}

#[test]
fn test_set_zk_verifier_is_admin_only_and_publishes() {
    let h = setup_unwired();
    assert_eq!(h.client.zk_verifier(), None);

    h.env.mock_auths(&[]);
    assert!(h.client.try_set_zk_verifier(&h.verifier_id).is_err());
    h.env.mock_all_auths();

    h.client.set_zk_verifier(&h.verifier_id);
    assert_eq!(
        h.env.events().all(),
        std::vec![ZkVerifierSet {
            verifier: h.verifier_id.clone()
        }
        .to_xdr(&h.env, &h.compliance_id)]
    );
    assert_eq!(h.client.zk_verifier(), Some(h.verifier_id.clone()));
    let _ = &h.admin;
}
