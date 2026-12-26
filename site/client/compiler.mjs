// **The compiler, loaded** (ADR-0448): `compiler/pw-playground`, which is
// `pw-core` and `pw-render` built for wasm. The site's build runs it in Node,
// and a reader's browser runs the same file.

/** From the module's instance: `check(source, shown)`, what `pw check` says
 * of one whole program; and with `shown`, the values its first page shows by
 * name, that page as a server first sends it. */
export function checker({ pw_alloc, pw_free, pw_check, memory }) {
  const give = (text) => {
    const bytes = new TextEncoder().encode(text);
    const at = pw_alloc(bytes.length);
    new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
    return [at, bytes.length];
  };
  return (source, shown) => {
    const answer = BigInt.asUintN(64, pw_check(...give(source), ...give(shown ? JSON.stringify(shown) : "")));
    const [at, length] = [Number(answer >> 32n), Number(answer & 0xffffffffn)];
    const said = JSON.parse(new TextDecoder().decode(new Uint8Array(memory.buffer, at, length)));
    pw_free(at, length);
    return said;
  };
}
