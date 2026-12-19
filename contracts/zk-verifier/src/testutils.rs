//! Fixtures for testing code that consumes proofs. Compiled only with the
//! `testutils` feature.
//!
//! # This is not a real circuit
//!
//! There is no Groth16 prover in the repository, and the host exposes no G2
//! scalar multiplication, so a genuine trusted-setup key cannot be built in a
//! test. Instead the key below uses the G2 generator for `beta`, `gamma` and
//! `delta`, and known scalars on G1. With every G2 point equal, the pairing
//! equation collapses to a linear relation between the discrete logarithms of
//! `A`, `alpha`, `vk_x` and `C`, which the prover here solves for `C`.
//!
//! That exercises everything this contract does on the host (decoding, the MSM
//! over the public inputs, the pairing, and failure when any input or proof
//! byte changes), but anyone who knows the scalars can forge a proof. It must
//! never be deployed.

use soroban_sdk::{
    crypto::bn254::{Bn254Fr, Bn254G1Affine},
    Address, Bytes, BytesN, Env, Vec, U256,
};

use crate::{VerifyingKey, ZkVerifierContract, NUM_PUBLIC_INPUTS};

/// Discrete log of `alpha` on G1.
const ALPHA: u32 = 7;
/// Discrete logs of the IC points on G1.
const IC: [u32; 6] = [3, 5, 11, 13, 17, 19];
/// Discrete log of the proof's `A` point.
const A_SCALAR: u32 = 1000;

const G1_GENERATOR: [u8; 64] = {
    let mut g = [0u8; 64];
    g[31] = 1;
    g[63] = 2;
    g
};

/// The BN254 G2 generator in host encoding: x imaginary, x real, y imaginary,
/// y real, each 32 bytes big-endian.
const G2_GENERATOR: [u8; 128] = [
    0x19, 0x8e, 0x93, 0x93, 0x92, 0x0d, 0x48, 0x3a, 0x72, 0x60, 0xbf, 0xb7, 0x31, 0xfb, 0x5d, 0x25,
    0xf1, 0xaa, 0x49, 0x33, 0x35, 0xa9, 0xe7, 0x12, 0x97, 0xe4, 0x85, 0xb7, 0xae, 0xf3, 0x12, 0xc2,
    0x18, 0x00, 0xde, 0xef, 0x12, 0x1f, 0x1e, 0x76, 0x42, 0x6a, 0x00, 0x66, 0x5e, 0x5c, 0x44, 0x79,
    0x67, 0x43, 0x22, 0xd4, 0xf7, 0x5e, 0xda, 0xdd, 0x46, 0xde, 0xbd, 0x5c, 0xd9, 0x92, 0xf6, 0xed,
    0x09, 0x06, 0x89, 0xd0, 0x58, 0x5f, 0xf0, 0x75, 0xec, 0x9e, 0x99, 0xad, 0x69, 0x0c, 0x33, 0x95,
    0xbc, 0x4b, 0x31, 0x33, 0x70, 0xb3, 0x8e, 0xf3, 0x55, 0xac, 0xda, 0xdc, 0xd1, 0x22, 0x97, 0x5b,
    0x12, 0xc8, 0x5e, 0xa5, 0xdb, 0x8c, 0x6d, 0xeb, 0x4a, 0xab, 0x71, 0x80, 0x8d, 0xcb, 0x40, 0x8f,
    0xe3, 0xd1, 0xe7, 0x69, 0x0c, 0x43, 0xd3, 0x7b, 0x4c, 0xe6, 0xcc, 0x01, 0x66, 0xfa, 0x7d, 0xaa,
];

fn fr(env: &Env, v: u32) -> Bn254Fr {
    Bn254Fr::from_u256(U256::from_u32(env, v))
}

fn g1_times(env: &Env, scalar: &Bn254Fr) -> Bn254G1Affine {
    let generator = Bn254G1Affine::from_bytes(BytesN::from_array(env, &G1_GENERATOR));
    env.crypto().bn254().g1_mul(&generator, scalar)
}

/// The test verifying key. See the module documentation.
pub fn verifying_key(env: &Env) -> VerifyingKey {
    let g2: BytesN<128> = BytesN::from_array(env, &G2_GENERATOR);
    let mut ic = Vec::new(env);
    for scalar in IC {
        ic.push_back(g1_times(env, &fr(env, scalar)).to_bytes());
    }
    VerifyingKey {
        alpha: g1_times(env, &fr(env, ALPHA)).to_bytes(),
        beta: g2.clone(),
        gamma: g2.clone(),
        delta: g2,
        ic,
    }
}

/// Builds public inputs in the layout the verifier expects.
///
/// `nullifier` is placed in the low bytes of a 32-byte field element, so
/// distinct values give distinct nullifiers.
pub fn public_inputs(
    env: &Env,
    nullifier: u32,
    level: u32,
    window_start: u32,
    window_end: u32,
    subject: &Address,
) -> Vec<BytesN<32>> {
    let word = |v: u32| {
        let mut b = [0u8; 32];
        b[28..].copy_from_slice(&v.to_be_bytes());
        BytesN::from_array(env, &b)
    };
    let binding = ZkVerifierContract::binding_of(env.clone(), subject.clone());
    let mut inputs = Vec::new(env);
    inputs.push_back(word(nullifier));
    inputs.push_back(word(level));
    inputs.push_back(word(window_start));
    inputs.push_back(word(window_end));
    inputs.push_back(binding);
    inputs
}

/// Produces a proof that verifies against [`verifying_key`] for exactly these
/// public inputs.
pub fn prove(env: &Env, inputs: &Vec<BytesN<32>>) -> BytesN<256> {
    assert_eq!(inputs.len(), NUM_PUBLIC_INPUTS);
    let bn = env.crypto().bn254();

    let mut vk_x = fr(env, IC[0]);
    for i in 0..NUM_PUBLIC_INPUTS {
        let term = bn.fr_mul(
            &Bn254Fr::from_bytes(inputs.get_unchecked(i)),
            &fr(env, IC[(i + 1) as usize]),
        );
        vk_x = bn.fr_add(&vk_x, &term);
    }
    // -A + alpha + vk_x + C = 0 in the exponent, so C = A - alpha - vk_x.
    let c = bn.fr_sub(&bn.fr_sub(&fr(env, A_SCALAR), &fr(env, ALPHA)), &vk_x);

    let mut out = Bytes::new(env);
    out.append(&g1_times(env, &fr(env, A_SCALAR)).to_bytes().into());
    out.append(&Bytes::from_array(env, &G2_GENERATOR));
    out.append(&g1_times(env, &c).to_bytes().into());
    BytesN::try_from(out).expect("proof is 256 bytes")
}
