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
async function askedOnce(source, lesson) {
  try {
    if (!check) await ready();
  } catch {
    return { failed: "load" };
  }
  try {
    return { answer: check(source, lesson) };
  } catch {
    // An instance that stopped part way is not asked again.
    check = null;
    return { failed: "stopped" };
  }
}

/** The same, and **a check that stops part way is made once more**, by a new
 * instance. WebKit on Linux stops about one first check in 400, where the
 * program gives it no cause, and the same check made again answers
 * (ADR-0452). A program that does stop the compiler stops it both times. */
async function answerTo(source, lesson) {
  const said = await askedOnce(source, lesson);
  return said.failed === "stopped" ? askedOnce(source, lesson) : said;
}

self.onmessage = async ({ origin, data: { id, source, lesson } }) => {
  // Only the page that started this thread can write to it, and a browser
  // gives what it writes no origin, or the page's own.
  if (origin && origin !== self.location.origin) return;
  self.postMessage({ id, ...(await answerTo(source, lesson)) });
};
