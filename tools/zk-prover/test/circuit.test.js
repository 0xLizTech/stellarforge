'use strict';

// Witness-level tests: every rule of the statement, without a trusted setup.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const snarkjs = require('snarkjs');
const lib = require('../src');
const { SUBJECT, temporaryDirectory, releaseCurve } = require('./helpers');

const provider = lib.generateProviderKey();
const LEDGER = 1_000_000;
const START = Math.floor(LEDGER / lib.EPOCH_LEDGERS) * lib.EPOCH_LEDGERS;
const END = START + lib.EPOCH_LEDGERS - 1;

let dir;
let files;

test.before(async () => {
  dir = temporaryDirectory();
  files = await lib.compileCircuit({
    providerKey: provider.publicKey,
    jurisdiction: 'US',
    buildDir: dir,
  });
});

test.after(async () => {
  await releaseCurve();
  fs.rmSync(dir, { recursive: true, force: true });
});

function attest(overrides = {}) {
  return lib.issueAttestation({
    privateKey: provider.privateKey,
    level: 2,
    jurisdiction: 'US',
    expiresAtLedger: 4_000_000,
    ...overrides,
  });
}

function inputsFor(attestation, overrides = {}) {
  return {
    ...lib.buildCircuitInputs({ attestation, subject: SUBJECT, ledger: LEDGER }),
    ...overrides,
  };
}

/** Public signals of a satisfying witness; throws if there is none. */
async function solve(inputs) {
  const witness = path.join(dir, 'witness.wtns');
  await snarkjs.wtns.calculate(inputs, files.wasm, witness);
  assert.equal(await snarkjs.wtns.check(files.r1cs, witness), true);
  const values = await snarkjs.wtns.exportJson(witness);
  return values.slice(1, 1 + lib.PUBLIC_SIGNALS.length);
}

const rejects = (inputs) => assert.rejects(solve(inputs), /Assert Failed/);

test('the constraint count matches the documented one', async () => {
  const { nConstraints, nPubInputs, nOutputs } = await snarkjs.r1cs.info(files.r1cs);
  assert.equal(nOutputs + nPubInputs, lib.PUBLIC_SIGNALS.length);
  const doc = fs.readFileSync(path.resolve(__dirname, '../../../docs/zk/kyc-circuit.md'), 'utf8');
  assert.match(doc, new RegExp(`\\b${nConstraints.toLocaleString('en-US')} constraints\\b`));
});

test('a valid credential satisfies the circuit, in the contract input order', async () => {
  const inputs = inputsFor(attest());
  const signals = await solve(inputs);
  assert.deepEqual(signals.slice(1).map(String), [
    '2',
    String(START),
    String(END),
    lib.subjectBinding(SUBJECT).toString(),
  ]);
});

test('a lower level than the credential can be claimed, a higher one cannot', async () => {
  const inputs = inputsFor(attest());
  await solve({ ...inputs, level: '0' });
  await solve({ ...inputs, level: '1' });
  await rejects({ ...inputs, level: '3' });
});

test('any change to a signed attribute breaks the signature', async () => {
  const inputs = inputsFor(attest());
  await rejects({ ...inputs, credentialLevel: '3' });
  await rejects({ ...inputs, credentialExpiry: '4000001' });
  await rejects({ ...inputs, holderSecret: lib.randomSecret() });
});

test('a credential from another provider or jurisdiction is refused', async () => {
  const other = lib.generateProviderKey();
  await rejects(inputsFor(attest({ privateKey: other.privateKey })));
  await rejects(inputsFor(attest({ jurisdiction: 'GB' })));
});

test('the window is bounded by the epoch and by the credential expiry', async () => {
  const inputs = inputsFor(attest());
  await solve({ ...inputs, windowEnd: String(START) });
  await rejects({ ...inputs, windowEnd: String(END + 1) });
  await rejects({ ...inputs, windowEnd: String(START - 1) });
  await rejects({ ...inputs, windowStart: String(START + 1) });
  await rejects({ ...inputs, epoch: String(Number(inputs.epoch) + 1) });

  const expiring = inputsFor(attest({ expiresAtLedger: LEDGER + 10 }));
  assert.equal(expiring.windowEnd, String(LEDGER + 10));
  await solve(expiring);
  await rejects({ ...expiring, windowEnd: String(LEDGER + 11) });
});

test('the nullifier depends only on the credential and the epoch', async () => {
  const attestation = attest();
  const inputs = inputsFor(attestation);
  const [first] = await solve(inputs);
  const [otherSubject] = await solve({ ...inputs, subjectBinding: '5', level: '1' });
  assert.equal(otherSubject, first);

  const later = lib.buildCircuitInputs({
    attestation,
    subject: SUBJECT,
    ledger: LEDGER + lib.EPOCH_LEDGERS,
  });
  assert.notEqual((await solve(later))[0], first);
  assert.notEqual((await solve(inputsFor(attest())))[0], first);
});
