import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";

const [artifacts, oraclePath, manifestPath] = process.argv.slice(2);
const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const inputs = [];
const expected = new Map();
function integer(s) {
  const v = BigInt(s);
  return v >= -9007199254740992n && v <= 9007199254740992n ? Number(v) : v;
}
for (const line of readFileSync(oraclePath, "utf8").trimEnd().split("\n")) {
  const [kind, ...fields] = line.split("\t");
  if (kind === "I") {
    assert.equal(fields.length, 3);
    assert.ok(fields[0] === "true" || fields[0] === "false");
    inputs.push([fields[0] === "true", integer(fields[1]), integer(fields[2])]);
  } else if (kind === "O") {
    assert.equal(fields.length, 2);
    assert.ok(!expected.has(fields[0]));
    expected.set(fields[0], fields[1]);
  } else {
    throw new Error("unknown oracle record: " + line);
  }
}
assert.equal(inputs.length, 338);
assert.equal(expected.size, 44);
assert.deepEqual(Object.keys(manifest).sort(), [...expected.keys()].sort());
let calls = 0;
let traps = 0;
for (const [name, marks] of expected) {
  assert.equal(marks.length, inputs.length);
  const bytes = readFileSync(join(artifacts, name + ".mjs"));
  assert.equal(createHash("sha256").update(bytes).digest("hex"), manifest[name]);
  // Execute exactly the admitted bytes, rather than loading a potentially
  // changed filename or a re-rendering of the instructions.
  const mod = await import("data:text/javascript;base64," + bytes.toString("base64"));
  assert.deepEqual(Object.keys(mod), ["run"]);
  for (let i = 0; i < inputs.length; i++) {
    let mark;
    try {
      const result = mod.run(...inputs[i]);
      assert.equal(typeof result, "boolean");
      mark = result ? "T" : "F";
    } catch (error) {
      if (!(error instanceof Error) || error.message !== "trap: Int overflow") throw error;
      mark = "!";
      traps++;
    }
    assert.equal(mark, marks[i], name + " at input " + i);
    calls++;
  }
}
assert.equal(calls, 44 * 338);
assert.ok(traps > 0);
console.log(calls + " exact emitted JavaScript calls agree with Lean, including " + traps + " overflow traps");
