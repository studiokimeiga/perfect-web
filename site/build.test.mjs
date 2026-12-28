// The site's build, held: the Markdown the guide writes, read as GitHub reads
// it; Pleris coloured without a change to its text; each mistake of the
// lessons, refused in a browser's compiler as `pw check` refuses it; and the
// whole site, with a script on the pages that teach and no other, no style
// the policy did not hash, and no link to nowhere. What a reader's browser
// does with the lessons is held by `spikes/own-renderer/e2e-site`.
//
//   just site-compiler && node --test site/build.test.mjs

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { PAGE_STYLE_HASH, SPEED, STYLE_HASH, build, checked, compiler, measured, missed, speed, standing, storesAt, summaryOf, versionsSaid, withoutTags } from "./build.mjs";
import { captionOf, keptCaption } from "./client/caption.mjs";
import { edited } from "./client/edit.mjs";
import { escapeHtml, highlightPw, paint } from "./client/highlight.mjs";
import { HERO, museum, winAndLoss } from "./home.mjs";
import { PAGE_POLICY, learnLink, lessonsOf, linesSaid, newLines, pageFrame } from "./learn.mjs";
import { inline, renderMarkdown } from "./markdown.mjs";

/** The head-to-head's record, as the site reads it. The tests of what the
 * pages show from it take it as the build does (`checked`), with links of
 * their own, so they need no git. */
const RECORD = JSON.parse(readFileSync(new URL("../docs/evidence/E14/head-to-head.json", import.meta.url), "utf8"));
const shown = () => ({ ...checked(structuredClone(RECORD)), link: "https://example.test/record", commands: "https://example.test/commands" });
const counted = (verdict) => RECORD.rows.filter((r) => r.verdict === verdict).length;

test("a heading takes GitHub's id, and a repeated one is numbered", () => {
  const { html, headings } = renderMarkdown("# Where `pw check` stops\n\n## A *case*\n\n## A case");
  assert.deepEqual(
    headings.map((h) => h.id),
    ["where-pw-check-stops", "a-case", "a-case-1"],
  );
  assert.match(html, /<h1 id="where-pw-check-stops">Where <code>pw check<\/code> stops<\/h1>/);
});

test("a line's markup: code, links, emphasis and strong; snake_case is not emphasis", () => {
  const html = inline("a `x_y` and **b** *c* _d_ one_per_key [e](f.md#g) <https://h.dev>", {
    link: (u) => `L:${u}`,
  });
  assert.equal(
    html,
    'a <code>x_y</code> and <strong>b</strong> <em>c</em> <em>d</em> one_per_key <a href="L:f.md#g">e</a> <a href="https://h.dev">https://h.dev</a>',
  );
});

test("raw HTML in prose is text, and a comment is dropped", () => {
  const { html } = renderMarkdown("<!-- hidden -->\nA <script>alert(1)</script> & <b>.");
  assert.equal(html, "<p>A &lt;script&gt;alert(1)&lt;/script&gt; &amp; &lt;b&gt;.</p>");
});

test("code keeps its text, a backtick in it too", () => {
  assert.equal(inline("``a ` b``"), "<code>a ` b</code>");
  assert.equal(inline("`<title>`"), "<code>&lt;title&gt;</code>");
  assert.equal(inline("a `*b*` c"), "a <code>*b*</code> c");
});

test("a table: its heading's name, a head for each row, an escaped pipe, alignment as a class, a cell rewritten", () => {
  const { html } = renderMarkdown("## Ports & hosts\n\n| A | B |\n|---|--:|\n| `\\|` | x |", {
    cell: (c, column) => (column === 0 ? `[${c}]` : c),
  });
  assert.match(html, /<th scope="col">A<\/th><th scope="col" class="align-right">B<\/th>/);
  assert.match(html, /<tr><th scope="row">\[<code>\|<\/code>\]<\/th><td class="align-right">x<\/td><\/tr>/);
  assert.match(html, /<div class="table" role="region" aria-label="Ports &amp; hosts" tabindex="0"><table aria-label="Ports &amp; hosts">/);
});

test("lists: ordered, tight, nested, with lines that continue an item", () => {
  const { html } = renderMarkdown("1. one\n   more\n2. two\n   - a\n   - b\n\n- x\n- y");
  assert.equal(
    html,
    "<ol>\n<li>one\nmore</li>\n<li>two\n<ul>\n<li>a</li>\n<li>b</li>\n</ul></li>\n</ol>\n<ul>\n<li>x</li>\n<li>y</li>\n</ul>",
  );
});

test("a fenced block is given its text, its info and the heading it falls under", () => {
  const seen = [];
  renderMarkdown("## Here\n\n```pw fails=PW0001\nmodule a\n```", {
    code: (text, info, context) => {
      seen.push([text, info, context.heading.id]);
      return "";
    },
  });
  assert.deepEqual(seen, [["module a", "pw fails=PW0001", "here"]]);
});

test("Pleris is coloured with spans alone: the text is the program", () => {
  const src = 'module a\n\nfn f(x: Int) -> String !{} {\n    // c\n    "s" <p>{x}</p> {#each xs as x (x)}\n}';
  const html = highlightPw(src);
  assert.equal(textOf(html), src);
  assert.match(html, /<span class="k">module<\/span>/);
  assert.match(html, /<span class="t">Int<\/span>/);
  assert.match(html, /<span class="c">\/\/ c<\/span>/);
  assert.match(html, /<span class="tag">&lt;p<\/span>/);
});

/** The text of a program, coloured. */
function textOf(html) {
  return html
    .replace(/<\/?span[^>]*>/g, "")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
}

test("a word of the language is no such word as an attribute's name, or in a tag's text", () => {
  assert.equal(highlightPw('<button type="submit">'), '<span class="tag">&lt;button</span> type=<span class="s">&quot;submit&quot;</span>&gt;');
  assert.doesNotMatch(highlightPw("<p>A place to keep notes.</p>"), /class="k"/);
  assert.match(highlightPw("fn f(a: List<Int>) -> Int { match a"), /<span class="k">match<\/span>/);
});

test("a program painted a line at a time is the program, its marks on the first of their lines", () => {
  const src = "table Notes\n    row Note\n\n    key text\n";
  const at = src.indexOf("Note\n");
  const html = paint(src, { marks: [{ start: at, end: src.length, kind: "bad" }], lines: new Map([[3, "new"]]) });
  assert.equal(textOf(html), src);
  // Its last line, which is empty, has a place too: the caret can be there.
  assert.equal(html.match(/<span class="ln/g).length, 5);
  assert.match(html, /<span class="ln">    <span class="k">row<\/span> <span class="t bad">Note<\/span>\n<\/span>/);
  assert.match(html, /<span class="ln new">    <span class="k">key<\/span> text\n<\/span>/);
});

test("an edit is made where its lines are, once, and refused where they are twice or not at all", () => {
  assert.equal(edited("a\nb\nc\nb", " a\n-b\n+B\n c"), "a\nB\nc\nb");
  assert.throws(() => edited("a\nb\nc\nb", "-b"), /in the program 2 times/);
  assert.throws(() => edited("a\nb", "-d"), /in the program 0 times/);
});

test("a link to the lessons lands on the lesson, or on its heading, and to none stops the build", () => {
  const md = "# Learn\n\n## A page\n\n### Break it\n\n```pw\nmodule A\n```\n\n## The next\n\n```pw\n### module B\n```\n\n```text\n```\n";
  assert.equal(learnLink(md), "/learn/");
  assert.equal(learnLink(md, "the-next"), "/learn/the-next");
  assert.equal(learnLink(md, "break-it"), "/learn/a-page#break-it");
  assert.throws(() => learnLink(md, "module-b"), /has no heading #module-b/);
  // What is read of each: a line in a fence is no heading, and a fence may be empty.
  assert.deepEqual(
    lessonsOf(md).lessons.map((l) => [l.slug, l.blocks]),
    [
      ["a-page", [{ info: "pw", text: "module A" }]],
      ["the-next", [{ info: "pw", text: "### module B" }, { info: "text", text: "" }]],
    ],
  );
});

test("a lesson's new lines are those the earlier program most like it does not have", () => {
  const marked = (program, earlier) => [...newLines(program, earlier).keys()];
  assert.deepEqual(marked("a\nb", []), []);
  assert.deepEqual(marked("a\nx\n\nb\ny", ["a\nb", "z"]), [1, 4]);
  assert.deepEqual(marked("p\nq\nr", ["p\nq", "a\nb\nc"]), [2]);
});

test("a lesson's new lines are said by their numbers, those that follow one another together", () => {
  assert.equal(linesSaid([2]), "line 3");
  assert.equal(linesSaid([2, 3]), "lines 3 to 4");
  assert.equal(linesSaid([16, 2, 7, 14, 15]), "lines 3, 8 and 15 to 17");
});

test("each of the lessons' mistakes is refused here as `pw check` refuses it: the same code, the same words", async () => {
  const check = await compiler();
  const { lessons } = lessonsOf(readFileSync(new URL("../docs/guide/learn.md", import.meta.url), "utf8"));
  assert.equal(lessons.length, 10);
  let mistakes = 0;
  for (const lesson of lessons) {
    assert.deepEqual(check(lesson.program), { ok: true, printed: "", findings: [] }, lesson.title);
    lesson.blocks.forEach((block, i) => {
      if (!block.info.startsWith("diff ")) return;
      const said = check(edited(lesson.program, block.text));
      assert.equal(said.findings.map((f) => f.code).join(","), block.info.replace("diff fails=", ""), lesson.title);
      assert.equal(lesson.blocks[i + 1].info, "text pw-check", lesson.title);
      assert.equal(said.printed.trimEnd(), lesson.blocks[i + 1].text, lesson.title);
      mistakes += 1;
    });
  }
  assert.ok(mistakes >= 12, `${mistakes} mistakes`);
});

test("the tab's icon is the color of the mark on the page", () => {
  const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
  const [, blue] = /--blue: (#\w+);/.exec(read("./style.css"));
  assert.ok(read("./static/favicon.svg").includes(`<rect width="32" height="32" rx="8" fill="${blue}"/>`));
});

test("a page's description is its first paragraph's text, each entity read once", () => {
  // `&amp;lt;` is the text `&lt;`: read twice, it would be `<`.
  const html = "<h1>T</h1>\n<p>A <code>&amp;lt;b&amp;gt;</code> tag &amp; <em>more</em>.</p>";
  assert.equal(summaryOf(html, "T"), "A &lt;b&gt; tag & more.");
  assert.equal(summaryOf("<h1>T</h1>", "the title"), "the title");
});

test("the whole site: every page and code, a script where it teaches and nowhere else, hashed styles, no link to nowhere", async (t) => {
  const out = mkdtempSync(join(tmpdir(), "pleris-site-"));
  t.after(() => rmSync(out, { recursive: true, force: true }));
  const { written, catalog } = await build(out);
  assertEveryPage(written, catalog);
  assertReadAloud(written);
  for (const [path, html] of written) assertPage(path, html, written, out);
  for (const file of ["client/editor.mjs", "client/pleris.wasm"]) assert.ok(existsSync(join(out, file)), file);
  const headers = readFileSync(join(out, "_headers"), "utf8");
  // The whole policy: a script or a style from anywhere else, or written into
  // a page, is refused.
  assert.ok(
    headers.includes(
      `Content-Security-Policy: default-src 'none'; style-src '${STYLE_HASH}' '${PAGE_STYLE_HASH}'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\n`,
    ),
    headers,
  );
  assertForAgents(out);
  // The home page opens on a program the compiler refuses, says so in the
  // compiler's words, and offers the edit that repairs it.
  const homePage = written.get("/");
  // The owner's own words (2026-11-06, and again 2026-12-26): theirs to change.
  assert.ok(homePage.includes("<h1>Building the perfect web framework.</h1>"));
  assert.match(homePage, /Does not compile<\/span>/);
  assert.match(homePage, /<code>MyNotes<\/code> is User&lt;UserId&gt; and declares a shared cache/);
  assert.ok(homePage.includes(`href="/e/${HERO.code}"`));
  assert.ok(homePage.includes(`data-edit="${escapeHtml(HERO.repair)}"`));
  // The note stands beside the line it is about: the stylesheet has that
  // line's place.
  const [, at] = /class="note bad at-(\d+)"/.exec(homePage);
  assert.ok(homePage.includes(`.at-${at} { --at: calc(var(--bar) + ${at} * var(--lh)); }`), `the stylesheet places no note at line ${at}`);
  // It states where Pleris stands over the whole record, and the record's
  // every row has a page (the tests below hold both to it).
  assert.ok(homePage.includes(standing(shown())), "the home page states no standing, or another");
  assert.ok(written.get("/measured").includes(standing(shown())));
  // And the versions of the commit measured, where this clone holds it.
  const versions = storesAt(RECORD.commit, (...args) => execFileSync("git", args, { encoding: "utf8" }).trim());
  if (versions) assert.ok(written.get("/measured").includes(versions), versions);
  assert.ok(written.get("/measured/every-row").includes("<h1>Every row measured</h1>"));
  // A lesson shows its program, the page it makes, and each mistake in the
  // compiler's words; and a mistake is on its code's page too.
  const lesson = written.get("/learn/something-you-can-add-to");
  assert.equal(lesson.match(/data-edit="/g).length, 3);
  assert.ok(lesson.includes("does not invalidate <code>AllNotes</code>, which reads it"));
  assert.ok(lesson.includes("&lt;li&gt;Buy milk&lt;/li&gt;"));
  assert.match(written.get("/e/PW5106"), /<a href="\/learn\/something-you-can-add-to#forget-what-it-changes">/);
  assert.match(written.get("/learn/at-once"), /In Pleris it is 1 line added, in one file\./);
  // A code's page shows the guide's example the compiler refuses with it.
  assert.match(written.get("/e/PW5001"), /Refused: <a href="\/e\/PW5001">PW5001<\/a>/);
});

// --- what the pages show from the head-to-head's record --------------------
//
// These read the record and the pages' HTML, and judge each row's marks
// themselves: a page that shows a row otherwise than the instrument judged
// it fails them. None builds the whole site.

/** What the compiler says of a lesson's program with each `[what, by]` of
 * `edits` made in it, where the lesson's own server has `given`. */
function changed(check, slug, edits, given) {
  const md = readFileSync(new URL("../docs/guide/learn.md", import.meta.url), "utf8");
  const { program } = lessonsOf(md).lessons.find((l) => l.slug === slug);
  const source = edits.reduce((p, [what, by]) => {
    assert.equal(p.split(what).length, 2, what);
    return p.replace(what, () => by);
  }, program);
  const said = check(source, { program, given });
  assert.equal(said.printed, "");
  return said;
}

const FIRST = 'draft: String = ""';
const COUNT = "{String.length(draft)}";
const ROWS = [{ text: "Buy milk" }, { text: "Ring the plumber" }];
const SIGNED_IN = { "SignedIn~holds": true };

test("a program that is changed is drawn as it then is: its first values, and what its page works out of them", async () => {
  const check = await compiler();
  const milk = [FIRST, 'draft: String = "Buy milk"'];
  const count = (by, ...more) => ["something-that-changes", [milk, [COUNT, by], ...more], {}];
  const cases = [
    ["something-that-changes", [], {}, 'value=""></label> <p>0 of 80'],
    ["something-that-changes", [milk], {}, 'value="Buy milk"></label> <p>8 of 80'],
    // The expression is the reader's, and so is what it answers.
    [...count("{String.length(draft) + 1}"), "<p>9 of 80"],
    [...count("{String.length(draft) - 9007199254741001}"), "<p>-9007199254740993 of 80"],
    [...count("{String.to_upper(draft)}"), "<p>BUY MILK of 80"],
    ["something-that-changes", [[FIRST, 'draft: String = "Été 😀"']], {}, 'value="Été 😀"></label> <p>5 of 80'],
    ["something-that-changes", [[FIRST, 'draft: String = "\uFEFFa"'], [COUNT, "{String.to_upper(draft)}"]], {}, "<p>\uFEFFA of 80"],
    ["something-that-changes", [["<button ", "<button disabled={String.length(draft) == 0} "]], {}, '<button data-pw="1" disabled type'],
    // Of several values, each in its place: a number and a text, and a note's
    // author and its text.
    [...count("{most - String.length(draft)}", ["    view {", "    signal most: Int = 80\n\n    view {"]), "<p>72 of 80"],
    [
      "whose-notes-they-are",
      [["module Notes", "module Notes\n\nimport String"], ["{note.text}", "{String.length(note.text)}"]],
      { notes: ROWS.map((r) => ({ author: "me", ...r })), ...SIGNED_IN },
      "<li>8</li> <li>16</li>",
    ],
    // What only a server has is given, and nothing the program decides is.
    ["something-that-changes", [], { draft: "Buy milk", "#Notes.Home~ui~2": 8 }, 'value=""></label> <p>0 of 80'],
    ["who-may-add", [], { notes: ROWS, "SignedIn~holds": true }, '<form data-pw="0">'],
    ["who-may-add", [], { notes: ROWS, "SignedIn~holds": false }, '<form data-pw="0" hidden>'],
  ];
  for (const [slug, edits, given, drawn] of cases) {
    const { page } = changed(check, slug, edits, given);
    assert.ok(page?.html.replace(/[ \n]+/g, " ").includes(drawn), `${drawn}\n${page?.html}`);
  }
});

test("a function that takes more than its server would allow draws no page, and the next one is drawn", async () => {
  const check = await compiler();
  const home = (fn) => ["page Home", `${fn}\n\npage Home`];
  const uses = (name) => ["module Notes", `module Notes\n\nimport ${name}`];
  const fib = home("fn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}");
  const sum = (n) => [COUNT, `{List.fold(List.range(String.length(draft), ${n}), 0, (a, x) => a + x)}`];
  const grow = home('fn grow(s: String, n: Int) -> String {\n    if n == 0 { s } else { grow(String.join([s, s], ""), n - 1) }\n}');
  const cases = [
    // Fuel: the larger of each ends too, in a second or so, where nothing
    // counts what it does, so that this fails and does not hang.
    [[fib, [COUNT, "{fib(String.length(draft) + 15)}"]], "<p>610 of 80"],
    [[fib, [COUNT, "{fib(String.length(draft) + 34)}"]]],
    [[uses("List"), sum(1000)], "<p>499500 of 80"],
    [[uses("List"), sum(1000000)]],
    // Memory, which twenty-three doublings fill in few steps.
    [[grow, [COUNT, '{String.length(grow("a", String.length(draft) + 12))}']], "<p>4096 of 80"],
    [[grow, [COUNT, '{String.length(grow("a", String.length(draft) + 23))}']]],
    [[home("fn on(n: Int) -> Int {\n    on(n + 1) + 1\n}"), [COUNT, "{on(String.length(draft))}"]]],
  ];
  for (const [edits, drawn] of cases) {
    const said = changed(check, "something-that-changes", edits, {});
    const by = edits.at(-1)[1];
    assert.equal(said.ok, true);
    assert.equal(said.needs, undefined, by);
    if (drawn) assert.ok(said.page?.html.replace(/[ \n]+/g, " ").includes(drawn), `${by}\n${said.page?.html}`);
    else assert.equal(said.page, undefined, by);
  }
});

test("a query's answer is of the query as the lesson has it: changed, its page needs a server, and says so", async () => {
  const check = await compiler();
  const stays = (...edits) => ["something-that-stays", edits, { notes: ROWS }, "notes"];
  const cases = [
    // Asked with another word, of a server that has the same two notes.
    ["a-question-that-changes", [['term: String = ""', 'term: String = "milk"']], { found: ROWS }, "found"],
    stays(["Notes.all()", "[]"]),
    stays(["module Notes", "module Notes\n\nimport List"], ["Notes.all()", "List.take(Notes.all(), 1)"]),
    stays(["bounded 100", "bounded 1"]),
    stays(["{ text: String }", "{ text: Int }"]),
    stays(["type Note", "opaque type Short = String\n    where String.length(value) <= 5\n\ntype Note"], ["{ text: String }", "{ text: Short }"], ["module Notes", "module Notes\n\nimport String"]),
    ["something-that-stays", [], {}, "notes"],
    // A query the page asks and shows nothing of: a server asks it too, and
    // sends no page where it fails, as this one does by dividing by nothing.
    [
      "something-that-stays",
      [
        ["module Notes", "module Notes\n\nimport List"],
        ["page Home", "query Few() -> Int {\n    10 / List.length(List.take(Notes.all(), 0))\n}\n\npage Home"],
        ["let notes = query AllNotes()", "let notes = query AllNotes()\n    let few = query Few()"],
      ],
      { notes: ROWS },
      "few",
    ],
    ["who-may-add", [], { notes: ROWS }, "SignedIn"],
  ];
  for (const [slug, edits, given, needs] of cases) {
    const said = changed(check, slug, edits, given);
    assert.equal(said.page, undefined, JSON.stringify(edits));
    assert.equal(said.needs, needs);
  }
  assert.ok(changed(check, "something-that-stays", [["<h1>Notes</h1>", "<h1>Mine</h1>"]], { notes: ROWS }).page);
});

test("a drawn page's caption says what that page was given, and nothing it was not", async () => {
  const check = await compiler();
  const given = { notes: ROWS, ...SIGNED_IN };
  const caption = (slug, ...edits) => captionOf(given, changed(check, slug, edits, given).page);
  const whole = "The page it makes, as the server first sends it";
  assert.equal(caption("something-that-changes"), `${whole}.`);
  assert.equal(caption("something-that-stays"), `${whole}, where \`notes\` is “Buy milk” and “Ring the plumber”.`);
  assert.equal(caption("who-may-add"), `${whole}, where \`notes\` is “Buy milk” and “Ring the plumber”, and \`SignedIn\` holds.`);
  // The list is the program's own now, and nobody is asked who reads.
  const own = [["let notes = query AllNotes()", 'signal notes: List<String> = ["Feed the cat"]'], ["as note (note.text)", "as note (note)"], ["{note.text}", "{note}"]];
  assert.equal(caption("something-that-stays", ...own), `${whole}.`);
  assert.equal(caption("who-may-add", ["requires      SignedIn", "requires      Anyone"], [" hidden={!SignedIn}", ""]), `${whole}, where \`notes\` is “Buy milk” and “Ring the plumber”.`);
  const frame = pageFrame({ html: "<p>Hi</p>", given: ["notes"] }, 100, "A page", { notes: ["Milk & eggs"] });
  const kept = "The page before your change.";
  assert.equal(keptCaption({ ok: false }), kept);
  assert.equal(keptCaption({ ok: true }), `${kept} The new program compiles, but its page cannot be drawn here.`);
  assert.equal(keptCaption(changed(check, "something-that-stays", [["Notes.all()", "[]"]], given)), `${kept} The new program compiles, but its page needs \`notes\` from a server.`);
  assert.ok(frame.includes(`<figcaption>${whole}, where <code>notes</code> is “Milk &amp; eggs”.</figcaption>`), frame);
});

test("a drawn page loads nothing but its one style: no address a program names is asked", () => {
  const [, doc] = /srcdoc="([^"]*)"/.exec(pageFrame({ html: '<img src="/dear-diary">', given: [] }, 100, "A page", {}));
  const [, policy] = /^<!doctype html><html lang="en"><meta http-equiv="Content-Security-Policy" content="([^"]*)"><style>/.exec(textOf(doc));
  assert.equal(policy, `default-src 'none'; style-src '${PAGE_STYLE_HASH}'`);
});

test("the home page's win and its loss are the record's, and a row the record judges otherwise stops the build", () => {
  const rec = shown();
  const row = (app, start) => rec.rows.find((r) => r.app === app && r.what.startsWith(start));
  const win = row("todomvc", "interactive, ms, median (chromium, cold, slow-4g)");
  const loss = row("store", "source the developer writes: app lines plus");
  const html = winAndLoss(rec);
  for (const { shown: value } of win.values) assert.ok(html.includes(value), value);
  for (const { shown: value } of loss.values) assert.ok(html.includes(Number(value).toLocaleString("en-US")), value);
  // How much of the longer store is Pleris is said, and not only how long it is.
  const own = rec.rows.find((r) => r.app === "store" && r.what === "source the developer writes: app lines");
  assert.ok(html.includes(`: ${own.values.find((v) => v.label === "Pleris").shown} of Pleris, and the rest Rust`), html);
  win.verdict = "neither";
  assert.throws(() => winAndLoss(rec), /calls this row a win, and the record a neither/);
});

test("the home page says of the museum's bugs what the record says: each shown in one framework, and none in Pleris", () => {
  assert.equal(museum(shown()), "Five are reproduced so far, three in Next.js and two in SvelteKit, and Pleris stops all five.");
  for (const [stack, value] of [["SvelteKit", ""], ["SvelteKit", "3/5"], ["Pleris", "1/5"]]) {
    const rec = shown();
    const row = rec.rows.find((r) => r.what.startsWith("the museum's bug classes"));
    row.values.find((v) => v.label === stack).shown = value;
    assert.throws(() => museum(rec), /museum/, `${stack}: ${value}`);
  }
});

/** Each exhibit of the museum, as its own `exhibit.json` has it. */
const MUSEUM = new URL("../benchmarks/museum/", import.meta.url);
const exhibits = () =>
  readdirSync(MUSEUM, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .map((d) => ({ dir: d.name, ...JSON.parse(readFileSync(new URL(`${d.name}/exhibit.json`, MUSEUM), "utf8")) }));

test("the museum the home page links to says what is in it: every exhibit, its framework, and what refuses it", () => {
  const lines = readFileSync(new URL("README.md", MUSEUM), "utf8").split("\n").filter((l) => /^\| \[/.test(l));
  assert.equal(lines.length, exhibits().length);
  for (const e of exhibits()) {
    const line = lines.find((l) => l.includes(`](${e.dir}/exhibit.json)`));
    assert.ok(line, `${e.dir} is not in the museum's README`);
    assert.ok(line.includes(`| ${{ "next-react": "Next.js", sveltekit: "SvelteKit" }[e.repro.stack]} |`), line);
    const answer = e.pleris.kind === "diagnostic" ? `refused, [${e.pleris.code}](https://pleris.dev/e/${e.pleris.code})` : "cannot happen";
    assert.ok(line.includes(answer), line);
  }
});

test("/measured names the changes Pleris's own checker misses, as many as the head-to-head counts", () => {
  const rec = shown();
  const row = rec.rows.find((r) => r.what.startsWith("the twelve changes: unsafe versions"));
  const [caught, all] = row.values.find((v) => v.label === "Pleris").shown.split("/").map(Number);
  assert.equal(missed(rec).length, all - caught);
  for (const what of missed(rec)) assert.ok(speed(rec).includes(escapeHtml(what.slice(1))), what);
  // Another count, or a table with one more miss, stops the build.
  const table = "T01  a thing gone wrong    controls at 0c608dc\n      pleris      hidden\n";
  assert.throws(() => missed(rec, table), /says Pleris's checker catches 9\/12, and .* says 0\/1/);
});

test("/measured says how many of its wins are about the add its tables leave out", () => {
  const won = RECORD.rows.filter((r) => r.app === "store" && r.verdict === "win" && r.what.includes('interaction "add"')).length;
  assert.ok(won > 0);
  assert.ok(speed(shown()).includes(`Of the rows Pleris is ahead in, ${won} are about that add.`));
});

test("/measured names the versions the other stores were built with, each exact, and says nothing it does not know", () => {
  const next = { next: "16.4.1", react: "19.3.0" };
  const svelte = { "@sveltejs/kit": "2.70.3", svelte: "5.57.1" };
  const said = versionsSaid(next, svelte);
  assert.equal(said, "The other stores were Next.js 16.4.1 with React 19.3.0, and SvelteKit 2.70.3 with Svelte 5.57.1.");
  assert.ok(speed({ ...shown(), stores: said }).includes(said));
  assert.doesNotMatch(speed({ ...shown(), stores: null }), /null|The other stores were/);
  assert.throws(() => versionsSaid({ ...next, react: "^19.3.0" }, svelte), /no exact version of react/);
  assert.throws(() => versionsSaid(next, { svelte: "5.57.1" }), /no exact version of @sveltejs\/kit/);
});

test("the versions named are those of the commit measured, not of the one the site is built from", () => {
  const asked = [];
  const files = {
    "abc123:benchmarks/baselines/next-react/package.json": { dependencies: { next: "16.4.1", react: "19.3.0" } },
    "abc123:benchmarks/baselines/sveltekit/package.json": { devDependencies: { "@sveltejs/kit": "2.70.3", svelte: "5.57.1" } },
  };
  const newer = { dependencies: { next: "99.0.0", react: "99.0.0", "@sveltejs/kit": "99.0.0", svelte: "99.0.0" } };
  const git = (shallow) => (...args) => {
    asked.push(args.join(" "));
    return args[0] === "rev-parse" ? shallow : JSON.stringify(files[args[1]] ?? newer);
  };
  assert.equal(storesAt("abc123", git("false")), "The other stores were Next.js 16.4.1 with React 19.3.0, and SvelteKit 2.70.3 with Svelte 5.57.1.");
  // A shallow clone does not hold that commit, so nothing is asked of it.
  asked.length = 0;
  assert.equal(storesAt("abc123", git("true")), null);
  assert.deepEqual(asked, ["rev-parse --is-shallow-repository"]);
});

test("the standing the home page states is the whole record's: rows ahead, and rows behind", () => {
  assert.equal(
    standing(shown()),
    `Of the ${RECORD.rows.length} rows Pleris’s head-to-head measures, it is ahead in ${counted("win")} and behind in ${counted("loss")}: those ${counted("loss")} rows are the work.`,
  );
});

test("a table is named and so is each of its rows, and a drawn page is there to be read", () => {
  assertNamedTables("/measured", speed(shown()));
  assertNamedTables("/measured/every-row", measured(shown()).body);
  // `inert` would keep a screen reader out of it with the Tab key.
  assert.match(pageFrame({ html: "<p>One</p>", given: [] }, 100, "A page", {}), / sandbox tabindex="-1"><\/iframe>/);
});

test("/measured's tables are the record's rows, under the page's names, each marked as the instrument judged it", () => {
  const tables = tablesOf(speed(shown()));
  assert.equal(tables.length, SPEED.length);
  SPEED.forEach((t, i) => {
    const chosen = t.rows.map(([label, what]) => [label, RECORD.rows.find((r) => r.app === t.app && r.what === what)]);
    for (const [label, r] of chosen) assert.ok(r, `${t.app}: ${label}: no such row in the record`);
    assertTable(tables[i], chosen);
  });
});

test("/measured/every-row shows every row of the record, in the instrument's words, each marked as it judged it", () => {
  const tables = tablesOf(measured(shown()).body);
  const apps = SPEED.map((t) => t.app);
  assert.deepEqual([...new Set(RECORD.rows.map((r) => r.app))].sort(), [...apps].sort());
  assert.equal(tables.length, apps.length);
  apps.forEach((app, i) => assertTable(tables[i], RECORD.rows.filter((r) => r.app === app).map((r) => [r.what, r])));
  assert.equal(tables.reduce((n, table) => n + table.rows.length, 0), RECORD.rows.length);
});

test("a record the instrument refused, one measured on a changed tree, or a loss that names no stack, is shown on no page", () => {
  assert.doesNotThrow(() => checked(structuredClone(RECORD)));
  assert.throws(() => checked({ ...structuredClone(RECORD), problems: ["a cell of one run"] }), /refused its run: a cell of one run/);
  assert.throws(() => checked({ ...structuredClone(RECORD), dirty: "uncommitted changes" }), /measured on a tree changed from/);
  const loss = { ...structuredClone(RECORD.rows[0]), verdict: "loss", better: [] };
  assert.throws(() => checked({ ...structuredClone(RECORD), rows: [loss] }), /a loss that names no stack/);
});

/** A page's tables: each one's head, and its rows' cells, each cell's text
 * and whether it is marked. */
function tablesOf(html) {
  const tables = html.matchAll(/<table class="bench" aria-label="[^"]+">\n<thead><tr>(.*?)<\/tr><\/thead>\n<tbody>\n([\s\S]*?)\n<\/tbody>/g);
  return [...tables].map(([, head, body]) => ({
    head: [...head.matchAll(/<th scope="col">(.*?)<\/th>/g)].map(([, h]) => h),
    rows: body.split("\n").map((tr) => [...tr.matchAll(/<t[dh](?: scope="row")?( class="best")?>(.*?)<\/t[dh]>/g)].map(([, best, text]) => ({ text, marked: Boolean(best) }))),
  }));
}

/** A table holds these rows of the record (`[label, row]`): a column for each
 * stack they name, in order, then who is ahead; each value as the record
 * shows it, marked where the instrument found its stack ahead. */
function assertTable(table, rows) {
  const stacks = [...new Set(rows.flatMap(([, r]) => r.values.map((v) => v.label)))];
  assert.deepEqual(table.head, ["Measured", ...stacks, "Ahead"]);
  const expected = rows.map(([label, r]) => {
    const ahead = r.verdict === "win" ? ["Pleris"] : r.verdict === "loss" ? r.better : [];
    return [
      { text: escapeHtml(label), marked: false },
      ...stacks.map((s) => ({ text: escapeHtml(r.values.find((v) => v.label === s)?.shown ?? "–"), marked: ahead.includes(s) })),
      { text: ahead.length ? escapeHtml(ahead.join(", ")) : "None", marked: false },
    ];
  });
  assert.deepEqual(table.rows, expected);
}

/** A table has a name and each of its rows a head, which a screen reader says
 * where the eye has them from their place. */
function assertNamedTables(path, html) {
  for (const [table] of html.matchAll(/<table[\s\S]*?<\/table>/g)) {
    assert.match(table, /^<table[^>]* aria-label="[^"]+"/, `${path}: a table with no name`);
    for (const row of table.split("<tbody>")[1].match(/<tr>[\s\S]*?<\/tr>/g)) assert.match(row, /^<tr><th scope="row"/, `${path}: a row with no head`);
  }
}

/** Two links of `html` that go to two places are heard as two. */
function assertLinksTold(html) {
  const links = [...html.matchAll(/<a [^>]*href="([^"]+)"[^>]*>([\s\S]*?)<\/a>/g)].map(([, to, said]) => [withoutTags(said), to]);
  for (const [said, to] of links) assert.deepEqual([...new Set(links.filter(([s]) => s === said).map(([, t]) => t))], [to], `"${said}" is two links`);
}

/** What the eye has from a color or a place, said in the pages' words. */
function assertReadAloud(written) {
  for (const [path, html] of written) assertNamedTables(path, html);
  const main = written.get("/").split("<main")[1];
  assertLinksTold(main);
  assert.match(main, /<span class="unseen">Line \d+: <\/span><code>MyNotes<\/code> is User/);
  assert.match(written.get("/learn/something-that-changes"), /New in this step<span class="unseen"> on lines \d/);
}

/** Each page of the guide, the site's own, and one for every code. */
function assertEveryPage(written, catalog) {
  const steps = ["a-page", "something-that-changes", "something-that-stays", "something-you-can-add-to", "when-the-answer-is-no"];
  for (const s of ["", ...steps, "who-may-add", "whose-notes-they-are", "at-once", "a-question-that-changes", "the-whole-app"]) {
    assert.ok(written.has(`/learn/${s}`), `no page at /learn/${s}`);
  }
  const pages = ["/", "/404", "/measured", "/measured/every-row", "/e/", "/e/404", "/guide/", "/guide/why", "/guide/tour", "/guide/tour-server"];
  for (const p of [...pages, "/guide/tour-pages", "/guide/errors", "/guide/tutorial", "/guide/diagnostics"]) {
    assert.ok(written.has(p), `no page at ${p}`);
  }
  assert.ok(catalog.active.length >= 200, `${catalog.active.length} codes`);
  for (const c of [...catalog.active, ...catalog.retired, ...catalog.renumbered]) {
    assert.ok(written.has(`/e/${c.code}`), `no page for ${c.code}`);
  }
}

/** The pages a reader can change a program on. No other has a script. */
const teaches = (path) => path === "/" || /^\/learn\/./.test(path);

/** The one script where a page teaches, and none elsewhere. */
function assertScripts(path, html) {
  const scripts = html.match(/<script[^>]*>[^<]*/gi) ?? [];
  assert.deepEqual(scripts, teaches(path) ? ['<script type="module" src="/client/editor.mjs">'] : [], path);
  assert.doesNotMatch(html, /\son[a-z]+="/i, `${path}: a handler the policy refuses`);
}

/** A page a program makes: its one hashed style, and a policy of its own. */
function assertDrawn(path, html) {
  for (const [, drawn] of html.matchAll(/&lt;style&gt;([\s\S]*?)&lt;\/style&gt;/g)) {
    assert.equal(`sha256-${createHash("sha256").update(textOf(drawn)).digest("base64")}`, PAGE_STYLE_HASH, path);
  }
  for (const [, doc] of html.matchAll(/srcdoc="([^"]*)"/g)) {
    assert.ok(textOf(doc).startsWith(`<!doctype html><html lang="en"><meta http-equiv="Content-Security-Policy" content="${PAGE_POLICY}"><style>`), path);
  }
}

/** A page: its script, if it teaches; the page it draws, if it does; no style
 * attribute, and the one hashed style; a title; and no link to nowhere. */
function assertPage(path, html, written, out) {
  assertScripts(path, html);
  assertDrawn(path, html);
  assert.doesNotMatch(html, /\sstyle="/i, `${path}: a style attribute the policy refuses`);
  assert.match(html, /^<!doctype html>\n<html lang="en">/, path);
  assert.match(html, /<title>[^<]+<\/title>/, path);
  const style = /<style>([\s\S]*?)<\/style>/.exec(html)[1];
  assert.equal(`sha256-${createHash("sha256").update(style).digest("base64")}`, STYLE_HASH, path);
  for (const [, href] of html.matchAll(/href="([^"]+)"/g)) assertLink(path, href, written, out);
}

const external = (href) => /^https?:/.test(href) || href === "/favicon.svg";

/** A link to another site, or to a file the build wrote that is no page,
 * such as `llms.txt`. */
const elsewhere = (href, out) => external(href) || /\.(?:txt|md|xml)$/.test(href) && existsSync(join(out, href));

/** A link to another site, to a file the build wrote, or to a page written
 * here and the anchor it names. */
function assertLink(path, href, written, out) {
  if (elsewhere(href, out)) return;
  const [target, hash] = href.split("#");
  const at = target || path;
  assert.ok(written.has(at), `${path} links to ${href}: no such page`);
  assert.ok(!hash || written.get(at).includes(` id="${hash}"`), `${path} links to ${href}: no such anchor`);
}

/** What an agent reads: llms.txt, a title first, and each page it names
 * written, as the guide's Markdown with its links made whole. */
function assertForAgents(out) {
  const llms = readFileSync(join(out, "llms.txt"), "utf8");
  assert.match(llms, /^# Pleris\n/);
  for (const [, url] of llms.matchAll(/\]\((https:\/\/pleris\.dev\/[^)]+)\)/g)) {
    const path = new URL(url).pathname;
    const file = path.endsWith("/") ? `${path}index.html` : path;
    assert.ok(existsSync(join(out, file)), `llms.txt names ${url}: not written`);
  }
  const why = readFileSync(join(out, "guide/why.md"), "utf8");
  assert.doesNotMatch(why, /\]\((?![a-z]+:|#)/, "a relative link left in the guide's Markdown");
  assert.match(why, /\]\(https:\/\/pleris\.dev\/guide\/tour\.md\)/);
}
