# zk-prover

Library and command line that turn a signed KYC attestation into a proof the
[`zk-verifier`](../../contracts/zk-verifier/README.md) contract accepts. The
statement proved is described in
[`docs/zk/kyc-circuit.md`](../../docs/zk/kyc-circuit.md).

**The `setup` command is for development only.** One party generates the
randomness, so that party can forge proofs.

## Install and test

Requires Node 20 or later. From a clean checkout:

```sh
cd tools/zk-prover
npm ci
npm test
```

The tests run a real setup and take a few minutes.

## Walkthrough

```sh
# Provider: create a signing key and compile the circuit for it.
node src/cli.js keygen --out build/provider.json
node src/cli.js setup --key build/provider.json --jurisdiction US --build build/us

# Provider: attest to a holder.
node src/cli.js attest --key build/provider.json --level 2 --jurisdiction US \
  --expires-ledger 4000000 --out build/attestation.json

# Prove it for one address at the current ledger.
node src/cli.js prove --attestation build/attestation.json --subject G... \
  --ledger 1000000 --build build/us --out build/proof.json

node src/cli.js verify --proof build/proof.json --build build/us
node src/cli.js export-vk --build build/us --out build/vk.json
```

`proof.json` holds `proof` (256 bytes, hex) and `publicInputs` (five 32-byte
hex words): the `proof` and `public_inputs` arguments of
`compliance.submit_zk_proof`. `vk.json` holds the fields of the contract's
`VerifyingKey`.

`--ledger` must be the current ledger of the target network: a window that has
not opened or has closed is rejected on chain.

## Secrets

The provider key can mint credentials, and an attestation file is enough to
prove for any address. Both are written with owner-only permissions where the
platform supports it, and `build/` is ignored by Git. Keep them out of logs and
version control.

## Library

```js
const { issueAttestation, developmentSetup, prove } = require('@stellarforge/zk-prover');
```

snarkjs keeps worker threads alive. A script that should exit must release the
curve, as `src/cli.js` does.

## Regenerating the contract fixture

After changing the circuit, run `npm run fixture` and commit
`contracts/zk-verifier/tests/fixtures/kyc_proof.rs`.
