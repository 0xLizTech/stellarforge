#!/usr/bin/env node
'use strict';

const fs = require('node:fs');
const { parseArgs } = require('node:util');
const snarkjs = require('snarkjs');
const lib = require('.');

const USAGE = `Usage: zk-prover <command> [options]

  keygen  --out <key.json>
          Create a provider signing key.
  attest  --key <key.json> --level <0-3> --jurisdiction <CC>
          --expires-ledger <n> --out <attestation.json>
          Sign a credential.
  setup   --key <key.json> --jurisdiction <CC> --build <dir>
          Compile the circuit and run a DEVELOPMENT trusted setup.
  prove   --attestation <file> --subject <G...|C...> --ledger <n>
          --build <dir> [--level <n>] --out <proof.json>
          Write a proof for the on-chain verifier.
  verify  --proof <proof.json> --build <dir>
          Check a proof off chain.
  export-vk --build <dir> --out <vk.json>
          Write the verifying key in the contract's encoding.

Key and attestation files are secrets. Existing files are never overwritten.
`;

const OPTIONS = Object.fromEntries(
  [
    'attestation',
    'build',
    'expires-ledger',
    'jurisdiction',
    'key',
    'ledger',
    'level',
    'out',
    'proof',
    'subject',
  ].map((name) => [name, { type: 'string' }]),
);

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function writeJson(file, value, mode = 0o644) {
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`, { flag: 'wx', mode });
}

async function run(argv) {
  const [command, ...rest] = argv;
  if (command === undefined || command === 'help' || command === '--help') {
    process.stdout.write(USAGE);
    return 0;
  }
  const { values } = parseArgs({ args: rest, options: OPTIONS, strict: true });
  const need = (name) => {
    if (values[name] === undefined) throw new Error(`${command} requires --${name}`);
    return values[name];
  };
  const integer = (name) => {
    const text = need(name);
    if (!/^[0-9]+$/.test(text)) throw new Error(`--${name} must be a non-negative integer`);
    return Number(text);
  };

  switch (command) {
    case 'keygen':
      writeJson(need('out'), lib.generateProviderKey(), 0o600);
      return 0;
    case 'attest': {
      const attestation = lib.issueAttestation({
        privateKey: readJson(need('key')).privateKey,
        level: integer('level'),
        jurisdiction: need('jurisdiction'),
        expiresAtLedger: integer('expires-ledger'),
      });
      writeJson(need('out'), attestation, 0o600);
      return 0;
    }
    case 'setup': {
      process.stderr.write('WARNING: development setup, never deploy its verifying key.\n');
      const { manifest } = await lib.developmentSetup({
        providerKey: readJson(need('key')).publicKey,
        jurisdiction: need('jurisdiction'),
        buildDir: need('build'),
      });
      process.stdout.write(`compiled ${manifest.constraints} constraints\n`);
      return 0;
    }
    case 'prove': {
      const result = await lib.prove({
        attestation: readJson(need('attestation')),
        subject: need('subject'),
        ledger: integer('ledger'),
        level: values.level === undefined ? undefined : integer('level'),
        buildDir: need('build'),
      });
      writeJson(need('out'), result);
      return 0;
    }
    case 'verify': {
      const { snarkjs: raw } = readJson(need('proof'));
      const ok = await lib.verifyProof({ buildDir: need('build'), ...raw });
      process.stdout.write(ok ? 'valid\n' : 'invalid\n');
      return ok ? 0 : 1;
    }
    case 'export-vk': {
      const vkey = readJson(lib.artifacts(need('build')).vkey);
      writeJson(need('out'), lib.encodeVerifyingKey(vkey));
      return 0;
    }
    default:
      throw new Error(`unknown command "${command}"\n\n${USAGE}`);
  }
}

async function main() {
  let code;
  try {
    code = await run(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`zk-prover: ${error.message}\n`);
    code = 1;
  }
  // snarkjs keeps worker threads alive until the curve is released.
  const curve = await snarkjs.curves.getCurveFromName('bn128');
  await curve.terminate();
  process.exitCode = code;
}

main();
