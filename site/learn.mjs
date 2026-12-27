// **The lessons** (`docs/guide/learn.md`), a page for each `##`: the program
// as it stands, with the lines that are new in it; the page it makes; and each
// mistake, an edit of it, with what the compiler says. The compiler's words,
// and the page, are the compiler's own, asked while the site is built.

import { createHash } from "node:crypto";
import { captionOf } from "./client/caption.mjs";
import { edited } from "./client/edit.mjs";
import { escapeHtml, highlightPw, paint } from "./client/highlight.mjs";
import { inline, renderMarkdown, slugOf } from "./markdown.mjs";

const NOTES = ["Buy milk", "Ring the plumber"];
const ROWS = NOTES.map((text) => ({ text }));
const SIGNED_IN = { "SignedIn~holds": true };

/** What the site adds to each lesson: a line for the list of them, how high
 * its page is drawn, and what that page is given, which is what only a server
 * has: its queries' answers, and the predicates that hold for the reader.
 * The caption says each, and the program decides the rest. An answer is this
 * program's query's: a reader who changes the query is told that its page
 * needs a server. A value the page needs and nothing gives stops the build. */
const ADDED = new Map([
  ["a-page", { about: "Two pages, and a link between them that cannot break.", height: 150, given: {} }],
  ["something-that-changes", { about: "A field, and a count that follows it.", height: 230, given: {} }],
  ["something-that-stays", { about: "A list the server keeps.", height: 160, given: { notes: ROWS } }],
  ["something-you-can-add-to", { about: "A form that saves, and the three questions every write has to answer.", height: 235, given: { notes: ROWS } }],
  ["when-the-answer-is-no", { about: "Something to say when it fails.", height: 260, given: { notes: ROWS } }],
  ["who-may-add", { about: "One rule for who may write, asked by the server and by the page.", height: 260, given: { notes: ROWS, ...SIGNED_IN } }],
  ["whose-notes-they-are", { about: "Each reader’s own notes, and no way to show them to anyone else.", height: 260, given: { notes: ROWS, ...SIGNED_IN } }],
  ["at-once", { about: "A note on the page before the server has answered.", height: 260, given: { notes: NOTES, ...SIGNED_IN } }],
  ["a-question-that-changes", { about: "A search that cannot show an old answer.", height: 210, given: { found: ROWS } }],
  ["the-whole-app", { about: "All of it, in one file.", height: 270, given: { notes: NOTES, ...SIGNED_IN } }],
]);

/** The lines of `md`, a `### ` a step up, and the title of each that is a
 * `## ` heading. A line inside a fence is neither. */
function headed(md) {
  let fenced = false;
  return md.split("\n").map((line) => {
    if (line.startsWith("```")) fenced = !fenced;
    return fenced ? { line } : { title: /^## (.+)$/.exec(line)?.[1], line: line.replace(/^### /, "## ") };
  });
}

/** `md` in parts, each after the first under its `## ` heading. */
function partsOf(md) {
  const parts = [{ lines: [] }];
  for (const { title, line } of headed(md)) {
    if (title) parts.push({ title, slug: slugOf(title), lines: [] });
    else parts.at(-1).lines.push(line);
  }
  return parts.map(({ lines, ...part }) => ({ ...part, source: lines.join("\n") }));
}

/** `learn.md`, read: what comes before its first `##`, and each lesson, with
 * its program, and its blocks: programs, edits and the output each is given. */
export function lessonsOf(md) {
  const [intro, ...lessons] = partsOf(md);
  for (const l of lessons) {
    l.blocks = blocksOf(l.source);
    l.program = l.blocks.find((b) => b.info.startsWith("pw")).text;
  }
  return { intro: intro.source, lessons };
}

/** The fenced blocks of `source`: each one's info string, and its text. */
function blocksOf(source) {
  return [...source.matchAll(/^```(.*)\n([\s\S]*?)^```.*$/gm)].map(([, info, text]) => ({ info, text: text.replace(/\n$/, "") }));
}

/** The lines of `program` that are in neither order nor place in the earlier
 * program most like it: what the lesson adds. None for the first. */
export function newLines(program, earlier) {
  const lines = program.split("\n");
  const kept = earlier.map((e) => common(e.split("\n"), lines)).sort((a, b) => b.size - a.size)[0];
  if (!kept) return new Map();
  return new Map(lines.flatMap((l, i) => (kept.has(i) || !l.trim() ? [] : [[i, "new"]])));
}

/** How many lines `a` from its `i`th and `b` from its `j`th share, in order. */
function shared(a, b) {
  const most = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) most[i][j] = a[i] === b[j] ? most[i + 1][j + 1] + 1 : Math.max(most[i + 1][j], most[i][j + 1]);
  }
  return most;
}

/** The places in `b` of a longest run of lines `a` and `b` share, in order. */
function common(a, b) {
  const most = shared(a, b);
  const kept = new Set();
  let [i, j] = [0, 0];
  while (most[i][j] > 0) {
    if (a[i] === b[j]) {
      kept.add(j);
      i++;
      j++;
    } else if (most[i + 1][j] >= most[i][j + 1]) i++;
    else j++;
  }
  return kept;
}

/** The style of a page a program makes, as a browser draws plain HTML. */
export const PAGE_CSS =
  ":root{color-scheme:light dark;font:16px/1.5 system-ui,sans-serif}body{margin:1rem 1.25rem}h1{font-size:1.4rem;margin:0 0 .75rem}ul{padding-left:1.2rem;margin:.75rem 0 0}p{margin:.75rem 0 0}li{margin:.25rem 0}input,button{font:inherit}";

/** A style's hash, as a policy names it. */
export const hashOf = (css) => `sha256-${createHash("sha256").update(css).digest("base64")}`;

/** What a drawn page may load: its own style, and nothing else. A program
 * can name an address (`<img src>`), and what a reader types stays here. */
export const PAGE_POLICY = `default-src 'none'; style-src '${hashOf(PAGE_CSS)}'`;

/** A program's page, drawn: what a server first sends, in a frame that runs
 * nothing, loads nothing and takes no press; and what it was given. A screen
 * reader reads it, which `inert` would keep it from: the Tab key passes it by
 * (`tabindex`), and the stylesheet lets no press through. */
export function pageFrame(page, height, label, given) {
  const doc = `<!doctype html><html lang="en"><meta http-equiv="Content-Security-Policy" content="${PAGE_POLICY}"><style>${PAGE_CSS}</style>${page.html}`;
  return `<figure class="page"><iframe title="${escapeHtml(label)}" srcdoc="${escapeHtml(doc)}" height="${height}" sandbox tabindex="-1"></iframe><figcaption>${inline(captionOf(given, page))}</figcaption></figure>`;
}

/** A finding, as the note beside its line: `line`, counted from 0, where it
 * stands beside one, is said to a reader who does not see which. */
export function noteOf(f, line) {
  const at = line === undefined ? "" : `<span class="unseen">Line ${line + 1}: </span>`;
  const help = f.help.length ? `<p class="fix">${inline(`To fix it, ${f.help[0]}.`)}</p>` : "";
  return `<p class="says">${at}${inline(f.message)}</p>${help}<p class="code"><a href="/e/${f.code}">${f.code}</a></p>`;
}

/** **A program, open to change** (`client/editor.mjs`): the sheet it is on,
 * whether it compiles, and the note in its margin. */
export function programFigure({ id, program, lines, marks, note, state, given, holds, legend = "", label, page = "", attributes = "" }) {
  const [verdict, says] = state.ok ? ["good", "Compiles"] : ["bad", "Does not compile"];
  return `<div class="program"${attributes} id="${id}" data-program="${escapeHtml(label)}"${holds ? ` data-holds="${escapeHtml(holds)}"` : ""}${given ? ` data-given="${escapeHtml(JSON.stringify(given))}"` : ""}>
<div class="sheet">
<div class="bar"><span class="file">Notes.pw</span>${legend}<button type="button" class="quiet" data-back hidden>Put it back</button><span class="state ${verdict}" data-state>${says}</span></div>
<div class="scroll"><div class="stack"><pre tabindex="0"><code data-code>${paint(program, { lines, marks })}</code></pre></div></div>
</div>
<div class="margin">
<div class="${note.kind}" data-note id="${id}-note">${note.html}</div>
${page}</div>
</div>`;
}

/** An edit's lines, each struck out or put in, moved left by the space they
 * all begin with. */
function editLines(edit) {
  const lines = edit.split("\n").filter(Boolean);
  const indent = Math.min(...lines.map((l) => l.slice(1).search(/\S/)));
  const kinds = { "-": ["del", "gone"], "+": ["ins", "put"] };
  return lines
    .map((line) => {
      const [, lead, text] = /^( *)(.*)$/.exec(line.slice(1 + indent));
      const [tag, cls] = kinds[line[0]] ?? ["span", "same"];
      return `<span class="ln">${lead}<${tag} class="${cls}">${highlightPw(text)}</${tag}>\n</span>`;
    })
    .join("");
}

/** A mistake: its edit, and beside it what the compiler says of the program
 * once it is made. */
function mistake(edit, said) {
  const [finding] = said.findings;
  return `<div class="mistake">
<pre tabindex="0" class="edit-lines"><code>${editLines(edit)}</code></pre>
<div class="note bad">${noteOf(finding)}</div>
</div>
<div class="try"><button type="button" class="button" data-edit="${escapeHtml(edit)}" hidden>Make this mistake in the program</button>
<details><summary>Everything the compiler prints</summary><pre tabindex="0" class="printed"><code>${escapeHtml(said.printed.trimEnd())}</code></pre></details></div>`;
}

/** The record's row for a change (`<!-- measured: T01 -->`), as a sentence. */
function measuredChange(rec, id) {
  const [row, ...others] = rec.rows.filter((r) => r.app === "store" && r.what.startsWith(`the same change, ${id} `));
  if (!row || others.length) throw new Error(`the record holds no one row for the change ${id}`);
  const by = Object.fromEntries(
    row.values.map((v) => {
      const [, more, less, files] = /^\+(\d+)\/-(\d+) in (\d+) file/.exec(v.shown) ?? [];
      if (!files) throw new Error(`the record's ${id} is not lines and files: ${v.shown}`);
      return [v.label, { more: Number(more), less: Number(less), files: Number(files) }];
    }),
  );
  const said = (s) => `${s.more} ${s.more === 1 ? "line" : "lines"} added${s.less ? ` and ${s.less} removed` : ""}, in ${s.files === 1 ? "one file" : `${s.files} files`}`;
  return `<p class="aside">The project keeps one store written three times, and makes the same changes to each. This is one of them, an optimistic add with its rollback. In Pleris it is ${said(by.Pleris)}. In Next.js it is ${said(by["Next.js"])}. In SvelteKit it is ${said(by.SvelteKit)}. <a href="/measured">What else is measured, losses included</a>.</p>`;
}

/** The lessons as pages, and what else the site reads from them: each edit
 * the compiler refuses, for its code's page (`keep`). */
export function learnPages({ md, link, check, rec, keep }) {
  const { intro, lessons } = lessonsOf(md);
  const pages = lessons.map((lesson, i) => lessonPage(lesson, i, { lessons, link, check, rec, keep }));
  return [indexPage(intro, lessons, link), ...pages];
}

/** A lesson's program, asked of the compiler: what its page is given, and that
 * page, drawn. One that does not compile, or cannot be drawn, stops the build. */
function drawnLesson(lesson, check) {
  const added = ADDED.get(lesson.slug);
  if (!added) throw new Error(`learn.md's "${lesson.title}": say what its page is given (site/learn.mjs, ADDED)`);
  const said = check(lesson.program, { program: lesson.program, given: added.given });
  if (!said.ok) throw new Error(`learn.md's "${lesson.title}" does not compile:\n${said.printed}`);
  if (!said.page) throw new Error(`learn.md's "${lesson.title}": its page needs a value ADDED does not give`);
  return { ...added, page: said.page };
}

/** Numbers in order, those that follow one another as one run: its first and
 * its last. */
function runsOf(numbers) {
  const runs = [];
  for (const n of numbers) {
    const last = runs.at(-1);
    if (last?.[1] === n - 1) last[1] = n;
    else runs.push([n, n]);
  }
  return runs;
}

const LIST = new Intl.ListFormat("en-GB", { type: "conjunction" });

/** Lines by their numbers, as a reader who does not see them marked is told:
 * "lines 3, 7 and 13 to 15". `lines` counts from 0. */
export function linesSaid(lines) {
  const runs = runsOf(lines.map((l) => l + 1).sort((a, b) => a - b));
  return `${lines.length === 1 ? "line" : "lines"} ${LIST.format(runs.map(([a, b]) => (a === b ? `${a}` : `${a} to ${b}`)))}`;
}

function lessonProgram(lesson, i, { lessons, check }) {
  const { given, height, page } = drawnLesson(lesson, check);
  const lines = newLines(lesson.program, lessons.slice(0, i).map((l) => l.program));
  return programFigure({
    id: "program",
    label: "The program, Notes.pw",
    program: lesson.program,
    lines,
    state: { ok: true },
    note: { kind: "note", html: `<p data-live hidden>Change anything. The compiler runs in this page and answers here.</p>` },
    legend: lines.size ? `<span class="legend">New in this step<span class="unseen"> on ${linesSaid([...lines.keys()])}</span></span>` : "",
    given,
    page: pageFrame(page, height, `The page this program makes: ${lesson.title}`, given),
  });
}

function lessonPage(lesson, i, site) {
  const { lessons, link, check, rec, keep } = site;
  // What a fenced block becomes, by the first word of its info string. An
  // edit is shown with the output after it, which is the compiler's.
  const edit = { text: null, codes: [] };
  const blocks = {
    pw: () => lessonProgram(lesson, i, site),
    measured: (_, id) => measuredChange(rec, id),
    diff: (text, fails) => {
      Object.assign(edit, { text, codes: fails.replace("fails=", "").split(",") });
      return "";
    },
    text: (output, _, { heading }) => {
      const said = check(edited(lesson.program, edit.text));
      if (said.ok) throw new Error(`learn.md's "${heading.text}" is not refused`);
      keep({ edit: edit.text, codes: edit.codes, output, said, page: pathOf(lesson), lesson, heading });
      return mistake(edit.text, said);
    },
  };
  const { html } = renderMarkdown(`# ${lesson.title}\n${measuredMarks(lesson.source)}`, {
    link,
    code: (text, info, context) => {
      const [kind, rest = ""] = info.split(" ");
      return blocks[kind](text, rest, context);
    },
  });
  const next = lessons[i + 1];
  const before = lessons[i - 1];
  const steps = lessons.map((l) => `<li><a href="${pathOf(l)}"${l === lesson ? ' aria-current="page"' : ""}>${escapeHtml(l.title)}</a></li>`).join("");
  return {
    path: pathOf(lesson),
    title: lesson.title,
    teaches: true,
    description: `Step ${i + 1} of ${lessons.length} in learning Pleris: ${lesson.title.toLowerCase()}. One small app, a step at a time, and what the compiler says of the mistakes.`,
    body: `<div class="lesson">
<nav class="steps" aria-label="The steps"><p><a href="/learn/">Learn Pleris</a></p><ol>${steps}</ol></nav>
<article>
<p class="where">Step ${i + 1} of ${lessons.length}</p>
${html}
<nav class="onward" aria-label="The steps, in order">${
      next ? `<a class="button primary" href="${pathOf(next)}">Next: ${escapeHtml(next.title.toLowerCase())}</a>` : `<a class="button primary" href="/guide/why">Why Pleris, and what is missing</a>`
    }${before ? `<a href="${pathOf(before)}">Back to ${escapeHtml(before.title.toLowerCase())}</a>` : ""}</nav>
</article>
</div>`,
  };
}

/** `<!-- measured: T01 -->`, which the reader of Markdown would drop, as a
 * block it keeps. */
function measuredMarks(source) {
  return source.replace(/^<!-- measured: (\w+) -->$/gm, "```measured $1\n```");
}

const pathOf = (lesson) => `/learn/${lesson.slug}`;

function indexPage(intro, lessons, link) {
  const { html, title } = renderMarkdown(intro, { link });
  return {
    path: "/learn/",
    title,
    description: `Learn Pleris by building one small app in ${lessons.length} steps. Each adds one idea, nearly all then break it on purpose, and the compiler runs in the page.`,
    body: `<article class="prose lesson-list">
${html}
<ol class="ladder">
${lessons.map((l) => `<li><a href="${pathOf(l)}">${escapeHtml(l.title)}</a><p>${ADDED.get(l.slug).about}</p></li>`).join("\n")}
</ol>
<p><a class="button primary" href="${pathOf(lessons[0])}">Start with ${escapeHtml(lessons[0].title.toLowerCase())}</a></p>
</article>`,
  };
}

/** Where a link to `learn.md`, or a heading of it, lands. */
export function learnLink(md, hash) {
  if (!hash) return "/learn/";
  const { lessons } = lessonsOf(md);
  const whole = lessons.find((l) => l.slug === hash);
  if (whole) return pathOf(whole);
  const holds = lessons.find((l) => l.source.split("\n").some((line) => line.startsWith("## ") && slugOf(line.slice(3)) === hash));
  if (!holds) throw new Error(`docs/guide/learn.md has no heading #${hash}`);
  return `${pathOf(holds)}#${hash}`;
}
