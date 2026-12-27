// A module of six functions, run in a Worker. Each call passes at least eight more
// arguments than it returns results, and the answer is known: anything else is wrong.
//   npm install @playwright/test@1.58.0 && npx playwright install --with-deps webkit
//   gcc -shared -fPIC -O2 -o signals.so signals.c
//   JSC_useBBQJIT=0 PRELOAD=$PWD/signals.so node small.mjs     (BBQ off: stays in the interpreter)
import { createServer } from "node:http";
import * as playwright from "@playwright/test";

const uleb = (n) => { const b = []; do { b.push((n & 127) | (n > 127 ? 128 : 0)); n >>>= 7; } while (n); return b; };
const vec = (items) => [...uleb(items.length), ...items.flat()];
const section = (id, body) => [id, ...uleb(body.length), ...body];
const I32 = 0x7f, counts = [9, 10, 11, 12, 24];
const get = (i) => [0x20, ...uleb(i)], set = (i) => [0x21, ...uleb(i)], c = (n) => [0x41, n], add = 0x6a;
const body = (locals, code) => { const b = [...vec(locals.map((n) => [n, I32])), ...code, 0x0b]; return [...uleb(b.length), ...b]; };
// f_n(0, 1, …, n-1) = first + last = n-1
const callees = counts.map((n) => body([], [...get(0), ...get(n - 1), add]));
// run(times): local 1 is the sum of every answer
const calls = counts.flatMap((n, f) => [...Array.from({ length: n }, (_, i) => c(i)).flat(), 0x10, f, ...get(1), add, ...set(1)]);
const run = body([1], [0x03, 0x40, ...calls, ...get(0), ...c(1), 0x6b, 0x22, 0, 0x0d, 0, 0x0b, ...get(1)]);
const wasm = Uint8Array.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
  ...section(1, vec([...counts.map((n) => [0x60, ...vec(Array(n).fill([I32])), 1, I32]), [0x60, 1, I32, 1, I32]])),
  ...section(3, vec([...counts.map((_, i) => [i]), [counts.length]])),
  ...section(7, vec([[3, 0x72, 0x75, 0x6e, 0, counts.length]])),
  ...section(10, vec([...callees, run]))]);
const TIMES = 200_000, expected = TIMES * counts.reduce((sum, n) => sum + n - 1, 0);

const worker = `onmessage = async ({ data }) => {
  const { exports } = await WebAssembly.instantiate(data);
  try { postMessage({ answer: exports.run(${TIMES}) }); } catch (e) { postMessage({ error: String(e).split(" (evaluating")[0] }); }
}`;
const server = createServer((q, r) => { const js = q.url === "/worker.js"; r.writeHead(200, { "content-type": js ? "text/javascript" : "text/html" }).end(js ? worker : "<!doctype html>"); }).listen(0, "127.0.0.1");
await new Promise((ready) => server.on("listening", ready));

const until = Date.now() + 1000 * Number(process.env.SECONDS ?? 60), odd = {};
const env = { ...process.env, ...(process.env.PRELOAD ? { LD_PRELOAD: process.env.PRELOAD } : {}) };
let runs = 0, browser = null;
while (Date.now() < until) {
  browser ??= await playwright[process.env.BROWSER ?? "webkit"].launch({ env });
  const page = await browser.newPage();
  const crashed = new Promise((done) => page.on("crash", () => done({ error: "the web process crashed" })));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  const once = (bytes) => new Promise((done) => { const w = new Worker("/worker.js"); w.onmessage = ({ data }) => { w.terminate(); done(data); }; w.postMessage(new WebAssembly.Module(Uint8Array.from(bytes))); });
  runs++;
  const silent = new Promise((done) => setTimeout(done, 30_000, { error: "no answer for 30 s" }).unref());
  const said = await Promise.race([page.evaluate(once, [...wasm]).catch(() => crashed), crashed, silent]);
  const what = said.error ?? (said.answer === expected ? null : "a wrong answer");
  if (what) { odd[what] = (odd[what] ?? 0) + 1; await Promise.race([browser.close(), new Promise((d) => setTimeout(d, 10_000).unref())]); browser = null; } else await page.close();
}
await Promise.race([browser?.close(), new Promise((d) => setTimeout(d, 10_000).unref())]);
console.log(`RESULT ${runs} runs, ${Object.values(odd).reduce((a, b) => a + b, 0)} odd ${JSON.stringify(odd)}  (module: ${wasm.length} bytes)`);
process.exit(0);
