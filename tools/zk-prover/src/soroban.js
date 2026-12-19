'use strict';

// Encodings the zk-verifier contract expects (BN254 host functions, CAP-74):
// big-endian 32-byte field elements; G1 is x then y; G2 is x then y with each
// coordinate written imaginary part first. snarkjs gives [real, imaginary].

const crypto = require('node:crypto');
const { Address } = require('@stellar/stellar-base');

function word(value) {
  const hex = BigInt(value).toString(16);
  if (hex.length > 64) throw new Error('value does not fit in 32 bytes');
  return hex.padStart(64, '0');
}

function g1(point) {
  return word(point[0]) + word(point[1]);
}

function g2(point) {
  const [x, y] = point;
  return word(x[1]) + word(x[0]) + word(y[1]) + word(y[0]);
}

/** The 256-byte proof as hex: A, then B, then C. */
function encodeProof(proof) {
  return g1(proof.pi_a) + g2(proof.pi_b) + g1(proof.pi_c);
}

/** The contract's `VerifyingKey`, with every point as hex. */
function encodeVerifyingKey(vkey) {
  return {
    alpha: g1(vkey.vk_alpha_1),
    beta: g2(vkey.vk_beta_2),
    gamma: g2(vkey.vk_gamma_2),
    delta: g2(vkey.vk_delta_2),
    ic: vkey.IC.map(g1),
  };
}

/**
 * Mirrors `ZkVerifierContract::binding_of`: SHA-256 of the address's ScVal XDR
 * with the top byte cleared. Accepts a `G...` or `C...` address.
 */
function subjectBinding(subject) {
  const xdr = Address.fromString(subject).toScVal().toXDR();
  const digest = crypto.createHash('sha256').update(xdr).digest();
  digest[0] = 0;
  return BigInt(`0x${digest.toString('hex')}`);
}

module.exports = { word, encodeProof, encodeVerifyingKey, subjectBinding };
