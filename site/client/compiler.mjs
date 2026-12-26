// **The compiler, loaded** (ADR-0448): `compiler/pw-playground`, which is
// `pw-core` and `pw-render` built for wasm. The site's build runs it in Node,
// and a reader's browser runs the same file.

// A byte order mark is a character of the text it begins, as it is on a server.
const text = new TextDecoder("utf-8", { ignoreBOM: true });

/** Puts `value` in room that `alloc` gives in `memory`: where, and how long. */
function put({ memory }, alloc, value) {
  const bytes = new TextEncoder().encode(value);
  const at = alloc(bytes.length);
  new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
  return [at, bytes.length];
}

/** An argument as WebAssembly takes it, by its type; and an answer, read.
 * A string is where it is and how long, and one that is answered is at the
 * address answered (the Component Model's Canonical ABI). */
const GIVEN = {
  Text: (value, own) => put(own, (length) => own.cabi_realloc(0, 0, 1, length), value),
  Int: (value) => [BigInt(value)],
  Bool: (value) => [Number(value)],
};
const ANSWERED = {
  Text: (at, { memory }) => text.decode(new Uint8Array(memory.buffer, ...new Uint32Array(memory.buffer, at, 2))),
  Int: String,
  Bool: Boolean,
};

/** **What a page works out, worked out**: the one function that `code`
 * exports. The compiler made it. It imports nothing, and it ends. */
function answerOf(code, { args, result }) {
  const own = new WebAssembly.Instance(new WebAssembly.Module(code)).exports;
  const name = Object.keys(own).find((n) => n.includes("#") && !n.startsWith("cabi_post_"));
  return ANSWERED[result](own[name](...args.flatMap(([type, value]) => GIVEN[type](value, own))), own);
}

/** From the module, compiled: `check(source, lesson)`, what `pw check` says of
 * one whole program; and with a lesson, `{ program, given }`, its first page
 * as a server first sends it, or what it `needs` that only a server has.
 * `given` is what the server of the lesson's own `program` has, by name. */
export async function checker(module) {
  const read = (at, length) => text.decode(new Uint8Array(own.memory.buffer, at, length));
  const run = (code, codeLength, call, callLength) => {
    try {
      const answer = answerOf(new Uint8Array(own.memory.buffer, code, codeLength).slice(), JSON.parse(read(call, callLength)));
      const [at, length] = put(own, own.pw_alloc, JSON.stringify(answer));
      return (BigInt(at) << 32n) | BigInt(length);
    } catch {
      // It stopped part way: a page without its value is not drawn.
      return 0n;
    }
  };
  const { exports: own } = await WebAssembly.instantiate(module, { host: { run } });
  const give = (value) => put(own, own.pw_alloc, value);
  return (source, lesson) => {
    const answer = BigInt.asUintN(64, own.pw_check(...give(source), ...give(lesson ? JSON.stringify(lesson) : "")));
    const [at, length] = [Number(answer >> 32n), Number(answer & 0xffffffffn)];
    const said = JSON.parse(read(at, length));
    own.pw_free(at, length);
    return said;
  };
}
