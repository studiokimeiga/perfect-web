#!/usr/bin/env python3
"""Mutation controls for ADR-0413: a page that talks to no
server starts a runtime with no server's code in it.

Each mutant undoes one piece:
- the decision: each thing it asks of a manifest and of the table, each answer,
  each recovery, and the order it asks in;
- the runtime: a guard that keeps a server's code out, the page's use of the
  decision, the source's flag;
- the packaging: the flag's replacing, the tree shaking, what it writes;
- what the page reports about itself (ADR-0430): dropped from each runtime
  of a production build and kept where a suite asks, labeled, and doing
  none of the runtime's work;
- the host: which page runs on the device, what its document asks for, what
  its policy allows, what a build must say and hold;
- the suite: what makes a production build one of this runtime.

A mutant of the decision must fail `decision-agreement.test.mjs`, of the packaging
or a guard `optimize-assets.test.mjs` (or `host-plan.test.mjs`), of the host
`tests::page_bundle::` or the production document's test, and of the page's use
`e2e/device-runtime.spec.mjs` in Chromium against a production build, and of
what a block keeps `e2e/nested-blocks.spec.mjs` against a production build of
the demos.

Run from the repository root. Its mutants run in three parts, each a
recipe's (the owner's grant of 2026-11-17, CI faster with no gate given up;
ADR-0359, amended): `just e14-device-runtime` the tests, part 1 and
`own_rows_mutations.py`, `just e14-device-runtime-2` part 2 and
`just e14-device-runtime-3` part 3, each `--part i/3` (`mutation_parts.py`);
with no part, every mutant. A part takes the baseline of each suite its
mutants run, before any of them counts, and builds again from the restored
source what its suites built from a mutant.
The source is restored after every mutant, whatever happens.
"""

import os
import pathlib
import re
import signal
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_parts  # noqa: E402 - after the path, as the scripts beside it
PACKAGING = ROOT / "spikes/own-renderer/optimize-assets.mjs"
SERVER = ROOT / "spikes/own-renderer/server/src/main.rs"
CSP = ROOT / "spikes/own-renderer/server/src/csp.rs"
RUNTIME = ROOT / "spikes/own-renderer/public/pw-runtime.mjs"
HOSTS = ROOT / "spikes/own-renderer/host-metadata.mjs"

# How long one command may run; past it, the run counts as failing.
BOUND = 900

CODE = """    const code = !captures && capture
      ? 9
      : !/^\\+?0*2$/.test(scheme)
        ? 2
        : !/^\\+?0*1$/.test(abi)
          ? 3
          : !known.has(`${handler}|${capture}`)
            ? 4
            : told && scope !== "public" && scope !== told[3]
              ? 5
              : told && schema !== told[2]
                ? 6
                : 0;
"""


def reordered(*order):
    """The decision's questions, asked in `order` (each a code)."""
    question = {
        9: "!captures && capture",
        2: "!/^\\+?0*2$/.test(scheme)",
        3: "!/^\\+?0*1$/.test(abi)",
        4: "!known.has(`${handler}|${capture}`)",
        5: 'told && scope !== "public" && scope !== told[3]',
        6: "told && schema !== told[2]",
    }
    return "    const code = " + " : ".join(f"{question[c]} ? {c}" for c in order) + " : 0;\n"


# (what, suite, file, anchor, replacement)
MUTANTS = [
    # -- the decision
    ("a `#` line of the table is a handler", "decision", RUNTIME,
     'const known = new Set(lines.filter((l) => l && l[0] !== "#")', "const known = new Set(lines.filter((l) => l)"),
    ("an empty line of the table is a handler", "decision", RUNTIME,
     'const known = new Set(lines.filter((l) => l && l[0] !== "#")', 'const known = new Set(lines.filter((l) => l[0] !== "#")'),
    ("a handler that captures nothing is not known", "decision", RUNTIME,
     '.map((l) => (l.includes("|") ? l : `${l}|`)));', ".map((l) => l));"),
    ("a line that begins as this page's is this page's", "decision", RUNTIME,
     "const told = lines.find((l) => l.startsWith(`#page|${page}|`))?.split(\"|\");",
     "const told = lines.find((l) => l.startsWith(`#page|${page}`))?.split(\"|\");"),
    ("no bytes under a schema is not malformed", "decision", RUNTIME,
     "    const code = !captures && capture\n      ? 9\n", "    const code = false\n      ? 9\n"),
    ("no bytes is malformed under any schema", "decision", RUNTIME,
     "    const code = !captures && capture\n      ? 9\n", "    const code = !captures\n      ? 9\n"),
    ("any scheme is understood", "decision", RUNTIME,
     "      : !/^\\+?0*2$/.test(scheme)\n", "      : false\n"),
    ("only a bare 2 is the scheme", "decision", RUNTIME,
     "      : !/^\\+?0*2$/.test(scheme)\n", '      : scheme !== "2"\n'),
    ("a scheme that begins with 2 is understood", "decision", RUNTIME,
     "      : !/^\\+?0*2$/.test(scheme)\n", "      : !/^\\+?0*2/.test(scheme)\n"),
    ("a scheme with a sign is not understood", "decision", RUNTIME,
     "      : !/^\\+?0*2$/.test(scheme)\n", "      : !/^0*2$/.test(scheme)\n"),
    ("any ABI is supported", "decision", RUNTIME,
     "        : !/^\\+?0*1$/.test(abi)\n", "        : false\n"),
    ("only a bare 1 is the ABI", "decision", RUNTIME,
     "        : !/^\\+?0*1$/.test(abi)\n", '        : abi !== "1"\n'),
    ("an ABI with a sign is not supported", "decision", RUNTIME,
     "        : !/^\\+?0*1$/.test(abi)\n", "        : !/^0*1$/.test(abi)\n"),
    ("an unknown handler attaches", "decision", RUNTIME,
     "          : !known.has(`${handler}|${capture}`)\n", "          : false\n"),
    ("a handler is known by its name, whatever it captures", "decision", RUNTIME,
     "          : !known.has(`${handler}|${capture}`)\n",
     "          : ![...known].some((k) => k.startsWith(`${handler}|`))\n"),
    ("a wider scope attaches", "decision", RUNTIME,
     '            : told && scope !== "public" && scope !== told[3]\n', "            : false\n"),
    ("a public manifest is held to the page's scope", "decision", RUNTIME,
     '            : told && scope !== "public" && scope !== told[3]\n', "            : told && scope !== told[3]\n"),
    ("the page's own scope is refused", "decision", RUNTIME,
     '            : told && scope !== "public" && scope !== told[3]\n', '            : told && scope !== "public"\n'),
    ("told nothing, a scope is still compared", "decision", RUNTIME,
     '            : told && scope !== "public" && scope !== told[3]\n',
     '            : scope !== "public" && scope !== told?.[3]\n'),
    ("another document attaches", "decision", RUNTIME,
     "              : told && schema !== told[2]\n", "              : false\n"),
    ("told nothing, a document is still compared", "decision", RUNTIME,
     "              : told && schema !== told[2]\n", "              : schema !== told?.[2]\n"),
    ("the scheme is asked before the bytes", "decision", RUNTIME, CODE, reordered(2, 9, 3, 4, 5, 6)),
    ("the ABI is asked before the scheme", "decision", RUNTIME, CODE, reordered(9, 3, 2, 4, 5, 6)),
    ("the handler is asked before the ABI", "decision", RUNTIME, CODE, reordered(9, 2, 4, 3, 5, 6)),
    ("the scope is asked before the handler", "decision", RUNTIME, CODE, reordered(9, 2, 3, 5, 4, 6)),
    ("the document is asked before the scope", "decision", RUNTIME, CODE, reordered(9, 2, 3, 4, 6, 5)),
    ("every answer attaches", "decision", RUNTIME,
     "    return { attach: code === 0, recovery, code };", "    return { attach: true, recovery, code };"),
    ("a private slot is refetched", "decision", RUNTIME,
     '    const recovery = construct === "private"\n      ? "rerender-private-slot"\n',
     '    const recovery = construct === "private"\n      ? "refetch-region"\n'),
    ("a pending command is refetched", "decision", RUNTIME,
     '      : construct === "command"\n        ? "retry-interaction"\n',
     '      : construct === "command"\n        ? "refetch-region"\n'),
    ("an open resource is refetched", "decision", RUNTIME,
     '        : construct === "resource"\n          ? "reject-irrecoverable"\n',
     '        : construct === "resource"\n          ? "refetch-region"\n'),
    ("a region of private state is refetched", "decision", RUNTIME,
     '          : scope === "public"\n            ? "refetch-region"\n            : "rerender-private-slot";\n',
     '          : "refetch-region";\n'),
    # -- the page's use of it
    ("a device page decides nothing", "browser", RUNTIME,
     "  decide = decider(lines, PAGE);\n",
     '  decide = () => ({ attach: true, recovery: "reload", code: 0 });\n'),
    ("a device page's table is not heard", "browser", RUNTIME,
     '  const lines = heardTable(\n',
     '  const lines = ((t) => t.split("\\n"))(\n'),
    ("a device page's decision is another page's", "browser", RUNTIME,
     "  decide = decider(lines, PAGE);\n",
     '  decide = decider(lines, "another");\n'),
    # -- which rows changed
    ("every render morphs the whole block", "browser", RUNTIME,
     "    if (before && rowsMade(r, before, html, inserted)) return inserted;\n", ""),
    ("what a block rendered outlives its anchor", "nested", RUNTIME,
     "    const before = lastRendered.get(r.start);\n    lastRendered.set(r.start, html);\n",
     "    const before = (globalThis.kept ??= new Map()).get(id);\n    globalThis.kept.set(id, html);\n"),
    ("a block taken away this pass is rendered", "nested", RUNTIME,
     "  if (!r?.start?.isConnected) return [];\n", "  if (!r?.start) return [];\n"),
    ("a box in a row left alone is left", "browser", RUNTIME,
     '    if (after && before && box.checked !== box.hasAttribute("checked")) box.checked = !box.checked;\n', ""),
    ("a box the page ticked is not looked for", "browser", RUNTIME,
     'querySelectorAll("input:checked:not(:default),input:not(:checked):default")', 'querySelectorAll("input:not(:checked):default")'),
    ("a box the page unticked is not looked for", "browser", RUNTIME,
     'querySelectorAll("input:checked:not(:default),input:not(:checked):default")', 'querySelectorAll("input:checked:not(:default)")'),
    ("a box before the block is written", "browser", RUNTIME,
     '    if (after && before && box.checked !== box.hasAttribute("checked")) box.checked = !box.checked;\n',
     '    if (before && box.checked !== box.hasAttribute("checked")) box.checked = !box.checked;\n'),
    ("a box after the block is written", "browser", RUNTIME,
     '    if (after && before && box.checked !== box.hasAttribute("checked")) box.checked = !box.checked;\n',
     '    if (after && box.checked !== box.hasAttribute("checked")) box.checked = !box.checked;\n'),
    ("a block that can show a box is not looked over", "browser", RUNTIME,
     "  if (!now.boxes) return true;\n", "  return true;\n"),
    ("a block's boxes are read from nothing", "browser", RUNTIME,
     "PW_VIEWS || /<input[\\s>/]/i.test(JSON.stringify(parts.blocks[id]))", "PW_VIEWS"),
    ("a new row is taken for the first", "contract", RUNTIME,
     "  return b.map((row) => at.get(row.key) ?? -1);\n", "  return b.map((row) => at.get(row.key) ?? 0);\n"),
    ("a new row counts among those that stay", "contract", RUNTIME,
     "    if (value < 0) return;\n", ""),
    ("only the shortest run stays", "contract", RUNTIME,
     "  for (let i = tails.length > 0 ? tails[tails.length - 1] : -1; i >= 0; i = before[i]) out.add(i);\n",
     "  for (let i = tails.length > 0 ? tails[0] : -1; i >= 0; i = before[i]) out.add(i);\n"),
    ("a row out of place is left there", "rows", RUNTIME,
     "      if (!still.has(i)) moveNodes(parent, between(nodes[0], nodes[1]), anchor);\n", ""),
    ("a row that went stays", "rows", RUNTIME,
     "    rowGone(shown.get(row.key));\n", ""),
    ("when no row stays they all do", "rows", RUNTIME,
     "    else rowsAllGone(range);\n", ""),
    ("a row changed in place is left", "rows", RUNTIME,
     "    if (a[i] !== b[i] && rowDiffers(a[i], b[i])) changed.push([shown.get(b[i].key), b[i], a[i]]);\n", ""),
    ("a row changed and moved is left", "rows", RUNTIME,
     "    if (old && old !== row && rowDiffers(old, row)) changed.push([shown.get(row.key), row, old]);\n", ""),
    ("new rows go in at the end", "rows", RUNTIME,
     "      parent.insertBefore(content, anchor);\n", "      parent.insertBefore(content, range.end);\n"),
    ("a new row among others goes in at the end", "rows", RUNTIME,
     "      rowPut(parent, nodes, anchor);\n", "      rowPut(parent, nodes, range.end);\n"),
    ("a new row is parsed", "rows", RUNTIME,
     "  return (PW_PLANS && plan && rows.every((row) => row.holes) && rowsPlanned(rows, plan, shown, inserted)) || rowsParsed(rows, shown, inserted);\n",
     "  return rowsParsed(rows, shown, inserted);\n"),
    # Each row where it was, any new ones after them; no row staying
    # (ADR-0432).
    ("rows added after those kept go in before them", "rows", RUNTIME,
     "  if (b.length > kept) range.end.parentNode.insertBefore(rowsNew(b.slice(kept), plan, shown, inserted), range.end);\n",
     "  if (b.length > kept) range.end.parentNode.insertBefore(rowsNew(b.slice(kept), plan, shown, inserted), range.start.nextSibling);\n"),
    ("rows added after those kept are not put in", "rows", RUNTIME,
     "  if (b.length > kept) range.end.parentNode.insertBefore(rowsNew(b.slice(kept), plan, shown, inserted), range.end);\n", ""),
    ("rows added after those kept are all the rows", "rows", RUNTIME,
     "rowsNew(b.slice(kept), plan, shown, inserted)", "rowsNew(b, plan, shown, inserted)"),
    ("a row kept is taken for one out of place", "rows", RUNTIME,
     "  while (kept < a.length && kept < b.length && a[kept].key === b[kept].key) kept++;\n",
     "  while (kept < a.length && kept < b.length && a[kept].key === b[kept].key && kept < 1) kept++;\n"),
    ("rows kept are compared past those that are not", "rows", RUNTIME,
     "  while (kept < a.length && kept < b.length && a[kept].key === b[kept].key) kept++;\n",
     "  while (kept < a.length && kept < b.length) kept++;\n"),
    ("rows where they were are looked for and placed", "rows", RUNTIME,
     "  if (kept < a.length) {\n", "  if (kept < a.length || b.length > 0) {\n"),
    ("a list replaced is looked for and placed", "rows", RUNTIME,
     "    if (places.some((p) => p >= 0)) return rowsPlaced(", "    if (places) return rowsPlaced("),
    ("a list the block did not hold is parsed with it", "rows", RUNTIME,
     "    const later = !PW_PLANS ? [] : html.lists.filter((list) => list.part !== id && list.rows.length > 0 && list.of && planOf(list.of) && !before?.lists.some((b) => b.part === list.part));\n",
     "    const later = [];\n"),
    ("a list that is its own block is rewritten the first time", "rows", RUNTIME,
     "      if (rowsMade(r, { strs: html.strs, lists: [{ part: id, rows: [] }] }, html, inserted)) return inserted;\n", ""),
    # The host's to say: run 42825062947 found the rows' suite blind to it,
    # a page the device runs rendering what its build planned.
    ("a list that is its own block is not rendered again", "host", SERVER,
     "            Some(\"conditional\" | \"match\" | \"instance\" | \"each\")\n",
     "            Some(\"conditional\" | \"match\" | \"instance\")\n"),
    ("a changed row is morphed", "rows", RUNTIME,
     "    if (!plan || !row.holes || !old.holes) return true;\n", "    return true;\n"),
    # A row the document holds is set by its holes (ADR-0420, decision 6).
    ("a row the document holds is morphed", "rows", RUNTIME,
     "    if (found) nodes[2] = holesFound(nodes, plan) ?? undefined;\n", ""),
    ("text holding an escape is read back as written", "rows", RUNTIME,
     '  if (!/[&\\r\\0]/.test(text)) return text;\n', '  if (!/[\\r\\0]/.test(text)) return text;\n'),
    ("text holding a return is read back as written", "rows", RUNTIME,
     '  if (!/[&\\r\\0]/.test(text)) return text;\n', '  if (!/[&\\0]/.test(text)) return text;\n'),
    ("text holding a NUL is read back as written", "rows", RUNTIME,
     '  if (!/[&\\r\\0]/.test(text)) return text;\n', '  if (!/[&\\r]/.test(text)) return text;\n'),
    # What a row's handlers capture, held for the row a plan made or set
    # (ADR-0427).
    ("a row a plan made holds no captures for its press", "rows", RUNTIME,
     '      if (plan.kinds[h] === "event") n[ROW_OF] = nodes;\n',
     '      if (plan.kinds[h] === "event") continue;\n'),
    ("what a row the plan set captures does not follow it", "rows", RUNTIME,
     "    nodes[3] = row;\n", ""),
    ("a row whose handlers capture is compared by its holes alone", "rows", RUNTIME,
     "  if (row.capturing) return true;\n", ""),
    ("a handler's element the plan takes over keeps its captured text", "rows", RUNTIME,
     '  el.removeAttribute("data-pw-captures");\n', ""),
    ("a handler's element the plan takes over holds no captures for its press", "rows", RUNTIME,
     "  el[ROW_OF] = nodes;\n", ""),
    ("a row the plan takes over is not taken over", "rows", RUNTIME,
     '    if (found) plan.kinds.forEach((kind, h) => kind === "event" && capturesHeld(nodes[2][h], nodes));\n', ""),
    ("a press reads no captures a plan holds", "rows", RUNTIME,
     '      captures: JSON.parse(el.dataset.pwCaptures ?? (PW_PLANS ? heldCaptures(el) : undefined) ?? "{}"),\n',
     '      captures: JSON.parse(el.dataset.pwCaptures ?? "{}"),\n'),
    # A planned row's holes, found by their siblings and computed alone
    # (ADR-0427).
    ("a hole is found among the wrong siblings", "rows", RUNTIME,
     "        for (let k = path[d]; k > 0; k--) n = n.nextSibling;\n",
     "        for (let k = path[d]; k > 1; k--) n = n.nextSibling;\n"),
    ("a row's text hole holds nothing", "rows", RUNTIME,
     '      else if (q.part === "text") holes[h] = raws[h] = needText(env, q.value);\n',
     '      else if (q.part === "text") holes[h] = raws[h] = "";\n'),
    ("a row's attribute is set empty", "rows", RUNTIME,
     "        raws[h] = [name, value];\n", '        raws[h] = [name, ""];\n'),
    ("a row's attribute hole is the same whatever its value", "rows", RUNTIME,
     '        holes[h] = `${name}="${value}"`;\n', "        holes[h] = name;\n"),
    ("a row's boolean attribute is never there", "rows", RUNTIME,
     '        raws[h] = present ? [q.name, ""] : null;\n', "        raws[h] = null;\n"),
    ("a row's boolean hole is the same whatever its value", "rows", RUNTIME,
     '        holes[h] = present ? q.name : "";\n', '        holes[h] = "";\n'),
    ("an element's handlers are a hole each", "rows", RUNTIME,
     '      while (p.body[i + 1]?.value?.part === "event" && p.body[i + 1].value.owner === c.value.owner) run.push(p.body[++i].value);\n',
     ""),
    # The packaging puts a page's own code in this call's one place
    # (ADR-0437) and refuses a runtime without it, a mutant that does not
    # build: the call stays, and what it makes is dropped, so the row is
    # written with no text by either code.
    ("a planned row's text is never written", "rows", RUNTIME,
     "      : (row) => (row.text ??= rowText(row.of, { ...row.env, computedValues: null }, row.others, row.key)),\n",
     '      : (row) => (row.text ??= (rowText(row.of, { ...row.env, computedValues: null }, row.others, row.key), "")),\n'),
    ("an attribute that needs reading back is set as written", "rows", RUNTIME,
     "  return value === null ? undefined : value === raw[1] ? raw : [raw[0], value];\n",
     "  return value === null ? undefined : raw;\n"),
    # A path cut once (ADR-0427).
    ("a path's head is cut a name long", "rows", RUNTIME,
     '        heads: segments.map((_, cut) => segments.slice(0, cut).join(".")),\n',
     '        heads: segments.map((_, cut) => segments.slice(0, cut + 1).join(".")),\n'),
    ("a path's tail is cut a name short", "rows", RUNTIME,
     '        tails: segments.map((_, rest) => segments.slice(rest).join(".")),\n',
     '        tails: segments.map((_, rest) => segments.slice(rest + 1).join(".")),\n'),
    ("what a hole escaped is set escaped", "rows", RUNTIME,
     "  return text.replace(/&(?:amp|lt|gt|quot|#39|#96);/g, (m) => ESCAPED[m])", "  return text"),
    ("a hole's line break is set as written", "rows", RUNTIME,
     '.replace(/\\r\\n?/g, "\\n").replaceAll("\\0", nul);\n', '.replaceAll("\\0", nul);\n'),
    ("a hole's NUL is set", "rows", RUNTIME,
     '.replace(/\\r\\n?/g, "\\n").replaceAll("\\0", nul);\n', '.replace(/\\r\\n?/g, "\\n");\n'),
    ("a planned row's text is set as it was before it was escaped", "rows", RUNTIME,
     '    node.data = /[\\r\\0]/.test(raw) ? raw.replace(/\\r\\n?/g, "\\n").replaceAll("\\0", "") : raw;\n',
     '    node.data = raw;\n'),
    ("a row whose holes changed is left", "rows", RUNTIME,
     "  for (let h = 0; h < row.holes.length; h++) if (old.holes[h] !== row.holes[h]) return true;\n", ""),
    ("a field's value does not follow its plan", "rows", RUNTIME,
     '    node.value = now?.[0] === "value" ? now[1] : "";\n', ""),
    # A row's computed values (ADR-0424).
    ("a row's computed value is not computed", "rows", RUNTIME,
     "        const computes = rowComputes.get(whole);\n        if (computes) return computes(e);\n", ""),
    ("the module's rows are not given to the renderer", "rows", RUNTIME,
     "      if (parts.rowsComputed) renderer.rowsComputed(module.rows ?? {}, parts.rowsComputed);\n", ""),
    ("a kept row's computed values are not computed again", "rows", RUNTIME,
     "    if (!moved) return true;\n", "    return true;\n"),
    ("what a row's computed value reads is its markup's", "rows", RUNTIME,
     "          const at = e.computedReads ? { ...e, reads: e.computedReads } : e;\n", "          const at = e;\n"),
    ("a kept row's text is written again", "rows", RUNTIME,
     "      const row = old && holdsStill(old, item, e, p) ? old : rowOf(p, e, others, item, key);\n",
     "      const row = rowOf(p, e, others, item, key);\n"),
    ("a row whose value changed is kept", "rows", RUNTIME,
     "    if (!same(row.item, item)) return false;\n", ""),
    ("a row that read the page is kept", "rows", RUNTIME,
     "    for (const [name, value] of row.reads) if (!unmoved(e.page.get(name), value)) return false;\n", ""),
    ("what a row reads is not noted", "rows", RUNTIME,
     "    if (!PW_SERVER && e.reads) e.reads.set(key, e.page.get(key));\n", ""),
    ("a press on a row's element is not heard", "rows", RUNTIME,
     "    if (owner === undefined) continue;\n    let stop = false;\n", "    if (owner === undefined || el.closest(\"tr\")) continue;\n    let stop = false;\n"),
    ("a handler that stops does not", "rows", RUNTIME,
     '      stop ||= modifiers.includes("stop");\n', ""),
    ("an event that stays on its target rises", "rows", RUNTIME,
     "  for (const el of STAYS_ON_TARGET.has(e.type) ? [e.target] : e.composedPath()) {\n",
     "  for (const el of e.composedPath()) {\n"),
    ("what a row holds is indexed", "rows", RUNTIME,
     "        if (DELEGATED && !view) {\n", "        if (false && DELEGATED && !view) {\n"),
    # A planned row that is one element is its own anchor (ADR-0438).
    ("a row its own anchor is looked inside for the index", "rows", RUNTIME,
     "      if (DELEGATED && rowKeyOf(node) !== null) {\n", "      if (false) {\n"),
    ("a row's key on its element is read from no attribute", "rows", RUNTIME,
     '(node) => node[ROW_KEY] ?? node.getAttribute?.("data-pw-row") ?? null;', "(node) => node[ROW_KEY] ?? null;"),
    ("a plan's row is its fragment, not its element", "rows", RUNTIME,
     '  if (plan && p.row_anchor === "element") {\n    plan.found = ', '  if (false) {\n    plan.found = '),
    ("a plan's row its own anchor is cloned in its fragment", "rows", RUNTIME,
     "    plan.proto = plan.root = template.content.firstChild;\n", "    plan.root = template.content.firstChild;\n"),
    ("a row its own anchor is walked as from its fragment", "rows", RUNTIME,
     "    plan.paths = plan.paths.map((path) => path.slice(1));\n", ""),
    ("a row its own anchor is found by its plan as walked", "rows", RUNTIME,
     "    plan.found = { proto: plan.proto, paths: plan.paths };\n", "    plan.found = plan;\n"),
    ("a row a plan made is between comments though its element is its anchor", "rows", RUNTIME,
     "    if (plan.root) {\n      clone[ROW_KEY] = row.key;\n", "    if (false) {\n      clone[ROW_KEY] = row.key;\n"),
    ("a row a plan made as its own anchor holds no key", "rows", RUNTIME,
     "      clone[ROW_KEY] = row.key;\n", ""),
    ("a document's row that is its own anchor is not shown", "rows", RUNTIME,
     "    if (own?.startsWith(ofList)) {\n", "    if (false) {\n"),
    ("a row its own anchor is parsed as one between comments", "rows", RUNTIME,
     "    if (rowKeyOf(n) === row.key) {\n", "    if (false) {\n"),
    ("a row its own anchor is morphed as one between comments", "rows", RUNTIME,
     "    if (start === end) {\n      morphNode(start, parsed[at++], inserted);\n", "    if (false) {\n      morphNode(start, parsed[at++], inserted);\n"),
    ("a row the document holds as its own anchor holds no holes", "rows", RUNTIME,
     "  if (start === end) return holesFound([{ nextSibling: start }, start.nextSibling], plan.found);\n",
     "  if (start === end) return null;\n"),
    ("a row the document holds as its own anchor is found from the element after it", "rows", RUNTIME,
     "  if (start === end) return holesFound([{ nextSibling: start }, start.nextSibling], plan.found);\n",
     "  if (start === end) return holesFound([start, start.nextSibling], plan.found);\n"),
    ("a morph takes a row its own anchor for a loose element", "rows", RUNTIME,
     "    if (own !== null) {\n      items.push({ key: own, nodes: [nodes[i]], element: nodes[i] });\n",
     "    if (false) {\n      items.push({ key: own, nodes: [nodes[i]], element: nodes[i] });\n"),
    ("a morph keeps no row its own anchor", "rows", RUNTIME,
     "      if (o?.element && !used.has(o)) {\n", "      if (false) {\n"),
    # -- what keeps a server's code out
    ("the source's flag is off", "packaging", RUNTIME, "const PW_SERVER = true;", "const PW_SERVER = false;"),
    ("a read is asked for", "packaging", RUNTIME,
     "  if (PW_SERVER) readAgain(changed);\n", "  readAgain(changed);\n"),
    ("the subscription starts", "packaging", RUNTIME,
     "  if (PW_SERVER && parts.listens !== false) subscribe();\n", "  if (parts.listens !== false) subscribe();\n"),
    ("a stream is watched", "packaging", RUNTIME,
     "  if (PW_SERVER) watchStreams();\n", "  watchStreams();\n"),
    ("a command can be sent", "packaging", RUNTIME,
     "      command: !PW_SERVER ? null : async (component, args, how = {}) => {\n",
     "      command: async (component, args, how = {}) => {\n"),
    ("a press speculates", "packaging", RUNTIME,
     "  if (PW_SERVER && parts.speculation && !speculationModule && !speculationLoaded) {\n",
     "  if (parts.speculation && !speculationModule && !speculationLoaded) {\n"),
    ("a handler can navigate", "packaging", RUNTIME,
     "      navigate: !PW_SERVER ? null : (route, args) => navigate(route, args, done),\n",
     "      navigate: (route, args) => navigate(route, args, done),\n"),
    ("a link is followed in place", "packaging", RUNTIME,
     "if (PW_SERVER) document.addEventListener(\n  \"click\",\n  (e) => {\n    const a = parts.layout ? linkOf(e) : null;\n",
     "document.addEventListener(\n  \"click\",\n  (e) => {\n    const a = parts.layout ? linkOf(e) : null;\n"),
    ("back and forward are heard", "packaging", RUNTIME,
     "if (PW_SERVER) addEventListener(\n  \"popstate\",\n", "addEventListener(\n  \"popstate\",\n"),
    ("a load that this page began is heard", "packaging", RUNTIME,
     "if (PW_SERVER) addEventListener(\n  \"beforeunload\",\n", "addEventListener(\n  \"beforeunload\",\n"),
    ("the scroll is taken from the browser", "packaging", RUNTIME,
     'if (PW_SERVER && parts.layout && "scrollRestoration" in history)', 'if (parts.layout && "scrollRestoration" in history)'),
    ("the frame hook holds the frames", "packaging", RUNTIME,
     "if (PW_SERVER) window.__pwTestApply = applyFrame;\n", "window.__pwTestApply = applyFrame;\n"),
    ("the batch hook holds the batches", "packaging", RUNTIME,
     "if (PW_SERVER) window.__pwTestBatch = applyBatch;\n", "window.__pwTestBatch = applyBatch;\n"),
    # -- what a build's device pages use
    ("a value in a URL is not looked for", "packaging", PACKAGING,
     '    if (part.context === "url" || part.context === "style") out.PW_LINKS = true;\n', ""),
    ("a match is not looked for", "packaging", PACKAGING,
     '    if (part.part === "match") out.PW_MATCH = true;\n', ""),
    ("a view is not looked for", "packaging", PACKAGING,
     "      out.PW_VIEWS = true;\n", ""),
    ("a dialog is not looked for", "packaging", PACKAGING,
     '      if (/<dialog[\\s>]/i.test(chunk.value)) out.PW_DIALOGS = true;\n', ""),
    ("a view's own template is not read", "packaging", PACKAGING,
     "      if (view) walkParts(view.chunks, templates, visit, seen);\n", ""),
    ("what is inside a part is not read", "packaging", PACKAGING,
     "      if (inner) walkParts(inner, templates, visit, seen);\n", ""),
    ("a match's arms are not read", "packaging", PACKAGING,
     ", ...(part.arms ?? []).map((a) => a.body)]) {\n      if (inner) walkParts", "]) {\n      if (inner) walkParts"),
    ("a page a reader decides is read", "packaging", PACKAGING,
     "const onTheDevice = (plan) => plan.prerender === true && (plan.layout === undefined || plan.layout === null);\n",
     "const onTheDevice = (plan) => plan.layout === undefined || plan.layout === null;\n"),
    ("a page with a layout is read", "packaging", PACKAGING,
     "const onTheDevice = (plan) => plan.prerender === true && (plan.layout === undefined || plan.layout === null);\n",
     "const onTheDevice = (plan) => plan.prerender === true;\n"),
    ("a server's runtime keeps what only a device runs", "packaging", PACKAGING,
     "    const result = await transform(serverRuntimeSource(body.toString(\"utf8\")), {\n",
     "    const result = await transform(body.toString(\"utf8\"), {\n"),
    ("a list a plan makes is not looked for", "packaging", PACKAGING,
     '    if (part.part === "each" && part.key != null && part.body.every((c) => c.chunk === "static" || HOLES(c.value))) out.PW_PLANS = true;\n', ""),
    ("a list whose rows change shape is planned", "packaging", PACKAGING,
     '    if (part.part === "each" && part.key != null && part.body.every((c) => c.chunk === "static" || HOLES(c.value))) out.PW_PLANS = true;\n',
     '    if (part.part === "each" && part.key != null) out.PW_PLANS = true;\n'),
    ("an unkeyed list is planned", "packaging", PACKAGING,
     '    if (part.part === "each" && part.key != null && part.body.every((c) => c.chunk === "static" || HOLES(c.value))) out.PW_PLANS = true;\n',
     '    if (part.part === "each" && part.body.every((c) => c.chunk === "static" || HOLES(c.value))) out.PW_PLANS = true;\n'),
    ("a value the device keeps is not looked for", "packaging", PACKAGING,
     "  if (device.length > 0) out.PW_KEPT = true;\n", ""),
    ("a value kept past its first version is not looked for", "packaging", PACKAGING,
     "  if (device.some((held) => held.version !== 1)) out.PW_MIGRATES = true;\n", ""),
    ("a value kept at its first version is taken for a later one's", "packaging", PACKAGING,
     "some((held) => held.version !== 1)", "some((held) => held.version !== 0)"),
    ("an earlier version is read on every page", "packaging", RUNTIME,
     'const earlierNow = !PW_MIGRATES ? () => ({ state: "default" }) : function', "const earlierNow = function"),
    ("the migrations are waited for on every page", "packaging", RUNTIME,
     "  if (!PW_MIGRATES || !first.some(", "  if (!first.some("),
    ("an earlier build's save is put back on every page", "packaging", RUNTIME,
     "    const back = PW_MIGRATES && !again && crossed(", "    const back = !again && crossed("),
    ("a store that cannot be read is told of only where a value is past its first version", "browser", RUNTIME,
     '  unmigrated: "What this device kept did not load. Reload to keep your changes.",\n',
     '  unmigrated: PW_MIGRATES ? "What this device kept did not load. Reload to keep your changes." : "",\n'),
    ("a fragment is not looked for", "packaging", PACKAGING,
     "    if (plan.fragment) out.PW_FRAGMENT = true;\n", ""),
    ("an autofocus written is not looked for", "packaging", PACKAGING,
     '      if (/\\sautofocus[\\s=>/]/i.test(chunk.value)) out.PW_AUTOFOCUS = true;\n', ""),
    ("an autofocus a value decides is not looked for", "packaging", PACKAGING,
     '    if (part.name === "autofocus") out.PW_AUTOFOCUS = true;\n', ""),
    ("what the device keeps is read on every page", "packaging", RUNTIME,
     "  if (PW_KEPT) await readDevice();\n", "  await readDevice();\n"),
    ("what the device keeps is written on every page", "packaging", RUNTIME,
     "  if (PW_KEPT && kept && deviceHeld.has(name))", "  if (kept && deviceHeld.has(name))"),
    ("a fragment is bound on every page", "packaging", RUNTIME,
     "  if (PW_FRAGMENT && parts.fragment) bindFragment(parts.fragment);\n", "  if (parts.fragment) bindFragment(parts.fragment);\n"),
    ("autofocus is followed on every page", "packaging", RUNTIME,
     "  if (PW_AUTOFOCUS) followAutofocus();\n", "  followAutofocus();\n"),
    ("a build that cannot be read keeps nothing", "packaging", PACKAGING,
     "  if (text === null) return everything;\n",
     '  if (text === null) return { PW_LINKS: false, PW_MATCH: false, PW_VIEWS: false, PW_DIALOGS: false, PW_KEPT: false, PW_MIGRATES: false, PW_FRAGMENT: false, PW_AUTOFOCUS: false, PW_PLANS: false, PW_GRAPHS: false };\n'),
    ("every feature is always kept", "packaging", PACKAGING,
     "  const uses = await deviceFeatures(directory);\n",
     "  const uses = { PW_LINKS: true, PW_MATCH: true, PW_VIEWS: true, PW_DIALOGS: true, PW_KEPT: true, PW_MIGRATES: true, PW_FRAGMENT: true, PW_AUTOFOCUS: true, PW_PLANS: true, PW_GRAPHS: true };\n"),
    # -- the packaging
    ("the flag is not replaced", "packaging", PACKAGING,
     '.replaceAll("PW_SERVER", "false")', '.replaceAll("PW_SERVER", "true")'),
    ("what is unused stays", "packaging", PACKAGING,
     "    minify: true,\n    treeShaking: true,\n", "    minify: true,\n"),
    ("the device's runtime is not compressed", "packaging", PACKAGING,
     '  await writeFile(file + ".br", brotliCompressSync(Buffer.from(code), BR));\n', ""),
    ("the device's runtime is not gzipped", "packaging", PACKAGING,
     '  await writeFile(file + ".gz", gzipSync(Buffer.from(code), { level: 9, mtime: 0 }));\n', ""),
    ("a build does not say it has one", "packaging", PACKAGING,
     "bundled: true, device: true, inline: true }", "bundled: true, device: false, inline: true }"),
    ("a build says the runtime it packed, not what from", "packaging", PACKAGING,
     '  const runtime = await readFile(path.join(directory, "pw-runtime.mjs")).catch(() => null);\n'
     "  let device = null;\n"
     "  for (const asset of assets) device = (await packAsset(directory, asset, report)) ?? device;\n",
     "  let device = null;\n"
     "  for (const asset of assets) device = (await packAsset(directory, asset, report)) ?? device;\n"
     '  const runtime = await readFile(path.join(directory, "pw-runtime.mjs")).catch(() => null);\n'),
    ("a build with no runtime fails", "packaging", PACKAGING,
     '  const runtime = await readFile(path.join(directory, "pw-runtime.mjs")).catch(() => null);\n',
     '  const runtime = await readFile(path.join(directory, "pw-runtime.mjs"));\n'),
    # -- what the page reports about itself (ADR-0430)
    ("a production build keeps what its pages report", "packaging", PACKAGING,
     'const reports = (report) => (report ? [] : ["REPORT"]);\n', "const reports = (report) => [];\n"),
    ("a build for a suite drops what its pages report", "packaging", PACKAGING,
     'const reports = (report) => (report ? [] : ["REPORT"]);\n', 'const reports = (report) => ["REPORT"];\n'),
    ("the device's runtime keeps what its page reports", "packaging", PACKAGING,
     '    treeShaking: true,\n    dropLabels: reports(report),\n    legalComments: "inline",\n    charset: "utf8",\n  });\n  const file',
     '    treeShaking: true,\n    legalComments: "inline",\n    charset: "utf8",\n  });\n  const file'),
    ("a page alone in its build keeps what its page reports", "packaging", PACKAGING,
     '    minify: true,\n    dropLabels: reports(report),\n    charset: "utf8",\n',
     '    minify: true,\n    charset: "utf8",\n'),
    ("a server's page keeps what it reports", "packaging", PACKAGING,
     "      treeShaking: true,\n      dropLabels: reports(report),\n", "      treeShaking: true,\n"),
    ("a build does not say whether it reports", "packaging", PACKAGING,
     "  const built = { ...DELIVERY, report, ", "  const built = { ...DELIVERY, "),
    ("a page alone in its build drops what a suite asked to keep", "rows", PACKAGING,
     "  await aloneModule(directory, device, report);\n", "  await aloneModule(directory, device);\n"),
    ("the packaging is asked to keep reports and does not", "rows", PACKAGING,
     "    await optimizeAssets(directory, { report });\n", "    await optimizeAssets(directory, {});\n"),
    ("a reconciliation's move is a report's", "packaging", RUNTIME,
     "      const moved = moveNodes(at.start.parentNode, nodes, anchor);\n      REPORT: window.__pw.moveKind = moved;\n",
     "      REPORT: window.__pw.moveKind = moveNodes(at.start.parentNode, nodes, anchor);\n"),
    ("a page read again is a report's", "packaging", RUNTIME,
     "  reloading = true;\n  location.reload();\n", "  REPORT: reloading = true;\n  location.reload();\n"),
    ("a report is not labeled", "packaging", RUNTIME,
     "  REPORT: log.push(`indexed ${indexed} address(es)`);\n", "  log.push(`indexed ${indexed} address(es)`);\n"),
    # -- the suite
    ("a production build is of any runtime", "packaging", HOSTS,
     '    return packed === createHash("sha256").update(runtime).digest("hex");\n', "    return true;\n"),
    ("a production build is of none", "packaging", HOSTS,
     '    return packed === createHash("sha256").update(runtime).digest("hex");\n', "    return false;\n"),
    ("a delivery that cannot be read is of any runtime", "packaging", HOSTS,
     "  } catch {\n    return false;\n  }\n}\n\nexport function buildProblem",
     "  } catch {\n    return true;\n  }\n}\n\nexport function buildProblem"),
    # -- the host
    ("every prerendered page runs on the device", "host", SERVER,
     '    plan["prerender"] == true && plan.get("layout").is_none_or(|l| l.is_null())\n',
     '    plan.get("layout").is_none_or(|l| l.is_null())\n'),
    ("a page with a layout runs on the device", "host", SERVER,
     '    plan["prerender"] == true && plan.get("layout").is_none_or(|l| l.is_null())\n',
     '    plan["prerender"] == true\n'),
    ("no page runs on the device", "host", SERVER,
     "                None if runs_on_device(plan) => {\n", "                None if false && runs_on_device(plan) => {\n"),
    ("each marked page runs on the device", "host", SERVER,
     "                None if runs_on_device(plan) => {\n", "                None if true || runs_on_device(plan) => {\n"),
    ("a build that does not say so has one", "host", SERVER,
     '        let device = delivery_says(dist, "device") && dist.join("pw-runtime-device.mjs").is_file();\n',
     '        let device = dist.join("pw-runtime-device.mjs").is_file();\n'),
    ("a build with no file has one", "host", SERVER,
     '        let device = delivery_says(dist, "device") && dist.join("pw-runtime-device.mjs").is_file();\n',
     '        let device = delivery_says(dist, "device");\n'),
    ("the document starts the whole runtime", "host", SERVER,
     "            .replacen(&full, &device, 1)\n", "            .replacen(&full, &full, 1)\n"),
    ("the head preloads the whole runtime", "host", SERVER,
     '        let mut head = preload("/pw-runtime-device.mjs");\n',
     '        let mut head = preload("/pw-runtime.mjs");\n'),
    ("the head does not fetch the page's code", "host", SERVER,
     "            head.push_str(&preload(bundle));\n", "            let _ = (&preload, bundle);\n"),
    ("a page's code is named nowhere", "host", SERVER,
     "                        self.bundles.contains(page).then_some(bundle.as_str()),\n",
     "                        None::<&str>.or(Some(bundle.as_str()).filter(|_| false)),\n"),
    ("a page with no module names one", "host", SERVER,
     "                        self.bundles.contains(page).then_some(bundle.as_str()),\n",
     "                        Some(bundle.as_str()),\n"),
    ("the policy allows the whole runtime alone", "host", SERVER,
     "                .chain(device.as_deref())\n", ""),
    ("the policy allows the first of several", "host", CSP,
     '            scripts\n                .iter()\n                .map(|s| sha256_source(s))\n',
     '            scripts\n                .iter()\n                .take(1)\n                .map(|s| sha256_source(s))\n'),
    # -- a page alone in its build (ADR-0426)
    ("a build of two pages has a module alone", "packaging", PACKAGING,
     "  if (names.length !== 1) return null;\n", "  if (names.length < 1) return null;\n"),
    ("a page a reader decides has a module alone", "packaging", PACKAGING,
     "  if (plan.prerender !== true || (plan.layout !== undefined && plan.layout !== null)) return null;\n", ""),
    ("a page with no module of its own has a module alone", "packaging", PACKAGING,
     '  if ((await readIfThere(path.join(base, "bundles", `${page}.mjs`))) === null) return null;\n', ""),
    ("a module alone asks its server for its table", "packaging", PACKAGING,
     '    alone(deviceSource, true).replace(held, "let alonePage = PW_ALONE_PAGE;");\n',
     '    alone(deviceSource, false).replace(held, "let alonePage = PW_ALONE_PAGE;");\n'),
    ("the device's runtime reads its table from its document", "packaging", PACKAGING,
     "  const { code } = await transform(alone(device, false), {\n",
     "  const { code } = await transform(alone(device, true), {\n"),
    # What a device's build never reaches (ADR-0428).
    ("a device's runtime holds a command's refusal", "packaging", RUNTIME,
     "    if (PW_SERVER && error instanceof Refused) {\n", "    if (error instanceof Refused) {\n"),
    ("a device's runtime holds a command no answer came for", "packaging", RUNTIME,
     "    } else if (PW_SERVER && error instanceof Unreachable) {\n", "    } else if (error instanceof Unreachable) {\n"),
    ("a build that writes no graph holds a graph's reading", "packaging", RUNTIME,
     "  const built = !PW_GRAPHS ? null : function built(list) {\n", "  const built = function built(list) {\n"),
    ("a build that writes no graph looks for one", "packaging", RUNTIME,
     "    if (!PW_GRAPHS || !isObject(v)) return v;\n", "    if (!isObject(v)) return v;\n"),
    ("a build's graphs are not looked for", "packaging", PACKAGING,
     "  out.PW_GRAPHS = await writesGraphs(base);\n", ""),
    ("what the packaging wrote is read for graphs", "packaging", PACKAGING,
     "      if (!(dir === base && PACKED.has(entry.name)) && (await writesGraphs(base, file))) return true;\n",
     "      if (await writesGraphs(base, file)) return true;\n"),
    ("a folder of the build is not read for graphs", "packaging", PACKAGING,
     "      if (!(dir === base && PACKED.has(entry.name)) && (await writesGraphs(base, file))) return true;\n",
     "      continue;\n"),
    ("a component's graph is not read", "packaging", PACKAGING,
     '    } else if (!/\\.(br|gz)$/.test(entry.name) && (await readFile(file)).includes("$graph")) {\n',
     '    } else if (/\\.(json|mjs)$/.test(entry.name) && (await readFile(file)).includes("$graph")) {\n'),
    ("a page's handlers share nothing", "packaging", PACKAGING,
     "      plugins: shared ? [sharing(shared)] : [],\n", "      plugins: [],\n"),
    ("a helper is shared without a name it reads", "packaging", PACKAGING,
     "      const next = closed.filter((p) => words(p).every((w) => !named.has(w) || names.has(w)));\n",
     "      const next = closed;\n"),
    ("a handler imports a helper that reads one of its own", "packaging", PACKAGING,
     "      return [...mine].every((p) => words(p).every((w) => !names.has(w) || mine.has(names.get(w)))) ? mine : new Set();\n",
     "      return mine;\n"),
    ("a prelude in another form shares", "packaging", PACKAGING,
     '    if (!head.every((p) => p.split("\\n").every((line) => IN_FORM.test(line)) && !SECOND.test(p))) continue;\n', ""),
    ("a second name at a prelude's margin is not looked for", "packaging", PACKAGING,
     '    if (!head.every((p) => p.split("\\n").every((line) => IN_FORM.test(line)) && !SECOND.test(p))) continue;\n',
     '    if (!head.every((p) => p.split("\\n").every((line) => IN_FORM.test(line)))) continue;\n'),
    ("a function named by its place in its handler is shared", "packaging", PACKAGING,
     "      if (!SHAREABLE.test(p) || declared.some((name) => PLACED.test(name))) continue;\n",
     "      if (!SHAREABLE.test(p)) continue;\n"),
    ("a name two paragraphs declare otherwise is shared", "packaging", PACKAGING,
     "  let shared = held.filter((p) => nameOf.get(p).every((name) => declaring.get(name) === 1));\n",
     "  let shared = held;\n"),
    ("a paragraph one handler imports is shared", "packaging", PACKAGING,
     "    const next = closed.filter((p) => imported.filter((mine) => mine.has(p)).length > 1);\n",
     "    const next = closed;\n"),
    ("a shared paragraph's second name is not exported", "packaging", PACKAGING,
     '  const module = shared.map((p) => p.replace(/^(function|const) /gm, "export $1 ")).join("\\n\\n");\n',
     '  const module = shared.map((p) => p.replace(/^(function|const) /g, "export $1 ")).join("\\n\\n");\n'),
    ("a server's runtime keeps what a page alone runs", "packaging", PACKAGING,
     '  const server = alone(withOwnRows(source, { rows: null }).replace(declared, "").replaceAll("PW_SERVER", "true"), false);\n',
     '  const server = withOwnRows(source, { rows: null }).replace(declared, "").replaceAll("PW_SERVER", "true");\n'),
    ("a page alone reads no table", "browser", RUNTIME,
     """    const table = JSON.parse(document.getElementById("pw-handlers")?.textContent ?? '""');\n""",
     '    const table = "";\n'),
    ("a page alone fetches its code", "browser", RUNTIME,
     "(PW_ALONE ? Promise.resolve(alonePage) : import(delivered(pageBundleAt)))",
     "(import(delivered(pageBundleAt)))"),
    ("a module that may open a script is held", "host", SERVER,
     '    !lower.contains("</script") && !lower.contains("<script")\n', '    !lower.contains("</script")\n'),
    ("a module that may close its script is held", "host", SERVER,
     '    !lower.contains("</script") && !lower.contains("<script")\n', '    !lower.contains("<script ")\n'),
    ("a comment's opening keeps a module out", "host", SERVER,
     '    !lower.contains("</script") && !lower.contains("<script")\n',
     '    !lower.contains("</script") && !lower.contains("<script") && !lower.contains("<!--")\n'),
    ("a page of a build of several is alone", "host", SERVER,
     "                && self.plans.len() == 1\n", ""),
    ("the one document holds no table", "host", SERVER,
     '            "<script type=\\"application/json\\" id=\\"pw-handlers\\">{said}</script>\\n\\\n',
     '            "<!--{said}-->\\n\\\n'),
    ("a page alone's policy allows the runtimes it does not start", "host", SERVER,
     "            Some(module) => vec![module],\n", "            Some(module) => vec![module, runtime.as_str()],\n"),
    ("a build with no components is refused", "host", SERVER,
     '            Err(_) if pages_alone && !build.join("components").exists() => BTreeMap::new(),\n', ""),
    ("a build that lost its components is served", "host", SERVER,
     '            .all(|c| c.exports.iter().all(|e| e.kind == "page"));\n', "            .all(|_| true);\n"),
    ("a delivery of two modules alone has one", "host", SERVER,
     "    found.next().is_none().then_some(one)\n", "    Some(one)\n"),
    ("a delivery with no device's runtime has a module alone", "host", SERVER,
     "            alone: device.then(|| alone_module(artifacts)).flatten(),\n",
     "            alone: alone_module(artifacts),\n"),
]


def bounded(cmd, **kw):
    """(output, returncode), or (output, None) when it ran past the bound."""
    p = subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True, **kw)
    try:
        out, _ = p.communicate(timeout=BOUND)
        return out, p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        out, _ = p.communicate()
        return out, None


def node_tests(*files):
    out, code = bounded(["node", "--test", "--test-reporter=spec", *files], cwd=ROOT)
    if code is None:
        return True, 0, 1
    passed = sum(int(n) for n in re.findall(r"(?m)^ℹ pass (\d+)$", out))
    failed = sum(int(n) for n in re.findall(r"(?m)^ℹ fail (\d+)$", out))
    return passed + failed > 0, passed, failed


def contract():
    return node_tests("spikes/own-renderer/renderer-contract.test.mjs")


def decision():
    return node_tests("spikes/own-renderer/decision-agreement.test.mjs")


def packaging():
    return node_tests("spikes/own-renderer/optimize-assets.test.mjs", "spikes/own-renderer/host-plan.test.mjs")


def host():
    total = (0, 0)
    for name in ("tests::page_bundle::", "tests::browser_rows::", "tests::alone_page::"):
        out, code = bounded(["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server", name], cwd=ROOT)
        if code is None:
            return True, 0, 1
        found = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
        if not found:
            return False, 0, 0
        total = (total[0] + sum(int(p) for p, _ in found), total[1] + sum(int(f) for _, f in found))
    return True, total[0], total[1]


def browser():
    env = {**os.environ, "PW_PRODUCTION_ASSETS": "1"}
    _, code = bounded(["bash", "spikes/own-renderer/todomvc.sh"], cwd=ROOT, env=env)
    if code != 0:
        return False, 0, 0
    out, code = bounded(["pnpm", "exec", "playwright", "test", "e2e/device-runtime.spec.mjs", "--project=chromium", "--reporter=line"],
                        cwd=ROOT / "spikes/own-renderer", env=env)
    if code is None:
        return True, 0, 1
    out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", out)
    passed = sum(int(n) for n in re.findall(r"(\d+) passed", out))
    failed = sum(int(n) for n in re.findall(r"(\d+) failed", out))
    return passed + failed > 0, passed, failed


def nested():
    """The nested blocks' page, on a production build of the demos."""
    env = {**os.environ, "PW_PRODUCTION_ASSETS": "1", "BUILD_ONLY": "1"}
    _, code = bounded(["bash", "spikes/own-renderer/run.sh"], cwd=ROOT, env=env)
    if code != 0:
        return False, 0, 0
    env = {**os.environ, "PW_PRODUCTION_ASSETS": "1"}
    out, code = bounded(["pnpm", "exec", "playwright", "test", "e2e/nested-blocks.spec.mjs", "--project=chromium", "--reporter=line"],
                        cwd=ROOT / "spikes/own-renderer", env=env)
    if code is None:
        return True, 0, 1
    out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", out)
    passed = sum(int(n) for n in re.findall(r"(\d+) passed", out))
    failed = sum(int(n) for n in re.findall(r"(\d+) failed", out))
    return passed + failed > 0, passed, failed


def rows():
    """The large list, on a production build: as it is served, less the tests
    that read what the page reports, and built to report for those
    (`@report`, ADR-0430)."""
    passed = failed = 0
    for report, select in (("0", "--grep-invert"), ("1", "--grep")):
        env = {**os.environ, "PW_PRODUCTION_ASSETS": "1", "PW_REPORT": report}
        for script in ("spikes/own-renderer/rows.sh", "spikes/own-renderer/row-events.sh"):
            _, code = bounded(["bash", script], cwd=ROOT, env=env)
            if code != 0:
                return False, 0, 0
        out, code = bounded(["pnpm", "exec", "playwright", "test", "e2e/rows.spec.mjs", select, "@report",
                             "--project=chromium", "--reporter=line"],
                            cwd=ROOT / "spikes/own-renderer", env=env)
        if code is None:
            return True, passed, failed + 1
        out = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", out)
        passed += sum(int(n) for n in re.findall(r"(\d+) passed", out))
        failed += sum(int(n) for n in re.findall(r"(\d+) failed", out))
    return passed + failed > 0, passed, failed


SUITES = {"decision": decision, "contract": contract, "packaging": packaging, "host": host, "browser": browser, "nested": nested, "rows": rows}

# **Three parts, each a recipe of its own**: whole, with `own_rows_mutations.py`
# in its recipe, the longest recipe a verify ran (9,425 s), and so every
# verify's length. Part 1 is the decision's mutants alone, a Node test each,
# for `e14-device-runtime`, which runs the tests and `own_rows`' controls
# too: so each of the three recipes names this script, and a change near any
# of its mutants plans all three, as the whole did (the split's review).
# Parts 2 and 3 are cut by cost, not count: a mutant of `rows` builds the
# list four ways and runs two Playwright suites, one of `browser` or `nested`
# a build and one, of `host` three cargo test filters, and the rest a Node
# test each (weights of about 90, 60, 90, 30 and 5), so each holds about
# half of the rest.
PARTS = [(0, 31), (31, 87), (87, len(MUTANTS))]


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    # Stopped from outside, the source is still restored: SIGTERM raises
    # here, and the `finally` below runs.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    chosen, which = mutation_parts.chosen(sys.argv[1:], MUTANTS, PARTS, "device_runtime_mutations.py")
    if which:
        print(which, flush=True)
    # The baseline of each suite a chosen mutant runs: green before any of
    # them counts.
    asked = {suite for _, suite, _, _, _ in chosen}
    for suite, run in SUITES.items():
        if suite not in asked:
            continue
        built, passed, failed = run()
        print(f"baseline ({suite}): {passed} passed, {failed} failed", flush=True)
        if not built or failed or not passed:
            print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
            mutation_baseline.explain()
            return 1

    survivors = 0
    for what, suite, path, anchor, replacement in chosen:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = SUITES[suite]()
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what} [{suite}]: {verdict}", flush=True)
    # What was built from a mutant is built again from the restored source:
    # TodoMVC's production build, and the demos' and the large list's where
    # their suites ran (the whole run's last suites, `own_rows`' among them,
    # had rebuilt them; the split's review).
    browser()
    if "nested" in asked:
        nested()
    if "rows" in asked:
        rows()

    print(f"{len(chosen) - survivors} of {len(chosen)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
