# ZK proof fixtures

Generates the known proofs that the verifier prototypes in
`contracts/prototypes/` are tested with.

```bash
npm ci
npm run generate
```

The setup is run by one party and thrown away, so the output is test data only.
Every run uses new randomness and rewrites the fixtures.

`snarkjs` and `circom2` are GPL-3.0. They are used only to produce test data;
nothing from them is linked into the contracts or the SDK.
