//! Prototype Groth16 verifier over BN254 using the Soroban host functions.
//!
//! Research code for ADR-012. It is not audited, is not part of a release and
//! must not guard real value. Limits are listed in
//! `docs/zk/verifier-prototypes.md`.
//!
//! Points are encoded as the host expects: G1 is `X || Y`, G2 is
//! `X.c1 || X.c0 || Y.c1 || Y.c0`, all big-endian.
#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype,
    crypto::bn254::{Bn254Fr, Bn254G1Affine, Bn254G2Affine},
    symbol_short, vec, Bytes, BytesN, Env, Symbol, Vec, U256,
};

const KEY: Symbol = symbol_short!("vk");

/// Order of the BN254 scalar field, big-endian.
const SCALAR_MODULUS: [u8; 32] = [
    0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58, 0x5d,
    0x28, 0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00, 0x00, 0x01,
];

/// Verifying key produced by a circuit's trusted setup.
#[contracttype]
#[derive(Clone)]
pub struct VerifyingKey {
    /// G1 element alpha.
    pub alpha: BytesN<64>,
    /// G2 element beta.
    pub beta: BytesN<128>,
    /// G2 element gamma.
    pub gamma: BytesN<128>,
    /// G2 element delta.
    pub delta: BytesN<128>,
    /// One constant point followed by one point per public input.
    pub ic: Vec<BytesN<64>>,
}

/// A Groth16 proof.
#[contracttype]
#[derive(Clone)]
pub struct Proof {
    /// G1 element A.
    pub a: BytesN<64>,
    /// G2 element B.
    pub b: BytesN<128>,
    /// G1 element C.
    pub c: BytesN<64>,
}

/// Why a verification request was refused before the pairing check.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    /// The number of public inputs does not match the verifying key.
    WrongInputCount = 1,
    /// A public input is not below the scalar field order.
    InputNotInField = 2,
}

/// Stateless verifier for one circuit.
#[contract]
pub struct Groth16Verifier;

#[contractimpl]
impl Groth16Verifier {
    /// Fixes the verifying key for the life of the contract.
    pub fn __constructor(env: Env, key: VerifyingKey) {
        env.storage().instance().set(&KEY, &key);
    }

    /// Returns whether `proof` is valid for `public_inputs`.
    ///
    /// Points that are not on the curve abort the transaction in the host.
    pub fn verify(env: Env, proof: Proof, public_inputs: Vec<BytesN<32>>) -> Result<bool, Error> {
        let key: VerifyingKey = env
            .storage()
            .instance()
            .get(&KEY)
            .expect("the constructor stores the key");
        if public_inputs.len().checked_add(1) != Some(key.ic.len()) {
            return Err(Error::WrongInputCount);
        }

        let bn254 = env.crypto().bn254();
        let modulus = U256::from_be_bytes(&env, &Bytes::from_array(&env, &SCALAR_MODULUS));
        let mut points = Vec::new(&env);
        let mut scalars = Vec::new(&env);
        for (input, point) in public_inputs.iter().zip(key.ic.iter().skip(1)) {
            let value = U256::from_be_bytes(&env, input.as_ref());
            // `Bn254Fr` would reduce silently, giving one proof many encodings.
            if value >= modulus {
                return Err(Error::InputNotInField);
            }
            scalars.push_back(Bn254Fr::from_u256(value));
            points.push_back(Bn254G1Affine::from_bytes(point));
        }
        let mut vk_x = Bn254G1Affine::from_bytes(key.ic.get_unchecked(0));
        if !points.is_empty() {
            vk_x = bn254.g1_add(&vk_x, &bn254.g1_msm(points, scalars));
        }

        // e(-A, B) * e(alpha, beta) * e(vk_x, gamma) * e(C, delta) == 1
        let g1 = vec![
            &env,
            -Bn254G1Affine::from_bytes(proof.a),
            Bn254G1Affine::from_bytes(key.alpha),
            vk_x,
            Bn254G1Affine::from_bytes(proof.c),
        ];
        let g2 = vec![
            &env,
            Bn254G2Affine::from_bytes(proof.b),
            Bn254G2Affine::from_bytes(key.beta),
            Bn254G2Affine::from_bytes(key.gamma),
            Bn254G2Affine::from_bytes(key.delta),
        ];
        Ok(bn254.pairing_check(g1, g2))
    }
}
