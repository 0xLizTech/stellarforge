#![cfg(test)]

//! A holder verified by a ZK proof, with no KYC record, can transfer (#368).
//!
//! Wires a real `rwa-asset`, `compliance` and `zk-verifier` together, so the
//! screening call the asset makes is the one that consults the proof-backed
//! status.

use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, Bytes, Env, String,
};

use compliance::{ComplianceContract, ComplianceContractClient};
use rwa_asset::{AssetMetadata, RwaAssetContract, RwaAssetContractClient, RwaError};
use zk_verifier::{
    testutils::{prove, public_inputs, verifying_key},
    ZkVerifierContract, ZkVerifierContractClient,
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
