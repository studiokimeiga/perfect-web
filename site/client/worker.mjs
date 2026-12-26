// The compiler on a thread of its own, so that a check never holds up a key.
// It loads when the first program is sent, which is when a reader first
// touches one.

import { checker } from "./compiler.mjs";

let compiled = null;
let check = null;
/** The question being answered. */
let current = null;

/** The compiler, ready: its module is fetched once, and again only where
 * that failed. */
async function ready() {
  compiled ??= WebAssembly.compileStreaming(fetch(new URL("./pleris.wasm", import.meta.url)));
  try {
    const made = await checker(await compiled, () => self.postMessage({ id: current, running: true }));
    check ??= made;
  } catch (error) {
    compiled = null;
    throw error;
  }
}

/** What the compiler says of a program, or why it says nothing. */
async function answerTo(id, source, given) {
  try {
    if (!check) await ready();
  } catch {
    return { failed: "load" };
  }
  try {
    current = id;
    return { answer: check(source, given) };
  } catch {
    // An instance that stopped part way is not asked again.
    check = null;
    return { failed: "stopped" };
  }
}

self.onmessage = async ({ origin, data: { id, source, given } }) => {
  // Only the page that started this thread can write to it, and a browser
  // gives what it writes no origin, or the page's own.
  if (origin && origin !== self.location.origin) return;
  self.postMessage({ id, ...(await answerTo(id, source, given)) });
};
