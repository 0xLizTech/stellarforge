#![cfg(test)]

//! A holder verified by a ZK proof, with no KYC record, can transfer (#368).
//!
//! Wires a real `rwa-asset`, `compliance` and `zk-verifier` together, so the
//! screening call the asset makes is the one that consults the proof-backed
//! status.

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    Address, Bytes, BytesN, Env, Event as _, String, Vec,
};

use compliance::{ComplianceContract, ComplianceContractClient, KycRecord};
use rwa_asset::{
    AssetMetadata, ComplianceMode, ComplianceModeSet, RwaAssetContract, RwaAssetContractClient,
    RwaError,
};
use zk_verifier::{
    testutils::{prove, public_inputs, verifying_key},
    VerifyingKey, ZkVerifierContract, ZkVerifierContractClient,
};

const NOW: u32 = 1_000;
const LEVEL_BASIC: u32 = 1;

struct Harness<'a> {
    env: Env,
    asset: RwaAssetContractClient<'a>,
    compliance: ComplianceContractClient<'a>,
    issuer: Address,
}

impl Harness<'_> {
    fn new(min_level: u32) -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().with_mut(|l| l.sequence_number = NOW);
        let admin = Address::generate(&env);

        let compliance_id = env.register(ComplianceContract, (&admin,));
        let compliance = ComplianceContractClient::new(&env, &compliance_id);
        let verifier_id = env.register(ZkVerifierContract, (&admin, &verifying_key(&env)));
        ZkVerifierContractClient::new(&env, &verifier_id).set_consumer(&compliance_id, &true);
        compliance.set_zk_verifier(&verifier_id);

        let asset_id = env.register(RwaAssetContract, (&admin, &metadata(&env)));
        let asset = RwaAssetContractClient::new(&env, &asset_id);
        asset.set_compliance(&Some(compliance_id), &min_level);
        let issuer = Address::generate(&env);
        asset.set_issuer(&issuer, &true);

        Self {
            env,
            asset,
            compliance,
            issuer,
        }
    }

    /// Verifies `subject` at `level` by proof, valid for 100 ledgers.
    fn verify_by_proof(&self, subject: &Address, nullifier: u32, level: u32) {
        let inputs = public_inputs(&self.env, nullifier, level, NOW - 10, NOW + 100, subject);
        let proof = prove(&self.env, &inputs);
        self.compliance.submit_zk_proof(subject, &proof, &inputs);
    }
}

fn metadata(env: &Env) -> AssetMetadata {
    AssetMetadata {
        name: String::from_str(env, "NYC Real Estate Fund I"),
        symbol: String::from_str(env, "REIT-NYC-001"),
        decimals: 7,
        asset_class: String::from_str(env, "real_estate"),
        legal_doc_hash: Bytes::from_array(env, &[1u8; 32]),
        max_supply: 0,
    }
}

#[test]
fn test_holders_verified_by_proof_can_mint_and_transfer() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);

    h.verify_by_proof(&alice, 1, 2);
    h.verify_by_proof(&bob, 2, 1);
    assert!(h.compliance.get_kyc(&alice).is_none(), "no KYC record");

    h.asset.mint(&h.issuer, &alice, &1_000);
    h.asset.transfer(&alice, &bob, &400);

    assert_eq!(h.asset.balance(&alice), 600);
    assert_eq!(h.asset.balance(&bob), 400);
}

#[test]
fn test_unverified_recipient_is_still_rejected() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.verify_by_proof(&alice, 1, 2);
    h.asset.mint(&h.issuer, &alice, &1_000);

    assert_eq!(
        h.asset.try_transfer(&alice, &bob, &400),
        Err(Ok(RwaError::NotCompliant.into()))
    );
}

#[test]
fn test_transfer_stops_once_the_proof_window_closes() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.verify_by_proof(&alice, 1, 2);
    h.verify_by_proof(&bob, 2, 2);
    h.asset.mint(&h.issuer, &alice, &1_000);
    h.asset.transfer(&alice, &bob, &100);

    h.env.ledger().with_mut(|l| l.sequence_number = NOW + 101);
    assert_eq!(
        h.asset.try_transfer(&alice, &bob, &100),
        Err(Ok(RwaError::NotCompliant.into()))
    );
}

#[test]
fn test_revoking_the_proof_status_blocks_transfers() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.verify_by_proof(&alice, 1, 2);
    h.verify_by_proof(&bob, 2, 2);
    h.asset.mint(&h.issuer, &alice, &1_000);

    h.compliance.revoke_zk(&alice);
    assert_eq!(
        h.asset.try_transfer(&alice, &bob, &100),
        Err(Ok(RwaError::NotCompliant.into()))
    );
}

// ─── Compliance mode (#369) ──────────────────────────────────────────────────

fn verify_by_record(h: &Harness, subject: &Address) {
    h.compliance.set_kyc(
        subject,
        &KycRecord {
            jurisdiction: String::from_str(&h.env, "US"),
            level: LEVEL_BASIC,
            expires_at: 0,
        },
    );
}

#[test]
fn test_compliance_mode_defaults_to_plain() {
    let h = Harness::new(LEVEL_BASIC);
    assert_eq!(h.asset.compliance_mode(), ComplianceMode::Plain);
}

#[test]
fn test_set_compliance_mode_emits_an_event_and_is_readable() {
    let h = Harness::new(LEVEL_BASIC);
    h.asset.set_compliance_mode(&ComplianceMode::Zk);
    assert_eq!(
        h.env.events().all(),
        [ComplianceModeSet {
            mode: ComplianceMode::Zk
        }
        .to_xdr(&h.env, &h.asset.address)]
    );
    assert_eq!(h.asset.compliance_mode(), ComplianceMode::Zk);
}

#[test]
fn test_plain_mode_accepts_a_kyc_record() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    verify_by_record(&h, &alice);
    h.asset.mint(&h.issuer, &alice, &1_000);
    assert_eq!(h.asset.balance(&alice), 1_000);
}

#[test]
fn test_zk_mode_rejects_a_holder_with_only_a_kyc_record() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    verify_by_record(&h, &alice);
    h.asset.set_compliance_mode(&ComplianceMode::Zk);
    assert_eq!(
        h.asset.try_mint(&h.issuer, &alice, &1_000),
        Err(Ok(RwaError::NotCompliant.into()))
    );
}

#[test]
fn test_zk_mode_screens_both_parties_by_proof() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    let bob = Address::generate(&h.env);
    h.asset.set_compliance_mode(&ComplianceMode::Zk);
    h.verify_by_proof(&alice, 1, 1);
    h.asset.mint(&h.issuer, &alice, &1_000);

    verify_by_record(&h, &bob);
    assert_eq!(
        h.asset.try_transfer(&alice, &bob, &100),
        Err(Ok(RwaError::NotCompliant.into()))
    );

    h.verify_by_proof(&bob, 2, 1);
    h.asset.transfer(&alice, &bob, &100);
    assert_eq!(h.asset.balance(&bob), 100);
}

#[test]
fn test_zk_mode_enforces_the_minimum_level() {
    let h = Harness::new(2);
    let alice = Address::generate(&h.env);
    h.asset.set_compliance_mode(&ComplianceMode::Zk);
    h.verify_by_proof(&alice, 1, 1);
    assert_eq!(
        h.asset.try_mint(&h.issuer, &alice, &1_000),
        Err(Ok(RwaError::NotCompliant.into()))
    );
}

#[test]
fn test_switching_back_to_plain_restores_record_screening() {
    let h = Harness::new(LEVEL_BASIC);
    let alice = Address::generate(&h.env);
    verify_by_record(&h, &alice);
    h.asset.set_compliance_mode(&ComplianceMode::Zk);
    h.asset.set_compliance_mode(&ComplianceMode::Plain);
    h.asset.mint(&h.issuer, &alice, &1_000);
    assert_eq!(h.asset.balance(&alice), 1_000);
}

#[test]
fn test_set_compliance_mode_requires_the_admin() {
    let h = Harness::new(LEVEL_BASIC);
    h.env.set_auths(&[]);
    assert!(h
        .asset
        .try_set_compliance_mode(&ComplianceMode::Zk)
        .is_err());
    assert_eq!(h.asset.compliance_mode(), ComplianceMode::Plain);
}

#[path = "../../zk-verifier/tests/fixtures/kyc_proof.rs"]
mod fixture;

fn bytes<const N: usize>(env: &Env, hex: &str) -> BytesN<N> {
    assert_eq!(hex.len(), N * 2);
    let mut out = [0u8; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    BytesN::from_array(env, &out)
}

/// The whole path with nothing faked but the signatures: a proof from
/// `tools/zk-prover`, the real verifying key, and a ZK-mode asset.
#[test]
fn test_zk_mode_accepts_a_real_proof_from_the_prover() {
    let h = Harness::new(LEVEL_BASIC);
    h.env
        .ledger()
        .with_mut(|l| l.sequence_number = fixture::LEDGER);

    let mut ic = Vec::new(&h.env);
    for point in fixture::IC {
        ic.push_back(bytes(&h.env, point));
    }
    let admin = h.asset.admin();
    let verifier_id = h.env.register(
        ZkVerifierContract,
        (
            &admin,
            &VerifyingKey {
                alpha: bytes(&h.env, fixture::ALPHA),
                beta: bytes(&h.env, fixture::BETA),
                gamma: bytes(&h.env, fixture::GAMMA),
                delta: bytes(&h.env, fixture::DELTA),
                ic,
            },
        ),
    );
    ZkVerifierContractClient::new(&h.env, &verifier_id).set_consumer(&h.compliance.address, &true);
    h.compliance.set_zk_verifier(&verifier_id);
    h.asset.set_compliance_mode(&ComplianceMode::Zk);

    let subject = Address::from_string(&String::from_str(&h.env, fixture::SUBJECT));
    let mut inputs = Vec::new(&h.env);
    for input in fixture::PUBLIC_INPUTS {
        inputs.push_back(bytes(&h.env, input));
    }
    h.compliance
        .submit_zk_proof(&subject, &bytes(&h.env, fixture::PROOF), &inputs);
    h.asset.mint(&h.issuer, &subject, &1_000);
    assert_eq!(h.asset.balance(&subject), 1_000);
}
