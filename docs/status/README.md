# Protocol status page

Generate the static page from a real deployment manifest:

```sh
node scripts/generate-status-page.mjs deployed-contracts.json docs/status/index.html
```

The generator reads contract IDs and versions from the manifest and hashes locally built WASM files when the manifest does not already contain `wasmHash`. Publish `docs/status/` with GitHub Pages or any static host. CI regenerates the page from the checked-in example manifest so template drift fails review.
