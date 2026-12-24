'use strict';

// The full flow through the command line, including a development setup.

const test = require('node:test');
const assert = require('node:assert/strict');
const { execFile } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const { promisify } = require('node:util');
const { SUBJECT, temporaryDirectory } = require('./helpers');

const CLI = path.resolve(__dirname, '../src/cli.js');
const dir = temporaryDirectory();
const at = (name) => path.join(dir, name);

const run = (...args) => promisify(execFile)(process.execPath, [CLI, ...args]);
const fails = (args, message) =>
  assert.rejects(run(...args), (error) => error.code === 1 && message.test(error.stderr));

test.after(() => fs.rmSync(dir, { recursive: true, force: true }));

test('keygen, attest, setup, prove, verify and export-vk', async () => {
  await run('keygen', '--out', at('key.json'));
  await run(
    'attest',
    ...['--key', at('key.json'), '--level', '2', '--jurisdiction', 'US'],
    ...['--expires-ledger', '4000000', '--out', at('attestation.json')],
  );
  await run('setup', '--key', at('key.json'), '--jurisdiction', 'US', '--build', at('build'));
  const prove = [
    'prove',
    ...['--attestation', at('attestation.json'), '--subject', SUBJECT],
    ...['--ledger', '1000000', '--build', at('build'), '--out', at('proof.json')],
  ];
  await run(...prove);

  const proof = JSON.parse(fs.readFileSync(at('proof.json'), 'utf8'));
  assert.match(proof.proof, /^[0-9a-f]{512}$/);
  assert.equal(proof.publicInputs.length, 5);
  const verify = ['verify', '--proof', at('proof.json'), '--build', at('build')];
  assert.equal((await run(...verify)).stdout, 'valid\n');

  await run('export-vk', '--build', at('build'), '--out', at('vk.json'));
  const vk = JSON.parse(fs.readFileSync(at('vk.json'), 'utf8'));
  assert.equal(vk.ic.length, 6);

  // Never overwrite an existing file.
  await fails(prove, /EEXIST/);

  proof.snarkjs.publicSignals[1] = '3';
  fs.writeFileSync(at('forged.json'), JSON.stringify(proof));
  await fails(['verify', '--proof', at('forged.json'), '--build', at('build')], /^$/);

  const attestation = JSON.parse(fs.readFileSync(at('attestation.json'), 'utf8'));
  fs.writeFileSync(at('tampered.json'), JSON.stringify({ ...attestation, level: 3 }));
  await fails(
    [...prove.slice(0, 2), at('tampered.json'), ...prove.slice(3, -1), at('proof2.json')],
    /does not verify/,
  );
});

test('usage errors exit with a message', async () => {
  await fails(['prove'], /requires --attestation/);
  await fails(['nonsense'], /unknown command/);
  await fails(['keygen', '--bogus', '1'], /bogus/);
  assert.match((await run('help')).stdout, /Usage: zk-prover/);
});
