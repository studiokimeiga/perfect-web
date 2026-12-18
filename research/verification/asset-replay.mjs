// Run with Node from the repository toolchain. One declaration, one hash.
// Keep generation identity separate from the hash even across delayed cleanup.
import expected from "./asset-replay.json" with { type: "json" };

function replay(resolveByHash) {
  const rows = new Map();
  const stored = new Set();
  const trace = [];
  function record(after) {
    const refs = Array.from(rows, ([id, generation]) => id + ":" + generation);
    trace.push({ after, refs, stored: [...stored] });
  }

  let live = "old";
  stored.add(live);
  rows.set(1, live);
  record("publish");
  rows.set(2, live);
  record("share");
  rows.delete(2);
  record("dropCopy");
  rows.delete(1);
  const captured = live;
  live = null;
  record("retire");

  live = "new";
  stored.add(live);
  rows.set(2, live);
  record("republish");
  stored.delete(resolveByHash ? live : captured);
  record("collect");
  return trace;
}

// The control must disagree specifically on the payloads after cleanup.
function changedField(step, reference) {
  return ["after", "refs", "stored"].find(
    field => JSON.stringify(step[field]) !== JSON.stringify(reference[field]),
  );
}

function mismatch(trace) {
  if (trace.length !== expected.length) return "incomplete replay";
  for (const [i, step] of trace.entries()) {
    const field = changedField(step, expected[i]);
    if (field) return step.after + "." + field;
  }
  return null;
}

const failure = mismatch(replay(false));
if (failure) throw new Error("captured generation failed at " + failure);
if (mismatch(replay(true)) !== "collect.stored") {
  throw new Error("expected cleanup by hash to fail at collect.stored");
}
