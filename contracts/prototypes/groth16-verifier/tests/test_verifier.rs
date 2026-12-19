//! The verifier against known snarkjs proofs (see `tools/zk-fixtures`).

use groth16_verifier_prototype::{
    Error, Groth16Verifier, Groth16VerifierClient, Proof, VerifyingKey,
};
use soroban_sdk::{Bytes, BytesN, Env, Vec};

mod level_check {
    include!("fixtures/level_check.rs");
}
mod square {
    include!("fixtures/square.rs");
}

fn bytes<const N: usize>(env: &Env, hex: &str) -> BytesN<N> {
    let mut out = [0u8; N];
    assert_eq!(hex.len(), N * 2);
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    BytesN::from_array(env, &out)
}

fn words<const N: usize>(env: &Env, values: &[&str]) -> Vec<BytesN<N>> {
    let mut out = Vec::new(env);
    for value in values {
        out.push_back(bytes(env, value));
    }
    out
}

macro_rules! fixture {
    ($env:expr, $m:ident) => {
        (
            VerifyingKey {
                alpha: bytes($env, $m::ALPHA),
                beta: bytes($env, $m::BETA),
                gamma: bytes($env, $m::GAMMA),
                delta: bytes($env, $m::DELTA),
                ic: words($env, &$m::IC),
            },
            Proof {
                a: bytes($env, $m::A),
                b: bytes($env, $m::B),
                c: bytes($env, $m::C),
            },
            words::<32>($env, &$m::PUBLIC),
        )
    };
}

fn client(env: &Env, key: VerifyingKey) -> Groth16VerifierClient<'_> {
    Groth16VerifierClient::new(env, &env.register(Groth16Verifier, (key,)))
}

#[test]
fn verifies_known_proofs() {
    let env = Env::default();
    let (key, proof, inputs) = fixture!(&env, level_check);
    assert_eq!(inputs.len(), 5);
    assert!(client(&env, key).verify(&proof, &inputs));

    let (key, proof, inputs) = fixture!(&env, square);
    assert_eq!(inputs.len(), 1);
    assert!(client(&env, key).verify(&proof, &inputs));
}

#[test]
fn rejects_each_changed_public_input() {
    let env = Env::default();
    let (key, proof, inputs) = fixture!(&env, level_check);
    let client = client(&env, key);
    for i in 0..inputs.len() {
        let mut word = inputs.get_unchecked(i).to_array();
        word[31] ^= 1;
        let mut changed = inputs.clone();
        changed.set(i, BytesN::from_array(&env, &word));
        assert!(!client.verify(&proof, &changed), "input {i}");
    }
}

#[test]
fn rejects_substituted_proof_points() {
    let env = Env::default();
    let (key, proof, inputs) = fixture!(&env, level_check);
    let client = client(&env, key);
    let swapped = Proof {
        a: proof.c.clone(),
        b: proof.b.clone(),
        c: proof.a.clone(),
    };
    assert!(!client.verify(&swapped, &inputs));
}

#[test]
fn rejects_a_proof_under_another_setup() {
    let env = Env::default();
    let (mut key, proof, inputs) = fixture!(&env, level_check);
    key.delta = key.gamma.clone();
    assert!(!client(&env, key).verify(&proof, &inputs));
}

#[test]
fn refuses_wrong_input_count() {
    let env = Env::default();
    let (key, proof, mut inputs) = fixture!(&env, level_check);
    let client = client(&env, key);
    inputs.pop_back();
    assert_eq!(
        client.try_verify(&proof, &inputs),
        Err(Ok(Error::WrongInputCount))
    );
}

#[test]
fn refuses_input_outside_the_field() {
    let env = Env::default();
    let (key, proof, mut inputs) = fixture!(&env, level_check);
    inputs.set(0, BytesN::from_array(&env, &[0xff; 32]));
    assert_eq!(
        client(&env, key).try_verify(&proof, &inputs),
        Err(Ok(Error::InputNotInField))
    );
}

#[test]
fn aborts_on_a_point_off_the_curve() {
    let env = Env::default();
    let (key, mut proof, inputs) = fixture!(&env, level_check);
    let mut a = proof.a.to_array();
    a[63] ^= 1;
    proof.a = BytesN::from_array(&env, &a);
    assert!(client(&env, key).try_verify(&proof, &inputs).is_err());
}

/// Measures the compiled contract, so that VM instructions are counted too.
///
/// Build first with `cargo build --release --target wasm32v1-none -p
/// groth16-verifier-prototype`, then run with `-- --ignored --nocapture`.
#[test]
#[ignore = "needs the release wasm"]
fn measure_wasm() {
    let target = std::env::var("CARGO_TARGET_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target").into());
    let path = format!("{target}/wasm32v1-none/release/groth16_verifier_prototype.wasm");
    let wasm = std::fs::read(path).expect("build the release wasm first");
    println!("wasm bytes: {}", wasm.len());
    for name in ["square", "level_check"] {
        let env = Env::default();
        let (key, proof, inputs) = match name {
            "square" => fixture!(&env, square),
            _ => fixture!(&env, level_check),
        };
        let code = Bytes::from_slice(&env, &wasm);
        let id = env.register(wasm.as_slice(), (key,));
        assert!(Groth16VerifierClient::new(&env, &id).verify(&proof, &inputs));
        let used = env.cost_estimate().resources();
        println!(
            "{name}: inputs={} instructions={} memory_bytes={} code={}",
            inputs.len(),
            used.instructions,
            used.mem_bytes,
            code.len()
        );
    }
}
