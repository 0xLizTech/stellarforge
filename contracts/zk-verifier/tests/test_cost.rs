#![cfg(test)]

//! Guards the cost of the proof check behind the 100 ms latency target (PRD
//! section 15). Instruction counts are deterministic, unlike wall-clock time;
//! the timings are in `docs/benchmarks/zk-verification-latency.md`.

use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, Env,
};
use zk_verifier::{
    testutils::{prove, public_inputs, verifying_key},
    ZkVerifierContract, ZkVerifierContractClient,
};

/// One four-pair pairing and one five-point MSM cost about 28M instructions.
/// The margin absorbs host cost-model changes but not a second pairing.
const MAX_VERIFY_INSTRUCTIONS: i64 = 35_000_000;

#[test]
fn verify_proof_stays_within_its_instruction_budget() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 1_000);
    let admin = Address::generate(&env);
    let subject = Address::generate(&env);
    let id = env.register(ZkVerifierContract, (&admin, &verifying_key(&env)));
    let client = ZkVerifierContractClient::new(&env, &id);
    let inputs = public_inputs(&env, 1, 2, 990, 1_100, &subject);
    let proof = prove(&env, &inputs);

    assert!(client.verify_proof(&proof, &inputs));

    let used = env.cost_estimate().resources().instructions;
    assert!(
        used <= MAX_VERIFY_INSTRUCTIONS,
        "verify_proof used {used} instructions, budget {MAX_VERIFY_INSTRUCTIONS}"
    );
}
