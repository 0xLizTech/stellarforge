'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const lib = require('../src');
const { SUBJECT } = require('./helpers');

const provider = lib.generateProviderKey();
const attest = (overrides = {}) =>
  lib.issueAttestation({
    privateKey: provider.privateKey,
    level: 2,
    jurisdiction: 'US',
    expiresAtLedger: 4_000_000,
    ...overrides,
  });

test('an issued attestation validates and survives JSON', () => {
  const attestation = JSON.parse(JSON.stringify(attest()));
  assert.equal(lib.validateAttestation(attestation), attestation);
});

test('a tampered or malformed attestation is rejected', () => {
  const good = attest();
  assert.throws(() => lib.validateAttestation({ ...good, level: 3 }), /does not verify/);
  assert.throws(() => lib.validateAttestation({ ...good, version: 2 }), /unsupported/);
  assert.throws(() => lib.validateAttestation(null), /unsupported/);
  assert.throws(() => lib.validateAttestation({ ...good, holderSecret: '-1' }), /holderSecret/);
  assert.throws(() => lib.validateAttestation({ ...good, jurisdiction: 'usa' }), /jurisdiction/);
  assert.throws(() => lib.validateAttestation({ ...good, signature: undefined }), /signature/);
});

test('issuing refuses out-of-range attributes and bad keys', () => {
  assert.throws(() => attest({ level: 4 }), /level/);
  assert.throws(() => attest({ level: -1 }), /level/);
  assert.throws(() => attest({ expiresAtLedger: 2 ** 32 }), /expiresAtLedger/);
  assert.throws(() => attest({ privateKey: 'abcd' }), /private key/);
});

test('circuit inputs refuse expired credentials and unearned levels', () => {
  const attestation = attest({ expiresAtLedger: 100 });
  const build = (overrides) =>
    lib.buildCircuitInputs({ attestation, subject: SUBJECT, ledger: 50, ...overrides });
  assert.equal(build({}).windowEnd, '100');
  assert.throws(() => build({ ledger: 101 }), /expired/);
  assert.throws(() => build({ level: 3 }), /cannot claim/);
  assert.throws(() => build({ ledger: -1 }), /ledger/);
  assert.throws(() => build({ subject: 'not-an-address' }));
});

test('the subject binding is a field element that differs per address', () => {
  const account = 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF';
  const binding = lib.subjectBinding(SUBJECT);
  assert.ok(binding < lib.FIELD_MODULUS && binding < 1n << 248n);
  assert.notEqual(binding, lib.subjectBinding(account));
});

test('G2 points are encoded imaginary part first', () => {
  const g1 = ['1', '2', '1'];
  const g2 = [['3', '4'], ['5', '6'], ['1', '0']];
  const encoded = lib.encodeProof({ pi_a: g1, pi_b: g2, pi_c: g1 });
  const words = encoded.match(/.{64}/g).map((w) => BigInt(`0x${w}`));
  assert.deepEqual(words, [1n, 2n, 4n, 3n, 6n, 5n, 1n, 2n]);
});
