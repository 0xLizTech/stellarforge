//! The verifier against known snarkjs proofs (see `tools/zk-fixtures`).

use plonk_verifier_prototype::{Error, PlonkVerifier, PlonkVerifierClient, Proof, VerifyingKey};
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
                power: $m::POWER,
                n_public: $m::N_PUBLIC,
                k1: bytes($env, $m::K1),
                k2: bytes($env, $m::K2),
                omega: bytes($env, $m::OMEGA),
                x2: bytes($env, $m::X2),
                qm: bytes($env, $m::QM),
                ql: bytes($env, $m::QL),
                qr: bytes($env, $m::QR),
                qo: bytes($env, $m::QO),
                qc: bytes($env, $m::QC),
                s1: bytes($env, $m::S1),
                s2: bytes($env, $m::S2),
                s3: bytes($env, $m::S3),
            },
            Proof {
                a: bytes($env, $m::PROOF_A),
                b: bytes($env, $m::PROOF_B),
                c: bytes($env, $m::PROOF_C),
                z: bytes($env, $m::PROOF_Z),
                t1: bytes($env, $m::PROOF_T1),
                t2: bytes($env, $m::PROOF_T2),
                t3: bytes($env, $m::PROOF_T3),
                wxi: bytes($env, $m::PROOF_WXI),
                wxiw: bytes($env, $m::PROOF_WXIW),
                eval_a: bytes($env, $m::EVAL_A),
                eval_b: bytes($env, $m::EVAL_B),
                eval_c: bytes($env, $m::EVAL_C),
                eval_s1: bytes($env, $m::EVAL_S1),
                eval_s2: bytes($env, $m::EVAL_S2),
                eval_zw: bytes($env, $m::EVAL_ZW),
            },
            words::<32>($env, &$m::PUBLIC),
        )
    };
}

fn client(env: &Env, key: VerifyingKey) -> PlonkVerifierClient<'_> {
    PlonkVerifierClient::new(env, &env.register(PlonkVerifier, (key,)))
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
fn rejects_each_substituted_commitment() {
    let env = Env::default();
    let (key, proof, inputs) = fixture!(&env, level_check);
    let other = key.ql.clone();
    let client = client(&env, key);
    let changed = [
        Proof {
            a: other.clone(),
            ..proof.clone()
        },
        Proof {
            b: other.clone(),
            ..proof.clone()
        },
        Proof {
            c: other.clone(),
            ..proof.clone()
        },
        Proof {
            z: other.clone(),
            ..proof.clone()
        },
        Proof {
            t1: other.clone(),
            ..proof.clone()
        },
        Proof {
            t2: other.clone(),
            ..proof.clone()
        },
        Proof {
            t3: other.clone(),
            ..proof.clone()
        },
        Proof {
            wxi: other.clone(),
            ..proof.clone()
        },
        Proof {
            wxiw: other.clone(),
            ..proof.clone()
        },
    ];
    for (i, proof) in changed.iter().enumerate() {
        assert!(!client.verify(proof, &inputs), "commitment {i}");
    }
}

#[test]
fn rejects_each_changed_evaluation() {
    let env = Env::default();
    let (key, proof, inputs) = fixture!(&env, level_check);
    let other = inputs.get_unchecked(0);
    let client = client(&env, key);
    let changed = [
        Proof {
            eval_a: other.clone(),
            ..proof.clone()
        },
        Proof {
            eval_b: other.clone(),
            ..proof.clone()
        },
        Proof {
            eval_c: other.clone(),
            ..proof.clone()
        },
        Proof {
            eval_s1: other.clone(),
            ..proof.clone()
        },
        Proof {
            eval_s2: other.clone(),
            ..proof.clone()
        },
        Proof {
            eval_zw: other.clone(),
            ..proof.clone()
        },
    ];
    for (i, proof) in changed.iter().enumerate() {
        assert!(!client.verify(proof, &inputs), "evaluation {i}");
    }
}

#[test]
fn rejects_a_proof_under_another_setup() {
    let env = Env::default();
    let (mut key, proof, inputs) = fixture!(&env, level_check);
    let (other, _, _) = fixture!(&env, square);
    key.qm = other.ql;
    assert!(!client(&env, key).verify(&proof, &inputs));
}

#[test]
fn refuses_evaluation_outside_the_field() {
    let env = Env::default();
    let (key, mut proof, inputs) = fixture!(&env, level_check);
    proof.eval_zw = BytesN::from_array(&env, &[0xff; 32]);
    assert_eq!(
        client(&env, key).try_verify(&proof, &inputs),
        Err(Ok(Error::InputNotInField))
    );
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
/// plonk-verifier-prototype`, then run with `-- --ignored --nocapture`.
#[test]
#[ignore = "needs the release wasm"]
fn measure_wasm() {
    let target = std::env::var("CARGO_TARGET_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target").into());
    let path = format!("{target}/wasm32v1-none/release/plonk_verifier_prototype.wasm");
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
        assert!(PlonkVerifierClient::new(&env, &id).verify(&proof, &inputs));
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
