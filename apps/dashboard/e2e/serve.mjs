// Serves the static export under the base path it was built with, the way a
// pull request preview is served.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../out/", import.meta.url));
const base = process.env.NEXT_PUBLIC_BASE_PATH ?? "";
const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
};

createServer(async (request, response) => {
  const { pathname } = new URL(request.url ?? "/", "http://localhost");
  let file = pathname.startsWith(`${base}/`) ? pathname.slice(base.length + 1) : null;
  if (file === "" || file?.endsWith("/")) file += "index.html";
  const path = file === null ? null : normalize(join(root, file));
  try {
    if (path === null || !path.startsWith(normalize(root + sep))) throw new Error("outside");
    const body = await readFile(path);
    response.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" });
    response.end(body);
  } catch {
    response.writeHead(404).end("Not found");
  }
}).listen(Number(process.env.PORT ?? 4173), "127.0.0.1");
