//! Prototype PLONK (KZG, BN254) verifier using the Soroban host functions.
//!
//! It accepts proofs from snarkjs 0.7, and follows the steps and transcript of
//! its verifier. Research code for ADR-012: it is not audited, is not part of a
//! release and must not guard real value. Limits are listed in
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

/// The standard G2 generator of BN254.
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

/// Verifying key of one circuit under a universal setup.
#[contracttype]
#[derive(Clone)]
pub struct VerifyingKey {
    /// Base-2 logarithm of the evaluation domain size.
    pub power: u32,
    /// Number of public inputs of the circuit.
    pub n_public: u32,
    /// First coset shift of the permutation argument.
    pub k1: BytesN<32>,
    /// Second coset shift of the permutation argument.
    pub k2: BytesN<32>,
    /// Generator of the evaluation domain.
    pub omega: BytesN<32>,
    /// `tau * G2` from the structured reference string.
    pub x2: BytesN<128>,
    /// Commitment to the multiplication selector.
    pub qm: BytesN<64>,
    /// Commitment to the left selector.
    pub ql: BytesN<64>,
    /// Commitment to the right selector.
    pub qr: BytesN<64>,
    /// Commitment to the output selector.
    pub qo: BytesN<64>,
    /// Commitment to the constant selector.
    pub qc: BytesN<64>,
    /// Commitment to the first permutation polynomial.
    pub s1: BytesN<64>,
    /// Commitment to the second permutation polynomial.
    pub s2: BytesN<64>,
    /// Commitment to the third permutation polynomial.
    pub s3: BytesN<64>,
}

/// A PLONK proof: nine commitments and six evaluations.
#[contracttype]
#[derive(Clone)]
pub struct Proof {
    /// Commitment to the left wire.
    pub a: BytesN<64>,
    /// Commitment to the right wire.
    pub b: BytesN<64>,
    /// Commitment to the output wire.
    pub c: BytesN<64>,
    /// Commitment to the permutation accumulator.
    pub z: BytesN<64>,
    /// Low part of the quotient commitment.
    pub t1: BytesN<64>,
    /// Middle part of the quotient commitment.
    pub t2: BytesN<64>,
    /// High part of the quotient commitment.
    pub t3: BytesN<64>,
    /// Opening proof at the challenge point.
    pub wxi: BytesN<64>,
    /// Opening proof at the shifted challenge point.
    pub wxiw: BytesN<64>,
    /// Left wire at the challenge point.
    pub eval_a: BytesN<32>,
    /// Right wire at the challenge point.
    pub eval_b: BytesN<32>,
    /// Output wire at the challenge point.
    pub eval_c: BytesN<32>,
    /// First permutation polynomial at the challenge point.
    pub eval_s1: BytesN<32>,
    /// Second permutation polynomial at the challenge point.
    pub eval_s2: BytesN<32>,
    /// Accumulator at the shifted challenge point.
    pub eval_zw: BytesN<32>,
}

/// Why a verification request was refused before the pairing check.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    /// The number of public inputs does not match the verifying key.
    WrongInputCount = 1,
    /// A public input or evaluation is not below the scalar field order.
    InputNotInField = 2,
}

/// Fiat-Shamir transcript: Keccak-256 over the concatenated elements.
struct Transcript(Bytes);

impl Transcript {
    fn new(env: &Env) -> Self {
        Transcript(Bytes::new(env))
    }

    fn point(mut self, point: &BytesN<64>) -> Self {
        self.0.extend_from_array(&point.to_array());
        self
    }

    fn scalar(mut self, scalar: &Bn254Fr) -> Self {
        self.0.extend_from_array(&scalar.to_bytes().to_array());
        self
    }

    fn challenge(self) -> Bn254Fr {
        let env = self.0.env();
        let digest: BytesN<32> = env.crypto().keccak256(&self.0).into();
        Bn254Fr::from_bytes(digest)
    }
}

fn field_element(env: &Env, bytes: &BytesN<32>) -> Result<Bn254Fr, Error> {
    let value = U256::from_be_bytes(env, bytes.as_ref());
    let modulus = U256::from_be_bytes(env, &Bytes::from_array(env, &SCALAR_MODULUS));
    // `Bn254Fr` would reduce silently, giving one proof many encodings.
    if value >= modulus {
        return Err(Error::InputNotInField);
    }
    Ok(Bn254Fr::from_u256(value))
}

fn small(env: &Env, value: u32) -> Bn254Fr {
    Bn254Fr::from_u256(U256::from_u32(env, value))
}

/// Stateless verifier for one circuit.
#[contract]
pub struct PlonkVerifier;

#[contractimpl]
impl PlonkVerifier {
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
        if public_inputs.len() != key.n_public {
            return Err(Error::WrongInputCount);
        }

        let mut inputs = Vec::new(&env);
        for input in public_inputs.iter() {
            inputs.push_back(field_element(&env, &input)?);
        }
        let eval_a = field_element(&env, &proof.eval_a)?;
        let eval_b = field_element(&env, &proof.eval_b)?;
        let eval_c = field_element(&env, &proof.eval_c)?;
        let eval_s1 = field_element(&env, &proof.eval_s1)?;
        let eval_s2 = field_element(&env, &proof.eval_s2)?;
        let eval_zw = field_element(&env, &proof.eval_zw)?;

        // Challenges.
        let mut transcript = Transcript::new(&env)
            .point(&key.qm)
            .point(&key.ql)
            .point(&key.qr)
            .point(&key.qo)
            .point(&key.qc)
            .point(&key.s1)
            .point(&key.s2)
            .point(&key.s3);
        for input in inputs.iter() {
            transcript = transcript.scalar(&input);
        }
        let beta = transcript
            .point(&proof.a)
            .point(&proof.b)
            .point(&proof.c)
            .challenge();
        let gamma = Transcript::new(&env).scalar(&beta).challenge();
        let alpha = Transcript::new(&env)
            .scalar(&beta)
            .scalar(&gamma)
            .point(&proof.z)
            .challenge();
        let xi = Transcript::new(&env)
            .scalar(&alpha)
            .point(&proof.t1)
            .point(&proof.t2)
            .point(&proof.t3)
            .challenge();
        let v1 = Transcript::new(&env)
            .scalar(&xi)
            .scalar(&eval_a)
            .scalar(&eval_b)
            .scalar(&eval_c)
            .scalar(&eval_s1)
            .scalar(&eval_s2)
            .scalar(&eval_zw)
            .challenge();
        let u = Transcript::new(&env)
            .point(&proof.wxi)
            .point(&proof.wxiw)
            .challenge();
        let v2 = v1.clone() * v1.clone();
        let v3 = v2.clone() * v1.clone();
        let v4 = v3.clone() * v1.clone();
        let v5 = v4.clone() * v1.clone();

        // Vanishing polynomial, first Lagrange basis and public input polynomial.
        let zero = small(&env, 0);
        let one = small(&env, 1);
        let mut xin = xi.clone();
        for _ in 0..key.power {
            xin = xin.clone() * xin.clone();
        }
        let zh = xin.clone() - one.clone();
        let n = Bn254Fr::from_u256(U256::from_u32(&env, 1).shl(key.power));
        let omega = Bn254Fr::from_bytes(key.omega);
        let lagrange = |root: &Bn254Fr| {
            root.clone() * zh.clone() * (n.clone() * (xi.clone() - root.clone())).inv()
        };
        let l1 = lagrange(&one);
        let mut pi = zero.clone();
        let mut root = one.clone();
        for input in inputs.iter() {
            pi = pi - input * lagrange(&root);
            root = root * omega.clone();
        }

        // Linearisation.
        let alpha2 = alpha.clone() * alpha.clone();
        let permuted_a = eval_a.clone() + beta.clone() * eval_s1.clone() + gamma.clone();
        let permuted_b = eval_b.clone() + beta.clone() * eval_s2.clone() + gamma.clone();
        let permuted = permuted_a * permuted_b * alpha.clone() * eval_zw.clone();
        let r0 =
            pi - l1.clone() * alpha2.clone() - permuted.clone() * (eval_c.clone() + gamma.clone());

        let beta_xi = beta.clone() * xi.clone();
        let z_scalar = (eval_a.clone() + beta_xi.clone() + gamma.clone())
            * (eval_b.clone() + beta_xi.clone() * Bn254Fr::from_bytes(key.k1) + gamma.clone())
            * (eval_c.clone() + beta_xi * Bn254Fr::from_bytes(key.k2) + gamma)
            * alpha
            + l1 * alpha2
            + u.clone();
        let e = zero.clone() - r0
            + v1.clone() * eval_a.clone()
            + v2.clone() * eval_b.clone()
            + v3.clone() * eval_c.clone()
            + v4.clone() * eval_s1
            + v5.clone() * eval_s2
            + u.clone() * eval_zw;

        // Every G1 term of the right-hand side in one multi-scalar multiplication.
        let mut generator = [0u8; 64];
        generator[31] = 1;
        generator[63] = 2;
        let terms: [(BytesN<64>, Bn254Fr); 18] = [
            (key.qm, eval_a.clone() * eval_b.clone()),
            (key.ql, eval_a),
            (key.qr, eval_b),
            (key.qo, eval_c),
            (key.qc, one),
            (proof.z, z_scalar),
            (key.s3, zero.clone() - permuted * beta),
            (proof.t1, zero.clone() - zh.clone()),
            (proof.t2, zero.clone() - zh.clone() * xin.clone()),
            (proof.t3, zero.clone() - zh * xin.clone() * xin),
            (proof.a, v1),
            (proof.b, v2),
            (proof.c, v3),
            (key.s1, v4),
            (key.s2, v5),
            (BytesN::from_array(&env, &generator), zero - e),
            (proof.wxi.clone(), xi.clone()),
            (proof.wxiw.clone(), u.clone() * xi * omega),
        ];
        let mut points = Vec::new(&env);
        let mut scalars = Vec::new(&env);
        for (point, scalar) in terms {
            points.push_back(Bn254G1Affine::from_bytes(point));
            scalars.push_back(scalar);
        }

        let bn254 = env.crypto().bn254();
        let right = bn254.g1_msm(points, scalars);
        let left = bn254.g1_add(
            &Bn254G1Affine::from_bytes(proof.wxi),
            &bn254.g1_mul(&Bn254G1Affine::from_bytes(proof.wxiw), &u),
        );
        let g2 = vec![
            &env,
            Bn254G2Affine::from_bytes(key.x2),
            Bn254G2Affine::from_bytes(BytesN::from_array(&env, &G2_GENERATOR)),
        ];
        Ok(bn254.pairing_check(vec![&env, -left, right], g2))
    }
}
