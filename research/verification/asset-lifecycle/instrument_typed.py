"""Add observation-only hooks to exactly the pinned TLA-ts source.

The CLI's -dump option disables typed search. Observe decoded queue entries
instead, and attest to acceptance only where check.ts adopts the typed result.
The hooks are local to this experiment, not an upstream fix.
"""
import hashlib
import sys
from pathlib import Path


def replace_once(source, old, new):
    if source.count(old) != 1:
        raise ValueError(f"instrumentation anchor did not match exactly once: {old!r}")
    return source.replace(old, new, 1)


def instrument(check, tier):
    # Attest at the point of acceptance, not merely a successful compilation.
    # A typed counterexample can be rejected during ordinary replay.
    check = replace_once(check, "  const typedChecks =",
        '  const plerisEvidence = typeof process !== "undefined" && process.env.PLERIS_TYPED_EVIDENCE;\n'
        '  const typedChecks =')
    check = replace_once(check, "    if (finalPostcondition) return finalPostcondition;\n    return {",
        '    if (finalPostcondition) return finalPostcondition;\n'
        '    if (plerisEvidence) console.log("PLERIS_ENGINE typed");\n'
        '    return {')
    check = replace_once(check, "      if (violating && violated) {\n        const found =",
        '      if (violating && violated) {\n'
        '        if (plerisEvidence) console.log("PLERIS_ENGINE typed");\n'
        '        const found =')
    check = replace_once(check, "  const onInitialProgress = isTypedInitialReported",
        '  if (plerisEvidence && options.maxSetSize !== undefined && typed === undefined)\n'
        '    console.log("PLERIS_ENGINE ordinary");\n'
        '  const onInitialProgress = isTypedInitialReported')

    tier = replace_once(tier, "  compareValues,\n  createFunction,",
        "  compareValues,\n  formatValue,\n  createFunction,")
    tier = replace_once(tier, "  if (useFastSuccessor) {\n    const isDeadlockChecked",
        """  // Capture actual expanded, decoded queue entries (one worker only).
  // Keep a fresh buffer per attempt: a deoptimized attempt emits nothing.
  const plerisCapture = typeof process !== "undefined" &&
    process.env.PLERIS_TYPED_EVIDENCE === "states";
  if (plerisCapture && check.workers !== 1) throw new Error("Pleris requires one worker");
  const plerisReaders = plerisCapture
    ? program.variableTypes.map((type) => createValueReader(type, program.plains))
    : undefined;
  const plerisStates: string[] = [];
  const plerisObserve = (state: Plain[]) => {
    if (plerisReaders === undefined) return;
    plerisStates.push(JSON.stringify(Object.fromEntries(
      environment.variables.map((name, index) =>
        [name, formatValue(plerisReaders[index](state[index]), true, true)]),
    )));
  };
  if (useFastSuccessor) {
    const isDeadlockChecked""")
    tier = replace_once(tier, "      const state = decodeState(reader);\n      if (isFingerprintedOnRead)",
        "      const state = decodeState(reader);\n"
        "      if (plerisCapture) plerisObserve(state);\n"
        "      if (isFingerprintedOnRead)")
    tier = replace_once(tier, "      const state = readState();\n      expanding.state = state;",
        "      const state = readState();\n"
        "      if (plerisCapture) plerisObserve(state);\n"
        "      expanding.state = state;")
    tier = replace_once(tier, "  if (lasso === undefined) {\n    return getResult(0,",
        """  if (lasso === undefined) {
    if (plerisCapture) {
      if (plerisStates.length !== statistics.distinct)
        throw new Error("Pleris typed state capture incomplete");
      for (const state of plerisStates) console.log("PLERIS_TYPED_STATE " + state);
    }
    return getResult(0,""")
    return check, tier


def main():
    root = Path(sys.argv[1]) / "packages/tla-ts/src"
    check, tier = root / "check.ts", root / "typed-tier.ts"
    patched = instrument(check.read_text(), tier.read_text())
    for path, content in zip((check, tier), patched, strict=True):
        path.write_text(content)
        print(path.name, "instrumented SHA-256", hashlib.sha256(path.read_bytes()).hexdigest())


if __name__ == "__main__":
    main()
