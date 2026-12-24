'use strict';

const crypto = require('node:crypto');
const { derivePublicKey, signMessage, verifySignature } = require('@zk-kit/eddsa-poseidon');
const { poseidon4 } = require('poseidon-lite');
const { FIELD_MODULUS, MAX_LEVEL, U32_MAX } = require('./constants');

/** ISO 3166-1 alpha-2 code as a field element (its two ASCII bytes). */
function jurisdictionToField(code) {
  if (typeof code !== 'string' || !/^[A-Z]{2}$/.test(code)) {
    throw new Error(`jurisdiction must be two uppercase letters, got ${JSON.stringify(code)}`);
  }
  return BigInt((code.charCodeAt(0) << 8) | code.charCodeAt(1));
}

function parseField(value, name) {
  if (typeof value !== 'string' || !/^[0-9]+$/.test(value) || BigInt(value) >= FIELD_MODULUS) {
    throw new Error(`${name} must be a decimal string below the field modulus`);
  }
  return BigInt(value);
}

function checkUint(value, max, name) {
  if (!Number.isInteger(value) || value < 0 || value > max) {
    throw new Error(`${name} must be an integer from 0 to ${max}`);
  }
}

function privateKeyBytes(privateKey) {
  if (typeof privateKey !== 'string' || !/^[0-9a-f]{64}$/i.test(privateKey)) {
    throw new Error('provider private key must be 32 bytes of hex');
  }
  return Buffer.from(privateKey, 'hex');
}

function publicKeyFor(privateKey) {
  const [ax, ay] = derivePublicKey(privateKeyBytes(privateKey));
  return { ax: ax.toString(), ay: ay.toString() };
}

function generateProviderKey() {
  const privateKey = crypto.randomBytes(32).toString('hex');
  return { privateKey, publicKey: publicKeyFor(privateKey) };
}

/** A uniformly random field element, used as a holder's secret. */
function randomSecret() {
  for (;;) {
    const bytes = crypto.randomBytes(32);
    bytes[0] &= 0x3f;
    const value = BigInt(`0x${bytes.toString('hex')}`);
    if (value < FIELD_MODULUS) return value.toString();
  }
}

function messageHash({ holderSecret, level, jurisdiction, expiresAtLedger }) {
  return poseidon4([
    parseField(holderSecret, 'holderSecret'),
    BigInt(level),
    jurisdictionToField(jurisdiction),
    BigInt(expiresAtLedger),
  ]);
}

/**
 * Signs a credential. `expiresAtLedger` is the last ledger it is valid in.
 */
function issueAttestation({
  privateKey,
  level,
  jurisdiction,
  expiresAtLedger,
  holderSecret = randomSecret(),
}) {
  checkUint(level, MAX_LEVEL, 'level');
  checkUint(expiresAtLedger, U32_MAX, 'expiresAtLedger');
  const body = { holderSecret, level, jurisdiction, expiresAtLedger };
  const signature = signMessage(privateKeyBytes(privateKey), messageHash(body));
  return {
    version: 1,
    providerKey: publicKeyFor(privateKey),
    ...body,
    signature: {
      r8x: signature.R8[0].toString(),
      r8y: signature.R8[1].toString(),
      s: signature.S.toString(),
    },
  };
}

/**
 * Checks an attestation's shape and signature. It does not decide whether the
 * provider is trusted: compare `providerKey` with the circuit's for that.
 */
function validateAttestation(attestation) {
  if (attestation === null || typeof attestation !== 'object' || attestation.version !== 1) {
    throw new Error('unsupported attestation: expected an object with "version": 1');
  }
  const { providerKey, signature, level, expiresAtLedger } = attestation;
  checkUint(level, MAX_LEVEL, 'level');
  checkUint(expiresAtLedger, U32_MAX, 'expiresAtLedger');
  const ok = verifySignature(
    messageHash(attestation),
    {
      R8: [
        parseField(signature?.r8x, 'signature.r8x'),
        parseField(signature?.r8y, 'signature.r8y'),
      ],
      S: parseField(signature?.s, 'signature.s'),
    },
    [parseField(providerKey?.ax, 'providerKey.ax'), parseField(providerKey?.ay, 'providerKey.ay')],
  );
  if (!ok) throw new Error('attestation signature does not verify');
  return attestation;
}

module.exports = {
  generateProviderKey,
  publicKeyFor,
  issueAttestation,
  validateAttestation,
  jurisdictionToField,
  randomSecret,
};
