#!/usr/bin/env node
// **The built site, on this machine**, with the headers Cloudflare will send
// (`dist/_headers`), so that the policy is the one its pages will meet, and
// addresses as `wrangler.jsonc` has them. For looking at it, and for the
// browser test.
//
//   node site/serve.mjs [port] [dist]

import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const PORT = Number(process.argv[2] ?? 7790);
const DIST = process.argv[3] ?? join(dirname(fileURLToPath(import.meta.url)), "dist");
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".xml": "application/xml",
};

/** The headers `/*` gives every response: the first rule of `_headers`. */
function everywhere() {
  const [, ...lines] = readFileSync(join(DIST, "_headers"), "utf8").split("\n\n")[0].split("\n");
  return Object.fromEntries(lines.map((l) => l.trim().split(/: (.*)/).slice(0, 2)));
}

/** The file an address is served from, or none. */
function fileAt(path) {
  const at = normalize(decodeURIComponent(path)).replace(/^(\.\.[/\\])+/, "");
  const file = [at.endsWith("/") ? `${at}index.html` : at, `${at}.html`].map((f) => join(DIST, f)).find((f) => existsSync(f) && statSync(f).isFile());
  return file ?? null;
}

/** The page that says an address has none. */
const missing = (path) => join(DIST, path.startsWith("/e/") ? "e/404.html" : "404.html");

const typeOf = (file) => TYPES[extname(file)] ?? "text/plain; charset=utf-8";

/** Answers one request. */
function answer(request, response) {
  const { pathname } = new URL(request.url, "http://localhost");
  const found = fileAt(pathname);
  const file = found ?? missing(pathname);
  // HSTS would hold the reader's browser to https on this host.
  const { "Strict-Transport-Security": _, ...headers } = everywhere();
  const body = readFileSync(file);
  response.writeHead(found ? 200 : 404, { ...headers, "Content-Type": typeOf(file), "Cache-Control": "no-store" });
  response.end(body);
}

createServer((request, response) => {
  try {
    answer(request, response);
  } catch (error) {
    // A build writes `dist` afresh, and a request can come as it does.
    response.writeHead(503, { "Content-Type": "text/plain; charset=utf-8" });
    response.end(`${error.message}\n`);
  }
}).listen(PORT, "127.0.0.1", () => console.log(`http://127.0.0.1:${PORT}/`));
