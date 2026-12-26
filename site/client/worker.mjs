// The compiler on a thread of its own, so that a check never holds up a key.
// It loads when the first program is sent, which is when a reader first
// touches one.

import { checker } from "./compiler.mjs";

const loaded = WebAssembly.instantiateStreaming(fetch(new URL("./pleris.wasm", import.meta.url))).then(({ instance }) => checker(instance.exports));

self.onmessage = async ({ data: { id, source, shown } }) => {
  try {
    self.postMessage({ id, answer: (await loaded)(source, shown) });
  } catch (error) {
    self.postMessage({ id, failed: String(error) });
  }
};
