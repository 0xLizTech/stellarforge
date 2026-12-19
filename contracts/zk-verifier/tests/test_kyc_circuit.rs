#![cfg(test)]

//! A real proof of the KYC circuit, made by `tools/zk-prover`, against the
//! verifier. Every other test uses the forgeable key in `testutils`; this one
//! is what shows the circuit, the prover's encoding and the contract agree.

use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, BytesN, Env, String, Vec,
};
use zk_verifier::{
    VerifyingKey, ZkVerifierContract, ZkVerifierContractClient, MAX_PROOF_WINDOW_LEDGERS,
};

#[path = "fixtures/kyc_proof.rs"]
mod fixture;

fn bytes<const N: usize>(env: &Env, hex: &str) -> BytesN<N> {
    assert_eq!(hex.len(), N * 2);
    let mut out = [0u8; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    BytesN::from_array(env, &out)
}

fn verifying_key(env: &Env) -> VerifyingKey {
    let mut ic = Vec::new(env);
    for point in fixture::IC {
        ic.push_back(bytes(env, point));
    }
    VerifyingKey {
        alpha: bytes(env, fixture::ALPHA),
        beta: bytes(env, fixture::BETA),
        gamma: bytes(env, fixture::GAMMA),
        delta: bytes(env, fixture::DELTA),
        ic,
    }
}

fn public_inputs(env: &Env) -> Vec<BytesN<32>> {
    let mut inputs = Vec::new(env);
    for input in fixture::PUBLIC_INPUTS {
        inputs.push_back(bytes(env, input));
    }
    inputs
}

fn setup<'a>() -> (Env, ZkVerifierContractClient<'a>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger()
        .with_mut(|l| l.sequence_number = fixture::LEDGER);
    let admin = Address::generate(&env);
    let id = env.register(ZkVerifierContract, (&admin, &verifying_key(&env)));
    let client = ZkVerifierContractClient::new(&env, &id);
    let subject = Address::from_string(&String::from_str(&env, fixture::SUBJECT));
    (env, client, subject)
}

#[test]
fn test_a_proof_from_the_prover_verifies_on_chain() {
    let (env, client, _) = setup();
    assert!(client.verify_proof(&bytes(&env, fixture::PROOF), &public_inputs(&env)));
}

#[test]
fn test_a_real_proof_rejects_a_changed_public_input() {
    let (env, client, _) = setup();
    let proof = bytes(&env, fixture::PROOF);
    // Nullifier, level, window end and subject binding. The window start is
    // left alone: changing it moves the proof outside the current ledger.
    for index in [0, 1, 3, 4] {
        let mut inputs = public_inputs(&env);
        let mut word = inputs.get_unchecked(index).to_array();
        word[31] ^= 1;
        inputs.set(index, BytesN::from_array(&env, &word));
        assert!(!client.verify_proof(&proof, &inputs), "input {index}");
    }
}

#[test]
fn test_the_prover_and_contract_agree_on_the_subject_binding() {
    let (env, client, subject) = setup();
    assert_eq!(
        client.binding_of(&subject),
        public_inputs(&env).get_unchecked(4)
    );
}

#[test]
fn test_the_circuit_window_fits_the_verifier_limit() {
    let word = |hex: &str| u32::from_str_radix(&hex[56..], 16).unwrap();
    let start = word(fixture::PUBLIC_INPUTS[2]);
    let end = word(fixture::PUBLIC_INPUTS[3]);
    assert_eq!(end - start, MAX_PROOF_WINDOW_LEDGERS - 1);
}

#[test]
fn test_a_real_proof_is_consumed_once() {
    let (env, client, subject) = setup();
    let consumer = Address::generate(&env);
    client.set_consumer(&consumer, &true);
    let proof = bytes(&env, fixture::PROOF);
    let inputs = public_inputs(&env);

    let (level, _) = client.verify_and_consume(&consumer, &subject, &proof, &inputs);
    assert_eq!(level, 2);
    assert!(client
        .try_verify_and_consume(&consumer, &subject, &proof, &inputs)
        .is_err());
}
