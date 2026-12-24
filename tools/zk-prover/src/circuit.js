'use strict';

const { execFile } = require('node:child_process');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { promisify } = require('node:util');
const snarkjs = require('snarkjs');
const { jurisdictionToField } = require('./attestation');
const { EPOCH_LEDGERS, FIELD_MODULUS } = require('./constants');

const PACKAGE_ROOT = path.resolve(__dirname, '..');

function artifacts(buildDir) {
  return {
    main: path.join(buildDir, 'main.circom'),
    r1cs: path.join(buildDir, 'main.r1cs'),
    wasm: path.join(buildDir, 'main_js', 'main.wasm'),
    zkey: path.join(buildDir, 'circuit.zkey'),
    vkey: path.join(buildDir, 'verification_key.json'),
    manifest: path.join(buildDir, 'manifest.json'),
  };
}

/**
 * Copies the circuit and the circomlib templates it includes into the build
 * directory. The WASM build of circom does not resolve `..` reliably, so the
 * compiler is given nothing outside its working directory.
 */
function stageSources(buildDir) {
  fs.copyFileSync(
    path.join(PACKAGE_ROOT, 'circuits', 'kyc.circom'),
    path.join(buildDir, 'kyc.circom'),
  );
  const circomlib = path.dirname(require.resolve('circomlib/package.json'));
  fs.cpSync(path.join(circomlib, 'circuits'), path.join(buildDir, 'circomlib', 'circuits'), {
    recursive: true,
  });
}

/** Compiles the circuit for one provider and jurisdiction. */
async function compileCircuit({ providerKey, jurisdiction, buildDir }) {
  for (const coordinate of [providerKey?.ax, providerKey?.ay]) {
    if (!/^[0-9]+$/.test(coordinate ?? '') || BigInt(coordinate) >= FIELD_MODULUS) {
      throw new Error('provider public key must have decimal field elements "ax" and "ay"');
    }
  }
  const files = artifacts(path.resolve(buildDir));
  const cwd = path.dirname(files.main);
  fs.mkdirSync(cwd, { recursive: true });
  stageSources(cwd);
  fs.writeFileSync(
    files.main,
    `pragma circom 2.1.6;
include "kyc.circom";
component main {public [level, windowStart, windowEnd, subjectBinding]} =
    KycCompliance(${providerKey.ax}, ${providerKey.ay}, ${jurisdictionToField(jurisdiction)}, ${EPOCH_LEDGERS});
`,
  );
  await promisify(execFile)(
    process.execPath,
    [require.resolve('circom2/cli.js'), 'main.circom', '--r1cs', '--wasm', '-l', '.'],
    { cwd, maxBuffer: 16 * 1024 * 1024 },
  );
  if (!fs.existsSync(files.r1cs) || !fs.existsSync(files.wasm)) {
    throw new Error('circom did not produce the expected artifacts');
  }
  return files;
}

/**
 * Compiles the circuit and runs a single-contributor Groth16 setup.
 *
 * NOT FOR PRODUCTION: whoever runs it can forge proofs if they keep the
 * randomness. A deployment needs a multi-party ceremony.
 */
async function developmentSetup({ providerKey, jurisdiction, buildDir }) {
  const files = await compileCircuit({ providerKey, jurisdiction, buildDir });
  const curve = await snarkjs.curves.getCurveFromName('bn128');
  const step = (name) => path.join(path.dirname(files.zkey), name);
  const entropy = () => crypto.randomBytes(32).toString('hex');
  const info = await snarkjs.r1cs.info(files.r1cs);
  // The powers of tau must cover the constraints plus one per public signal.
  const power = Math.ceil(Math.log2(info.nConstraints + info.nPubInputs + info.nOutputs + 1));

  await snarkjs.powersOfTau.newAccumulator(curve, power, step('pot_0.ptau'));
  await snarkjs.powersOfTau.contribute(step('pot_0.ptau'), step('pot_1.ptau'), 'dev', entropy());
  await snarkjs.powersOfTau.preparePhase2(step('pot_1.ptau'), step('pot_final.ptau'));
  await snarkjs.zKey.newZKey(files.r1cs, step('pot_final.ptau'), step('circuit_0.zkey'));
  await snarkjs.zKey.contribute(step('circuit_0.zkey'), files.zkey, 'dev', entropy());
  const vkey = await snarkjs.zKey.exportVerificationKey(files.zkey);
  fs.writeFileSync(files.vkey, `${JSON.stringify(vkey, null, 2)}\n`);
  for (const name of ['pot_0.ptau', 'pot_1.ptau', 'pot_final.ptau', 'circuit_0.zkey']) {
    fs.rmSync(step(name), { force: true });
  }

  const manifest = {
    providerKey,
    jurisdiction,
    epochLedgers: EPOCH_LEDGERS,
    constraints: info.nConstraints,
    setup: 'development: single contributor, not for production',
  };
  fs.writeFileSync(files.manifest, `${JSON.stringify(manifest, null, 2)}\n`);
  return { files, manifest };
}

module.exports = { artifacts, compileCircuit, developmentSetup };
