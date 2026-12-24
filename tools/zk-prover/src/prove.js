'use strict';

const fs = require('node:fs');
const snarkjs = require('snarkjs');
const { validateAttestation } = require('./attestation');
const { artifacts } = require('./circuit');
const { EPOCH_LEDGERS, MAX_LEVEL, U32_MAX } = require('./constants');
const { encodeProof, subjectBinding, word } = require('./soroban');

/**
 * The circuit's inputs for proving `attestation` on behalf of `subject`.
 *
 * `ledger` picks the epoch: the window starts at that epoch's first ledger and
 * ends at its last, or at the credential's expiry if that comes first.
 * `level` is the level to claim, at most the credential's.
 */
function buildCircuitInputs({ attestation, subject, ledger, level = attestation.level }) {
  if (!Number.isInteger(ledger) || ledger < 0 || ledger > U32_MAX) {
    throw new Error('ledger must be an unsigned 32-bit integer');
  }
  if (!Number.isInteger(level) || level < 0 || level > MAX_LEVEL || level > attestation.level) {
    throw new Error(`cannot claim level ${level} with a level ${attestation.level} credential`);
  }
  if (attestation.expiresAtLedger < ledger) {
    throw new Error(`credential expired at ledger ${attestation.expiresAtLedger}`);
  }
  const epoch = Math.floor(ledger / EPOCH_LEDGERS);
  const windowStart = epoch * EPOCH_LEDGERS;
  const windowEnd = Math.min(windowStart + EPOCH_LEDGERS - 1, attestation.expiresAtLedger, U32_MAX);
  return {
    level: String(level),
    windowStart: String(windowStart),
    windowEnd: String(windowEnd),
    subjectBinding: subjectBinding(subject).toString(),
    holderSecret: attestation.holderSecret,
    credentialLevel: String(attestation.level),
    credentialExpiry: String(attestation.expiresAtLedger),
    epoch: String(epoch),
    sigR8x: attestation.signature.r8x,
    sigR8y: attestation.signature.r8y,
    sigS: attestation.signature.s,
  };
}

async function verifyProof({ buildDir, proof, publicSignals }) {
  const vkey = JSON.parse(fs.readFileSync(artifacts(buildDir).vkey, 'utf8'));
  return snarkjs.groth16.verify(vkey, publicSignals, proof);
}

/**
 * Produces a proof, checks it against the verifying key, and encodes it for
 * `compliance.submit_zk_proof`.
 */
async function prove({ attestation, subject, ledger, level, buildDir }) {
  validateAttestation(attestation);
  const files = artifacts(buildDir);
  const manifest = JSON.parse(fs.readFileSync(files.manifest, 'utf8'));
  const { providerKey, jurisdiction } = attestation;
  if (
    providerKey.ax !== manifest.providerKey.ax ||
    providerKey.ay !== manifest.providerKey.ay ||
    jurisdiction !== manifest.jurisdiction
  ) {
    throw new Error("attestation is not from this circuit's provider and jurisdiction");
  }
  const inputs = buildCircuitInputs({ attestation, subject, ledger, level });
  const { proof, publicSignals } = await snarkjs.groth16.fullProve(inputs, files.wasm, files.zkey);
  if (!(await verifyProof({ buildDir, proof, publicSignals }))) {
    throw new Error('the generated proof does not verify; the build directory is inconsistent');
  }
  return {
    subject,
    proof: encodeProof(proof),
    publicInputs: publicSignals.map(word),
    snarkjs: { proof, publicSignals },
  };
}

module.exports = { buildCircuitInputs, prove, verifyProof };
