// **The lessons** (`docs/guide/learn.md`), a page for each `##`: the program
// as it stands, with the lines that are new in it; the page it makes; and each
// mistake, an edit of it, with what the compiler says. The compiler's words,
// and the page, are the compiler's own, asked while the site is built.

import { createHash } from "node:crypto";
import { edited } from "./client/edit.mjs";
import { escapeHtml, highlightPw, paint } from "./client/highlight.mjs";
import { inline, renderMarkdown, slugOf } from "./markdown.mjs";

const NOTES = ["Buy milk", "Ring the plumber"];
const ROWS = NOTES.map((text) => ({ text }));
const SIGNED_IN = { "SignedIn~holds": true };

/** What the site adds to each lesson: a line for the list of them, and what
 * its page shows when it is drawn, which is the values a server would have
 * read and the ones the page works out from them. A value the page needs and
 * is not given stops the build. */
const SHOWN = new Map([
  ["a-page", { about: "Two pages, and a link between them that cannot break.", height: 150, values: {} }],
  ["something-that-changes", { about: "A field, and a count that follows it.", height: 230, values: { draft: "Buy milk", "#Notes.Home~ui~0": 8, "#Notes.Home~ui~1": 8, "#Notes.Home~ui~2": 8 } }],
  ["something-that-stays", { about: "A list the server keeps.", height: 160, values: { notes: ROWS } }],
  ["something-you-can-add-to", { about: "A form that saves, and the three questions every write has to answer.", height: 235, values: { notes: ROWS } }],
  ["when-the-answer-is-no", { about: "Something to say when it fails.", height: 290, values: { notes: ROWS, draft: "Buy milk", said: "You already have that one." } }],
  ["who-may-add", { about: "One rule for who may write, asked by the server and by the page.", height: 235, values: { notes: ROWS, ...SIGNED_IN, "#Notes.Home~ui~0": false } }],
  ["whose-notes-they-are", { about: "Each reader’s own notes, and no way to show them to anyone else.", height: 235, values: { notes: ROWS, ...SIGNED_IN, "#Notes.Home~ui~0": false } }],
  ["at-once", { about: "A note on the page before the server has answered.", height: 265, values: { notes: [...NOTES, "Post the letter"], ...SIGNED_IN, "#Notes.Home~ui~0": false } }],
  ["a-question-that-changes", { about: "A search that cannot show an old answer.", height: 180, values: { term: "milk", found: [ROWS[0]] } }],
  ["the-whole-app", { about: "All of it, in one file.", height: 260, values: { notes: NOTES, ...SIGNED_IN, "#Notes.Home~ui~0": true, "#Notes.Home~ui~1": false } }],
]);

const FENCE = /^```(.*)$/;

/** `learn.md`, read: what comes before its first `##`, and each lesson, with
 * its programs, its edits and the output each is given. */
export function lessonsOf(md) {
  const parts = [{ lines: [] }];
  let fenced = false;
  for (const line of md.split("\n")) {
    if (FENCE.test(line)) fenced = !fenced;
    const heading = fenced ? null : /^## (.+)$/.exec(line);
    if (heading) parts.push({ title: heading[1], slug: slugOf(heading[1]), lines: [] });
    else parts.at(-1).lines.push(fenced ? line : line.replace(/^### /, "## "));
  }
  const [intro, ...lessons] = parts;
  for (const l of lessons) Object.assign(l, { source: l.lines.join("\n"), blocks: blocksOf(l.lines) });
  for (const l of lessons) l.program = l.blocks.find((b) => b.info.startsWith("pw")).text;
  return { intro: intro.lines.join("\n"), lessons };
}

function blocksOf(lines) {
  const blocks = [];
  let open = null;
  for (const line of lines) {
    const fence = FENCE.exec(line);
    if (open && fence) {
      blocks.push({ info: open.info, text: open.lines.join("\n") });
      open = null;
    } else if (fence) open = { info: fence[1], lines: [] };
    else open?.lines.push(line);
  }
  return blocks;
}

/** The lines of `program` that are in neither order nor place in the earlier
 * program most like it: what the lesson adds. None for the first. */
export function newLines(program, earlier) {
  const lines = program.split("\n");
  const kept = earlier.map((e) => common(e.split("\n"), lines)).sort((a, b) => b.size - a.size)[0];
  if (!kept) return new Map();
  return new Map(lines.flatMap((l, i) => (kept.has(i) || !l.trim() ? [] : [[i, "new"]])));
}

/** The places in `b` of a longest run of lines `a` and `b` share, in order. */
function common(a, b) {
  const best = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) best[i][j] = a[i] === b[j] ? best[i + 1][j + 1] + 1 : Math.max(best[i + 1][j], best[i][j + 1]);
  }
  const kept = new Set();
  for (let i = 0, j = 0; i < a.length && j < b.length; ) {
    if (a[i] === b[j]) {
      kept.add(j);
      i++;
      j++;
    } else if (best[i + 1][j] >= best[i][j + 1]) i++;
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
 * nothing, loads nothing and takes no press. */
export function pageFrame(html, height, label) {
  const doc = `<!doctype html><html lang="en"><meta http-equiv="Content-Security-Policy" content="${PAGE_POLICY}"><style>${PAGE_CSS}</style>${html}`;
  return `<figure class="page"><iframe title="${escapeHtml(label)}" srcdoc="${escapeHtml(doc)}" height="${height}" sandbox inert></iframe><figcaption>The page it makes, as the server first sends it.</figcaption></figure>`;
}

/** A finding, as the note beside its line. */
export function noteOf(f) {
  const help = f.help.length ? `<p class="fix">${inline(`To fix it, ${f.help[0]}.`)}</p>` : "";
  return `<p class="says">${inline(f.message)}</p>${help}<p class="code"><a href="/e/${f.code}">${f.code}</a></p>`;
}

/** **A program, open to change** (`client/editor.mjs`): the sheet it is on,
 * whether it compiles, and the note in its margin. */
export function programFigure({ id, program, lines, marks, note, state, shown, holds, legend = "", label, page = "", attributes = "" }) {
  return `<div class="program"${attributes} id="${id}" data-program="${escapeHtml(label)}"${holds ? ` data-holds="${escapeHtml(holds)}"` : ""}${shown ? ` data-shown="${escapeHtml(JSON.stringify(shown))}"` : ""}>
<div class="sheet">
<div class="bar"><span class="file">Notes.pw</span>${legend}<button type="button" class="quiet" data-back hidden>Put it back</button><span class="${state.ok ? "state good" : "state bad"}" data-state role="status">${state.ok ? "Compiles" : "Does not compile"}</span></div>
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

/** Whether a page's program compiles, and its page drawn: both or neither
 * is written. */
function lessonProgram(lesson, i, { lessons, check }) {
  const shown = SHOWN.get(lesson.slug);
  if (!shown) throw new Error(`learn.md's "${lesson.title}": say what its page shows (site/learn.mjs, SHOWN)`);
  const said = check(lesson.program, shown.values);
  if (!said.ok) throw new Error(`learn.md's "${lesson.title}" does not compile:\n${said.printed}`);
  if (!said.page) throw new Error(`learn.md's "${lesson.title}": its page needs a value SHOWN does not give`);
  const lines = newLines(lesson.program, lessons.slice(0, i).map((l) => l.program));
  return programFigure({
    id: "program",
    label: "The program, Notes.pw",
    program: lesson.program,
    lines,
    state: { ok: true },
    note: { kind: "note", html: `<p data-live hidden>Change anything. The compiler runs in this page and answers here.</p>` },
    legend: lines.size ? `<span class="legend">New in this step</span>` : "",
    shown: shown.values,
    page: pageFrame(said.page.html, shown.height, `The page this program makes: ${lesson.title}`),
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
${lessons.map((l) => `<li><a href="${pathOf(l)}">${escapeHtml(l.title)}</a><p>${SHOWN.get(l.slug).about}</p></li>`).join("\n")}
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
  const holds = lessons.find((l) => l.lines.some((line) => line.startsWith("## ") && slugOf(line.slice(3)) === hash));
  if (!holds) throw new Error(`docs/guide/learn.md has no heading #${hash}`);
  return `${pathOf(holds)}#${hash}`;
}
