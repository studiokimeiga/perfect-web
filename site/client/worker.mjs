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
    const made = await checker(await compiled);
    check ??= made;
  } catch (error) {
    compiled = null;
    throw error;
  }
}

/** What the compiler says of a program, or why it says nothing. */
async function answerTo(source, lesson) {
  // **A check that stops part way is made once more**, by a new instance.
  // WebKit on Linux stops about one first check in 400, at a place that is
  // not the program's, and the same check made again answers (ADR-0452). A
  // program that does stop the compiler stops it both times.
  for (let asked = 0; asked < 2; asked++) {
    try {
      if (!check) await ready();
    } catch {
      return { failed: "load" };
    }
    try {
      return { answer: check(source, lesson) };
    } catch {
      // An instance that stopped is not asked again.
      check = null;
    }
  }
  return { failed: "stopped" };
}

self.onmessage = async ({ origin, data: { id, source, lesson } }) => {
  // Only the page that started this thread can write to it, and a browser
  // gives what it writes no origin, or the page's own.
  if (origin && origin !== self.location.origin) return;
  self.postMessage({ id, ...(await answerTo(source, lesson)) });
};
