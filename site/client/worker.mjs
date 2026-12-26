// The compiler on a thread of its own, so that a check never holds up a key.
// It loads when the first program is sent, which is when a reader first
// touches one.

import { checker } from "./compiler.mjs";

let compiled = null;
let check = null;

/** The compiler, ready: its module is fetched once, and again only where
 * that failed. */
async function ready() {
  compiled ??= WebAssembly.compileStreaming(fetch(new URL("./pleris.wasm", import.meta.url)));
  try {
    const instance = await WebAssembly.instantiate(await compiled);
    check ??= checker(instance.exports);
  } catch (error) {
    compiled = null;
    throw error;
  }
}

self.onmessage = async ({ data: { id, source, shown } }) => {
  try {
    if (!check) await ready();
  } catch {
    self.postMessage({ id, failed: "load" });
    return;
  }
  try {
    self.postMessage({ id, answer: check(source, shown) });
  } catch {
    // An instance that stopped part way is not asked again.
    check = null;
    self.postMessage({ id, failed: "stopped" });
  }
};
