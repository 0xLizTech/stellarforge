import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";

const [manifestPath = "deployed-contracts.json", outputPath = "docs/status/index.html"] = process.argv.slice(2);
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
const escape = (value) => String(value).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const rows = Object.entries(manifest.contracts).map(([name, contract]) => {
  const wasmPath = contract.wasm ?? `target/wasm32v1-none/release/${name.replaceAll("-", "_")}.wasm`;
  const wasmHash = contract.wasmHash ?? (fs.existsSync(wasmPath) ? crypto.createHash("sha256").update(fs.readFileSync(wasmPath)).digest("hex") : "not-built");
  return `<tr><th scope="row">${escape(name)}</th><td><code>${escape(contract.id)}</code></td><td>${escape(contract.version ?? manifest.version ?? "unversioned")}</td><td><code>${escape(wasmHash)}</code></td></tr>`;
}).join("\n");
const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>StellarForge protocol status</title><style>body{font:16px system-ui;max-width:1100px;margin:auto;padding:2rem;color:#172033}h1{margin-bottom:.25rem}.meta{color:#526079}table{width:100%;border-collapse:collapse;margin-top:2rem}th,td{text-align:left;padding:.8rem;border-bottom:1px solid #d8dee9;overflow-wrap:anywhere}thead{background:#f4f6fa}code{font-size:.85em}:focus-visible{outline:3px solid #2457d6;outline-offset:3px}@media(max-width:700px){table,thead,tbody,tr,th,td{display:block}thead{position:absolute;clip:rect(0 0 0 0)}tr{padding:1rem 0}td{padding:.35rem 0}}</style></head><body><main><h1>StellarForge protocol status</h1><p class="meta">Network: ${escape(manifest.network)} · Generated from deployment manifest · Updated ${escape(manifest.deployedAt ?? "unknown")}</p><table><caption>Deployed protocol contracts, versions, and reproducible WASM hashes</caption><thead><tr><th>Contract</th><th>Contract ID</th><th>Version</th><th>SHA-256 WASM hash</th></tr></thead><tbody>${rows}</tbody></table></main></body></html>`;
fs.mkdirSync(path.dirname(outputPath), { recursive: true });
fs.writeFileSync(outputPath, `${html}\n`);
