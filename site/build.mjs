#!/usr/bin/env node
// **pleris.dev, built from the repository** (site/README.md): the guide
// (docs/guide/*.md), a page for each diagnostic code (docs/guide/diagnostics.md,
// which scripts/guide_diagnostics.py writes from the compiler's registry) and
// the lessons (docs/guide/learn.md, `learn.mjs`) and the home page
// (`home.mjs`), into static files that Cloudflare serves as they are. The
// lessons and the home page are written by the compiler itself, which their
// readers can also run (`client/`, ADR-0452). The build has no dependency but
// that module, which `just site-compiler` builds.
//
//   just site-compiler && node site/build.mjs [out]      out: site/dist

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { checker } from "./client/compiler.mjs";
import { escapeHtml, highlightPw } from "./client/highlight.mjs";
import { home } from "./home.mjs";
import { PAGE_CSS, hashOf, learnLink, learnPages } from "./learn.mjs";
import { cellsOf, inline, renderMarkdown, tableBox } from "./markdown.mjs";

const SITE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(SITE, "..");
const ORIGIN = "https://pleris.dev";
const REPO = "https://github.com/studiokimeiga/perfect-web";
const BLOB = `${REPO}/blob/master`;
const TREE = `${REPO}/tree/master`;

/** The guide's pages, in its own reading order (docs/guide/README.md). */
const GUIDE = [
  { name: "README", path: "/guide/", short: "Start here", about: "what the guide covers, and the order to read it in" },
  { name: "learn", path: "/learn/", short: "Learn Pleris", about: "one small app in ten steps, with the mistakes the compiler catches, for a reader new to Pleris" },
  { name: "why", path: "/guide/why", short: "Why Pleris", about: "what the compiler refuses that other frameworks let through, and what Pleris does not do yet" },
  {
    name: "questions",
    path: "/guide/questions",
    short: "Questions",
    about: "what people ask before they try it: who makes it, what it works with, styling, testing, where data lives, and what it cannot do",
  },
  { name: "tour", path: "/guide/tour", short: "The language", about: "modules, types, records, sum types, functions, effects, results and money" },
  {
    name: "tour-server",
    path: "/guide/tour-server",
    short: "Data on the server",
    about: "host bindings, sources, queries and live updates, commands, predicates, privacy and time",
  },
  {
    name: "tour-pages",
    path: "/guide/tour-pages",
    short: "Pages",
    about: "routes and query parameters, markup, signals and handlers, forms, layouts and navigation",
  },
  { name: "errors", path: "/guide/errors", short: "Errors and diagnostics", about: "reading what the compiler says, and the first mistakes a TypeScript developer makes" },
  { name: "tutorial", path: "/guide/tutorial", short: "Tutorial: a guestbook", about: "one small app with sign-in, built end to end and run on the development server" },
  { name: "diagnostics", path: "/guide/diagnostics", short: "The diagnostic codes", about: "every code, its rule and its ADR" },
];

const LEARN = readFileSync(join(ROOT, "docs/guide/learn.md"), "utf8");

/** The file a path is served from (`html_handling`'s `auto-trailing-slash`). */
const fileOf = (path) => (path.endsWith("/") ? `${path}index.html` : `${path}.html`).slice(1);

/** A link that leaves the guide's own files: to another scheme, another
 * host, or a place on its own page. */
const ABSOLUTE = /^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i;

/** A link the guide writes, as the site serves it: a page of the guide is the
 * site's, anything else in the repository is GitHub's. */
function guideLink(url) {
  if (ABSOLUTE.test(url)) return url;
  const [path, hash] = url.split("#");
  const page = guidePageAt(path);
  return page ? placeOn(page, hash) : repositoryLink(path, anchorOf(hash));
}

const anchorOf = (hash) => (hash ? `#${hash}` : "");

/** A place on a page of the guide. A lesson has a page of its own. */
const placeOn = (page, hash) => (page.name === "learn" ? learnLink(LEARN, hash) : page.path + anchorOf(hash));

/** The page of the guide a relative link names, if it names one. */
function guidePageAt(path) {
  return GUIDE.find((p) => path === `${p.name}.md` || path === `./${p.name}.md`);
}

function repositoryLink(path, anchor) {
  const target = posix.normalize(posix.join("docs/guide", path));
  return `${path.endsWith("/") ? TREE : BLOB}/${target}${anchor}`;
}

// --- the stylesheet, one for every page, written into each (no request) ----

const CSS = readFileSync(join(SITE, "style.css"), "utf8")
  .replace(/\/\*[\s\S]*?\*\//g, "")
  .replace(/\n\s*/g, "")
  .trim();

/** The style's hash, by which the pages' policy allows it and nothing else. */
export const STYLE_HASH = hashOf(CSS);

/** The hash of the style of a page a lesson's program makes, in its frame. */
export const PAGE_STYLE_HASH = hashOf(PAGE_CSS);

// Coloured by the stylesheet (`.brand rect`, `.brand path`): an attribute's
// `var()` is no colour a browser reads.
const MARK = `<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false"><rect width="32" height="32" rx="8"/><path d="M11.5 24V8.5h6a5 5 0 0 1 0 10h-6" fill="none" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

/** A page: its head, the site's header and footer, and `body`. */
function page({ path, title, description, body, teaches = false }) {
  const full = path === "/" ? title : `${title} · Pleris`;
  const current = (prefix) => (path.startsWith(prefix) ? ' aria-current="page"' : "");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${escapeHtml(full)}</title>
<meta name="description" content="${escapeHtml(description)}">
<link rel="canonical" href="${ORIGIN}${path}">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<meta name="theme-color" content="#ffffff" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#12141c" media="(prefers-color-scheme: dark)">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Pleris">
<meta property="og:title" content="${escapeHtml(full)}">
<meta property="og:description" content="${escapeHtml(description)}">
<meta property="og:url" content="${ORIGIN}${path}">
<style>${CSS}</style>${teaches ? '\n<script type="module" src="/client/editor.mjs"></script>' : ""}
</head>
<body>
<a class="skip" href="#main">Skip to the content</a>
<header class="top"><nav aria-label="Site">
<a class="brand" href="/">${MARK}Pleris</a>
<a href="/learn/"${current("/learn/")}>Learn</a>
<a href="/guide/"${current("/guide/")}>Guide</a>
<a href="/e/"${current("/e/")}>Error codes</a>
<a href="/measured"${current("/measured")}>Measured</a>
<a href="${REPO}">GitHub</a>
</nav></header>
<main id="main">
${body}
</main>
<footer class="foot"><div>
<p>Pleris is a research project, not released yet, under the MIT or Apache-2.0 license. <a href="/guide/questions">Questions</a></p>
<p>This site sets no cookie and loads nothing from anywhere else. What you type in a program stays in your browser.</p>
</div></footer>
</body>
</html>
`;
}

/** The five entities `escapeHtml` writes, and the characters they are. */
const ENTITIES = new Map([
  ["&amp;", "&"],
  ["&lt;", "<"],
  ["&gt;", ">"],
  ["&quot;", '"'],
  ["&#39;", "'"],
]);

/** A page's first paragraph, as plain text for its description: its tags
 * dropped, then its entities read in one pass, so that no `&` one of them
 * gives starts another. `page` escapes the text again where it writes it. */
export function summaryOf(html, fallback) {
  const p = /<p>([\s\S]*?)<\/p>/.exec(html)?.[1] ?? fallback;
  const text = withoutTags(p)
    .replace(/&(?:amp|lt|gt|quot|#39);/g, (entity) => ENTITIES.get(entity))
    .replace(/\s+/g, " ")
    .trim();
  return text.length > 158 ? `${text.slice(0, 155).replace(/\s+\S*$/, "")}…` : text;
}

/** `html` with its tags dropped, again until no tag is left. */
export function withoutTags(html) {
  let text = html;
  let was;
  do {
    was = text;
    text = text.replace(/<[^>]+>/g, "");
  } while (text !== was);
  return text;
}

// --- the guide --------------------------------------------------------------

/** Each code block the guide refuses with a code, by code: the program, the
 * compiler's words where the page shows them, and where it stands. */
const examples = new Map();

function guidePage(entry, index) {
  const md = readFileSync(join(ROOT, "docs/guide", `${entry.name}.md`), "utf8");
  const kept = { previous: null };
  const code = (text, info, context) => {
    const block = blockInfo(info);
    keep(kept, text, block, { page: entry, heading: context.heading });
    return codeFigure(text, block);
  };
  const diagnostics = entry.name === "diagnostics";
  const { html, title } = renderMarkdown(md, {
    link: guideLink,
    code,
    // The list of codes links each to its page.
    cell: (cell, column) => (diagnostics && column === 0 && /^PW\d{4}$/.test(cell) ? `<a href="/e/${cell}">${cell}</a>` : cell),
  });
  const nav = GUIDE.map(
    (p) => `<li><a href="${p.path}"${p === entry ? ' aria-current="page"' : ""}>${escapeHtml(p.short)}</a></li>`,
  ).join("");
  const prev = GUIDE[index - 1];
  const next = GUIDE[index + 1];
  const pager = `<nav class="pager" aria-label="The guide, in order">${
    prev ? `<a href="${prev.path}"><small>Previous</small>${escapeHtml(prev.short)}</a>` : "<span></span>"
  }${next ? `<a class="next" href="${next.path}"><small>Next</small>${escapeHtml(next.short)}</a>` : ""}</nav>`;
  const body = `<div class="doc">
<nav aria-label="The guide"><ol>${nav}</ol></nav>
<article class="prose">
${html}
${pager}
<p class="edit">This page is <a href="${BLOB}/docs/guide/${entry.name}.md">docs/guide/${entry.name}.md</a>, and a test compiles every example on it.</p>
</article>
</div>`;
  return { path: entry.path, title, description: summaryOf(html, title), body };
}

/** A lesson's mistake, kept for its code's page: the edit, and what the
 * compiler says of the program with it made. */
function keepEdit({ edit, codes: fails, output, lesson, heading, page: path }) {
  for (const c of fails) {
    if (!examples.has(c)) examples.set(c, []);
    examples.get(c).push({ text: edit, lang: "diff", file: "Notes.pw", fails, output, where: { page: { path, short: `the lesson “${lesson.title}”` }, heading } });
  }
}

/** A fenced block's info string, read: its language, its file, the codes the
 * compiler refuses it with, its gap, and whether it is `pw check`'s output. */
function blockInfo(info) {
  const [lang = "", ...rest] = info.split(/\s+/).filter(Boolean);
  const attrs = Object.fromEntries(rest.filter((r) => r.includes("=")).map((r) => r.split("=", 2)));
  const fails = attrs.fails ? attrs.fails.split(",") : [];
  return { lang, file: attrs.file, fails, gap: attrs.gap, output: lang === "text" && rest.includes("pw-check") };
}

/** Each example the guide refuses with a code, kept by code, and with it
 * `pw check`'s output where the next block, under the same heading, is it. */
function keep(kept, text, block, where) {
  if (block.fails.length) keepExample(kept, text, block, where);
  else keepOutput(kept, text, block, where);
}

function keepExample(kept, text, block, where) {
  kept.previous = { text, file: block.file ?? null, fails: block.fails, where, output: null };
  for (const c of block.fails) {
    if (!examples.has(c)) examples.set(c, []);
    examples.get(c).push(kept.previous);
  }
}

function keepOutput(kept, text, block, where) {
  if (block.output && kept.previous?.where.heading === where.heading) kept.previous.output = text;
  kept.previous = null;
}

/** A block of code: Pleris coloured, the compiler's output as it prints it,
 * and above it what the guide says of it. */
function codeFigure(text, block) {
  return `<figure class="code${block.output ? " output" : ""}">${captionOf(block)}<pre tabindex="0">${codeOf(text, block.lang)}</pre></figure>`;
}

/** What the guide says of a block, each where it says it: its file, that it
 * is `pw check`'s output, the codes it is refused with, and its gap. */
const CAPTION = [
  (b) => b.file && `<span>${escapeHtml(b.file)}</span>`,
  (b) => b.output && "<span>pw check</span>",
  (b) => b.fails?.length > 0 && `<span class="refused">Refused: ${b.fails.map((c) => `<a href="/e/${c}">${c}</a>`).join(", ")}</span>`,
  (b) => b.gap && `<span>A gap: <code>pw ${escapeHtml(b.gap)}</code> passes this today</span>`,
];

function captionOf(block) {
  const said = CAPTION.map((part) => part(block)).filter(Boolean);
  return said.length ? `<figcaption>${said.join("")}</figcaption>` : "";
}

/** An edit's lines, each marked as taken out or put in. */
function highlightEdit(text) {
  const mark = { "-": "gone", "+": "put" };
  return text
    .split("\n")
    .map((l) => (mark[l[0]] ? `<span class="${mark[l[0]]}">${escapeHtml(l)}</span>` : escapeHtml(l)))
    .join("\n");
}

const COLOURED = { pw: highlightPw, diff: highlightEdit };

function codeOf(text, lang) {
  const body = COLOURED[lang]?.(text) ?? escapeHtml(text);
  return `<code${lang ? ` class="language-${escapeHtml(lang)}"` : ""}>${body}</code>`;
}

// --- the codes --------------------------------------------------------------

/** The diagnostic codes, from the guide's list of them. */
function codes() {
  const lines = readFileSync(join(ROOT, "docs/guide/diagnostics.md"), "utf8").split("\n");
  const catalog = { active: [], retired: [], renumbered: [] };
  for (const { section, rows } of tablesIn(lines)) {
    for (const row of rows) catalogue(catalog, section, row);
  }
  return catalog;
}

/** Each table in a Markdown file's lines, with the `##` section it is under:
 * its rows, each a record by its head's cells. */
function tablesIn(lines) {
  const tables = [];
  let section = null;
  for (let i = 0; i < lines.length; i++) {
    section = sectionOf(lines[i], section);
    if (!tableStarts(lines, i)) continue;
    const end = rowsEnd(lines, i + 2);
    tables.push({ section, rows: recordsOf(lines.slice(i, end)) });
    i = end - 1;
  }
  return tables;
}

/** The section a `##` heading begins, or the one a line is already in. */
function sectionOf(line, section) {
  return /^## (.+)$/.exec(line)?.[1].trim() ?? section;
}

function tableStarts(lines, i) {
  return lines[i].startsWith("|") && /^\|[\s:|-]+\|?\s*$/.test(lines[i + 1] ?? "");
}

function rowsEnd(lines, from) {
  let end = from;
  while (end < lines.length && lines[end].startsWith("|")) end++;
  return end;
}

/** A table's rows after its head and alignments, each by its head's cells. */
function recordsOf(rows) {
  const head = cellsOf(rows[0]);
  return rows.slice(2).map((row) => {
    const cells = cellsOf(row);
    return Object.fromEntries(head.map((h, k) => [h, cells[k] ?? ""]));
  });
}

function catalogue(catalog, section, row) {
  if (section === "Retired codes") catalog.retired.push({ code: row.Code, why: row.Why });
  else if (section === "Old numbers") catalog.renumbered.push({ code: row["Old number"], now: row.Now, symbol: row.Symbol });
  else catalog.active.push({ code: row.Code, symbol: row.Symbol.replace(/`/g, ""), rule: row["What the program must hold to"], adr: row.ADR, section });
}

const md = (text) => inline(text, { link: guideLink });

function codePage(entry) {
  const shown = examples.get(entry.code) ?? [];
  const example = shown
    .map((ex) => {
      const from = ex.where.heading
        ? `<a href="${ex.where.page.path}#${ex.where.heading.id}">${escapeHtml(ex.where.heading.text)}</a>, in ${escapeHtml(ex.where.page.short)}`
        : `<a href="${ex.where.page.path}">${escapeHtml(ex.where.page.short)}</a>`;
      const out = ex.output ? codeFigure(ex.output, { lang: "text", output: true }) : "";
      return `${codeFigure(ex.text, { lang: ex.lang ?? "pw", file: ex.file, fails: ex.fails })}${out}<p class="note-text">From ${from}. A test holds the guide's examples to the compiler.</p>`;
    })
    .join("\n");
  const adrs = decisionsOf(entry);
  const body = `<article class="prose">
<p class="crumbs"><a href="/e/">Error codes</a> · ${escapeHtml(entry.section)}</p>
<h1><code>${entry.code}</code></h1>
<p class="symbol"><code>${escapeHtml(entry.symbol)}</code></p>
<p class="rule">The program must hold to this: ${md(entry.rule)}.</p>
${example ? `<h2>A program the compiler refuses with it</h2>\n${example}` : ""}
${adrs}
<h2>Reading the diagnostic</h2>
<p><code>pw check</code> prints the code in brackets, <code>[${entry.code}]</code>, with the sentence above and the place in your program. <a href="/guide/errors">Errors and diagnostics</a> explains how to read one, and <a href="/e/">every code</a> is listed with its rule.</p>
</article>`;
  return {
    path: `/e/${entry.code}`,
    title: `${entry.code}: ${entry.symbol}`,
    description: `${entry.code} (${entry.symbol}): the program must hold to this: ${summaryOf(`<p>${md(entry.rule)}</p>`, entry.rule)}.`,
    body,
  };
}

function decisionsOf(entry) {
  return entry.adr && entry.adr !== "—" ? `<h2>The decisions behind it</h2><p>${md(entry.adr)}</p>` : "";
}

function retiredPage(entry) {
  return {
    path: `/e/${entry.code}`,
    title: `${entry.code}: retired`,
    description: `${entry.code} is retired: the compiler no longer prints it, and its number is never reused.`,
    body: `<article class="prose">
<p class="crumbs"><a href="/e/">Error codes</a> · Retired</p>
<h1><code>${entry.code}</code></h1>
<p class="rule">Retired: the compiler no longer prints it, and its number is never reused.</p>
<p>${md(entry.why)}</p>
</article>`,
  };
}

function renumberedPage(entry) {
  return {
    path: `/e/${entry.code}`,
    title: `${entry.code}: now ${entry.now}`,
    description: `${entry.code} is an old number for ${entry.now} (${entry.symbol.replace(/`/g, "")}).`,
    body: `<article class="prose">
<p class="crumbs"><a href="/e/">Error codes</a> · Old numbers</p>
<h1><code>${entry.code}</code></h1>
<p class="rule">An old number, now <a href="/e/${entry.now}"><code>${entry.now}</code></a> (${md(entry.symbol)}).</p>
<p>It named the invariant <code>${entry.now}</code> names. One invariant has one code, so the compiler prints <code>${entry.now}</code>, and this number is never given to another.</p>
</article>`,
  };
}

function codesIndex({ active, retired, renumbered }) {
  const sections = [...new Set(active.map((c) => c.section))];
  const tables = sections
    .map((s) => {
      const rows = active
        .filter((c) => c.section === s)
        .map((c) => `<tr><th scope="row"><a href="/e/${c.code}"><code>${c.code}</code></a></th><td><code>${escapeHtml(c.symbol)}</code></td><td>${md(c.rule)}</td></tr>`);
      const id = s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
      return `<h2 id="${id}">${escapeHtml(s)}</h2>
${tableBox(s, "codes", `<th scope="col">Code</th><th scope="col">Symbol</th><th scope="col">What the program must hold to</th>`, rows)}`;
    })
    .join("\n");
  const retiredRows = retired.map((r) => `<tr><th scope="row"><a href="/e/${r.code}"><code>${r.code}</code></a></th><td>${md(r.why)}</td></tr>`);
  const oldRows = renumbered
    .map((r) => `<tr><th scope="row"><a href="/e/${r.code}"><code>${r.code}</code></a></th><td><a href="/e/${r.now}"><code>${r.now}</code></a></td><td>${md(r.symbol)}</td></tr>`);
  return {
    path: "/e/",
    title: "Error codes",
    description: `Every code the Pleris compiler prints (${active.length} of them), each with the rule a program must hold to.`,
    body: `<article class="prose wide">
<h1>Error codes</h1>
<p class="lead">Every diagnostic <code>pw check</code> prints carries a code, such as <code>[PW0606]</code>, and says in one sentence what the program must hold to. These are all ${active.length} of them, from the compiler's registry. A number is never reused.</p>
<p class="note-text">Find one by its address: <code>pleris.dev/e/PW0606</code>. <a href="/guide/errors">Errors and diagnostics</a> explains how to read a diagnostic.</p>
${tables}
<h2 id="retired">Retired codes</h2>
<p>No longer printed, and never reused.</p>
${tableBox("Retired codes", "codes", `<th scope="col">Code</th><th scope="col">Why</th>`, retiredRows)}
<h2 id="old-numbers">Old numbers</h2>
<p>Numbers the corpus's fixtures wrote before one invariant got one code. The compiler never prints them.</p>
${tableBox("Old numbers", "codes", `<th scope="col">Old number</th><th scope="col">Now</th><th scope="col">Symbol</th>`, oldRows)}
</article>`,
  };
}

// --- what is measured --------------------------------------------------------

/**
 * **The head-to-head's record** (ADR-0392's instrument, `just
 * e14-head-to-head`): each row Pleris is in, its values, and the
 * instrument's verdict on it. The home page and the pages under `/measured` show
 * its rows as it wrote them (ADR-0408). Until train-15 the home page held a
 * copy, typed by hand from an exploratory run, which nothing held to the
 * record.
 */
const RECORD = "docs/evidence/E14/head-to-head.json";

/** The record, if the site may show it (`checked`), with links to it and to
 * the commands that wrote it, at the commit that holds it. A record changed
 * since that commit stops the build: its link would show other numbers. */
function record() {
  const rec = checked(JSON.parse(readFileSync(join(ROOT, RECORD), "utf8")));
  const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf8" }).trim();
  if (git("status", "--porcelain", "--", RECORD)) {
    throw new Error(`${RECORD} is not as it was committed, and the pages link to the committed record: commit it first`);
  }
  const at = `${REPO}/blob/${git("log", "-1", "--format=%H", "--", RECORD)}`;
  return { ...rec, link: `${at}/${RECORD}`, commands: `${at}/just/head-to-head.just`, stores: storesAt(rec.commit, git) };
}

/** What the two other stores were built with **at the commit measured**, by
 * their own `package.json`: the versions there now may be newer. A shallow
 * clone (CI's) may not hold that commit, and its page then names none; any
 * other clone has to. */
export function storesAt(commit, git) {
  if (git("rev-parse", "--is-shallow-repository") === "true") return null;
  const used = (store) => {
    const { dependencies, devDependencies } = JSON.parse(git("show", `${commit}:benchmarks/baselines/${store}/package.json`));
    return { ...devDependencies, ...dependencies };
  };
  return versionsSaid(used("next-react"), used("sveltekit"));
}

/** The four versions, in a sentence. One that is a range, or missing, says
 * nothing exact, and stops the build. */
export function versionsSaid(next, svelte) {
  const exact = (deps, name) => {
    if (!/^\d+\.\d+\.\d+$/.test(deps[name] ?? "")) throw new Error(`the store measured names no exact version of ${name}: ${deps[name]}`);
    return deps[name];
  };
  return `The other stores were Next.js ${exact(next, "next")} with React ${exact(next, "react")}, and SvelteKit ${exact(svelte, "@sveltejs/kit")} with Svelte ${exact(svelte, "svelte")}.`;
}

/** **A record the site may show.** The build stops on a run the instrument's
 * rules refused, in which nothing is a measurement; on one measured on a tree
 * changed from its commit; and on a verdict no page can show (`aheadIn`). */
export function checked(rec) {
  if (rec.problems.length) throw new Error(`${RECORD}: the instrument refused its run: ${rec.problems[0]}`);
  if (rec.dirty) throw new Error(`${RECORD}: measured on a tree changed from ${rec.commit}`);
  for (const r of rec.rows) aheadIn(r);
  return rec;
}

/** A row of the record the site cannot show: the build stops, naming it. */
function refuse(r, why) {
  throw new Error(`${RECORD}: ${why}, on ${r.app}: ${r.what}`);
}

/** **Who the instrument found ahead in a row**, by its verdict: Pleris,
 * ahead of every other stack; each stack ahead of Pleris; or none, when
 * neither holds. A loss that names no stack stops the build. */
const AHEAD = new Map([
  ["win", () => ["Pleris"]],
  ["loss", (r) => (r.better.length ? r.better : refuse(r, "a loss that names no stack ahead of Pleris"))],
  ["neither", () => []],
]);

/** Who is ahead in a row; a verdict the site does not know stops the build. */
function aheadIn(r) {
  const ahead = AHEAD.get(r.verdict) ?? (() => refuse(r, `a verdict the site does not know, ${r.verdict}`));
  return ahead(r);
}

/**
 * **The rows of `/measured`**: the record's, by app and by what the instrument
 * calls each, under the page's own names. A row the record does not hold
 * stops the build, so a row the instrument renames or drops is never shown
 * from an old copy. `/measured/every-row` shows every row, these among them.
 *
 * The store's add is not here: Pleris's store shows an add before the server
 * answers, and ADR-0120's contract left that out of all three, so the Next.js
 * and SvelteKit stores wait for the server.
 */
export const SPEED = [
  {
    app: "todomvc",
    title: "TodoMVC, against TodoMVC's own React and Svelte apps",
    rows: [
      ["TodoMVC's specification: tests passed in Chromium, Firefox and WebKit", "TodoMVC's specification, tests passed in Chromium, Firefox and WebKit together (more is better)"],
      ["TodoMVC's own Cypress suite: tests passed", "TodoMVC's official Cypress suite, tests passed (more is better)"],
      ["Ready to use, first visit, Slow 4G", "interactive, ms, median (chromium, cold, slow-4g)"],
      ["Ready to use, the next visit, Slow 4G", "interactive, ms, median (chromium, warm, slow-4g)"],
      ["First paint, Slow 4G", "first contentful paint, ms, median (chromium, cold, slow-4g)"],
      ["A todo added, to its frame, Slow 4G", 'interaction "add" to its frame, ms, median (chromium, cold, slow-4g)'],
      ["A todo toggled, to its frame, Slow 4G", 'interaction "toggle" to its frame, ms, median (chromium, cold, slow-4g)'],
      ["A filter, to its frame, Slow 4G", 'interaction "filter" to its frame, ms, median (chromium, cold, slow-4g)'],
      ["Bytes downloaded on a first visit", "first load, bytes received as each host sent them (Chromium, cold)"],
      ["Requests on a first visit", "first load, requests (Chromium, cold)"],
    ],
  },
  {
    app: "store",
    title: "A store, against the same store in Next.js and SvelteKit",
    rows: [
      ["Bug classes it lets ship, of five tested", "the museum's bug classes the stack lets ship (fewer is better)"],
      ["Twelve changes, each written unsafely: how many its own checker catches", "the twelve changes: unsafe versions the stack's own checker refuses or warns of (more is better)"],
      ["Twelve changes: lines changed in all", "the twelve changes: lines changed in all"],
      ["Lines of the app, with the server code it needs in another language", "source the developer writes: app lines plus the code it needs in its server in another language"],
      ["Ready to use, first visit, Slow 4G", "interactive, ms, median (chromium, cold, slow-4g)"],
      ["Ready to use, the next visit, Slow 4G", "interactive, ms, median (chromium, warm, slow-4g)"],
      ["Bytes downloaded on a first visit", "first load, bytes received as each host sent them (Chromium, cold)"],
      ["Server CPU a request, under load, ms", "server CPU per request, ms, median"],
      ["Server memory at its peak, under load, MiB", "server resident memory at its peak under load, MiB, median"],
      ["Latency under load, median, ms", "latency under load, p50, ms, median"],
      ["Requests a minute from an idle page", "requests an idle visitor's page makes a minute (20 visitors, a browser context each), median"],
      ["Server CPU for 20 idle pages, ms a second", "server CPU, ms a second, for 20 idle visitors, median"],
    ],
  },
  {
    app: "rows",
    title: "A list of a thousand rows, against the same list in React and Svelte, each written by this project",
    rows: [
      ["Lines of the app", "source the developer writes: app lines"],
      ["Ready to use, first visit, Slow 4G", "interactive, ms, median (chromium, cold, slow-4g)"],
      ["First paint, Slow 4G", "first contentful paint, ms, median (chromium, cold, slow-4g)"],
      ["A thousand rows made, to their frame", 'interaction "create 1,000 rows" to its frame, ms, median (chromium, cold)'],
      ["A thousand rows added, to their frame", 'interaction "append 1,000 rows" to its frame, ms, median (chromium, cold)'],
      ["A thousand rows replaced, to their frame", 'interaction "replace all rows" to its frame, ms, median (chromium, cold)'],
      ["Every tenth row changed, to its frame", 'interaction "update every 10th row" to its frame, ms, median (chromium, cold)'],
      ["A row selected, to its frame", 'interaction "select a row" to its frame, ms, median (chromium, cold)'],
      ["Two rows swapped, to their frame", 'interaction "swap two rows" to its frame, ms, median (chromium, cold)'],
      ["A row removed, to its frame", 'interaction "remove a row" to its frame, ms, median (chromium, cold)'],
      ["Every row cleared, to its frame", 'interaction "clear all rows" to its frame, ms, median (chromium, cold)'],
      ["Bytes downloaded on a first visit", "first load, bytes received as each host sent them (Chromium, cold)"],
      ["Requests on a first visit", "first load, requests (Chromium, cold)"],
    ],
  },
];

/** **Where Pleris stands**, over the whole record, not the rows a page
 * chose: the rows it is ahead in, and those another stack is ahead in. */
export function standing(rec) {
  const count = (verdict) => rec.rows.filter((r) => r.verdict === verdict).length;
  return `Of the ${rec.rows.length} rows Pleris’s head-to-head measures, it is ahead in ${count("win")} and behind in ${count("loss")}: those ${count("loss")} rows are the work.`;
}

/** The record's row for an app and what the instrument calls it: exactly
 * one, or the build stops. */
function recordRow(rec, app, what) {
  const found = rec.rows.filter((r) => r.app === app && r.what === what);
  if (found.length !== 1) throw new Error(`${RECORD} holds ${found.length} rows for ${app}: ${what}`);
  return found[0];
}

/** A row: its values, each stack the instrument found ahead marked, and who
 * that is, in words, for a reader who sees no mark. */
function verdictRow(label, r, stacks) {
  const ahead = aheadIn(r);
  const cells = stacks.map((s) => {
    const v = r.values.find((x) => x.label === s);
    return `<td${ahead.includes(s) ? ' class="best"' : ""}>${v ? escapeHtml(v.shown) : "–"}</td>`;
  });
  return `<tr><th scope="row">${escapeHtml(label)}</th>${cells.join("")}<td>${ahead.length ? escapeHtml(ahead.join(", ")) : "None"}</td></tr>`;
}

/** A table of the record's rows (`[label, row]`), by its name: a column for each stack,
 * in the order the record names them, and a last one for who is ahead. */
function verdictTable(name, rows) {
  const stacks = [...new Set(rows.flatMap(([, r]) => r.values.map((v) => v.label)))];
  const head = [...stacks, "Ahead"].map((name) => `<th scope="col">${escapeHtml(name)}</th>`).join("");
  return tableBox(name, "bench", `<th scope="col">Measured</th>${head}`, rows.map(([label, r]) => verdictRow(label, r, stacks)));
}

function benchTable(t, rec) {
  return `<h2>${escapeHtml(t.title)}</h2>
${verdictTable(t.title, t.rows.map(([label, what]) => [label, recordRow(rec, t.app, what)]))}`;
}

/** Where a record's numbers come from: the commit measured, the day, the
 * machine, and the record and its commands at the commit that holds them. */
function provenance(rec) {
  return `Measured at <a href="${REPO}/commit/${rec.commit}">${rec.commit.slice(0, 8)}</a> on ${rec.finished.slice(0, 10)}, on one PC (${escapeHtml(rec.machine)}): <a href="${rec.link}">the record</a>, and <a href="${rec.commands}">the commands that wrote it</a>.`;
}

/** The store's rows about its add that count as Pleris's: the tables leave
 * them out as not alike, and the standing over the whole record does not. */
const addsWon = (rec) => rec.rows.filter((r) => r.app === "store" && r.what.startsWith('interaction "add"') && r.verdict === "win").length;

const UNSAFE = "docs/evidence/E14/unsafe-table.txt";

/** **The unsafe changes Pleris's checker lets through**, by what each one is,
 * from the record of the twelve (`just e14-unsafe-table`). It must count as
 * many as the head-to-head's row does. */
export function missed(rec, table = readFileSync(join(ROOT, UNSAFE), "utf8")) {
  const changes = [...table.matchAll(/^T\d\d {2}(.+?) {2,}controls at .*\n +pleris +(\w+)/gm)];
  const through = changes.filter(([, , stage]) => stage !== "check").map(([, what]) => what);
  const row = recordRow(rec, "store", "the twelve changes: unsafe versions the stack's own checker refuses or warns of (more is better)");
  const said = row.values.find((v) => v.label === "Pleris").shown;
  const counted = `${changes.length - through.length}/${changes.length}`;
  if (said !== counted) throw new Error(`the head-to-head says Pleris's checker catches ${said}, and ${UNSAFE} says ${counted}`);
  return through;
}

/** **What `/measured` shows**: what its tables are, the tables, and where
 * their numbers come from. */
export function speed(rec) {
  return `<p class="sub">Three apps against their rivals, by the project's own instrument, on one PC. A time is Chromium's, the median of ${rec.runs} runs; a server's number is the median of ${rec.serverRuns}. Slow 4G is Lighthouse's slow-phone profile, which also slows the CPU four times. A marked number is the instrument's verdict, and the last column names it: Pleris, ahead of both; each framework ahead of Pleris; or none, when neither holds.</p>
${SPEED.map((t) => benchTable(t, rec)).join("\n")}
<h2 id="missed">What Pleris’s own checker misses</h2>
<p>The store’s table counts twelve changes, each written the wrong way on purpose. Pleris’s compiler lets these through, and only a test finds them (<a href="${BLOB}/${UNSAFE}">the record of all twelve</a>):</p>
<ul>
${missed(rec).map((what) => `<li>${escapeHtml(what[0].toUpperCase() + what.slice(1))}.</li>`).join("\n")}
</ul>
<h2 id="where-from">Where the numbers come from</h2>
<p class="note-text">${provenance(rec)} Field performance is not claimed. An idle Pleris page asks for its live updates, which the other two stores do not have. The store's add is left out: Pleris's store shows it before the server answers, and the other two, as their shared contract wrote them, wait for the server. Of the rows Pleris is ahead in, ${addsWon(rec)} are about that add.${rec.stores ? ` ${rec.stores}` : ""} <a href="/measured/every-row">Every row the instrument measures</a>, in three browsers.</p>`;
}

/** **How the checks are checked**, counted when the site is built: the
 * mutants `python3 scripts/mutation_anchors.py` reads, each matching its
 * anchor exactly once, and the scripts that hold them. An anchor that does
 * not match stops the build, so the page never states a count that does not
 * hold. Until train-14 both counts were written here by hand, and only the
 * scripts' was checked: a mutant added to a script changed nothing. */
function mutationCounts() {
  const out = execFileSync("python3", [join(ROOT, "scripts/mutation_anchors.py")], { cwd: ROOT, encoding: "utf8" });
  const said = /mutation anchors: (\d+) mutants in (\d+) scripts, each matching once/.exec(out);
  if (!said) throw new Error(`mutation_anchors.py said nothing the build can read:
${out}`);
  const [mutants, scripts] = [Number(said[1]), Number(said[2])];
  const found = readdirSync(join(ROOT, "scripts")).filter((f) => f.endsWith("_mutations.py")).length;
  if (scripts !== found) throw new Error(`mutation_anchors.py read ${scripts} scripts, and scripts/ holds ${found}`);
  return { mutants, scripts };
}

/** **What is measured** (`/measured`): where Pleris stands over the whole
 * record, the rows worth reading first, and how the checks are checked. */
function measuredPage(rec) {
  const { mutants, scripts } = mutationCounts();
  return {
    path: "/measured",
    title: "Measured, losses included",
    description: "Pleris against React, Svelte, Next.js and SvelteKit, by the project's own instrument on one PC: what it is ahead in, and what it is behind in.",
    body: `<article class="prose wide">
<h1>Measured, losses included</h1>
<p class="lead">${standing(rec)}</p>
${speed(rec)}
<h2 id="checked">How the checks are checked</h2>
<p>A test that cannot fail checks nothing, so Pleris’s tests are tested too. ${scripts} scripts plant ${mutants.toLocaleString("en-US")} bugs in its own source, one at a time, and each must make a test fail: <a href="${TREE}/scripts">the scripts</a>.</p>
</article>`,
  };
}

/** **Every row the head-to-head measures** (`/measured/every-row`): each app's rows
 * in the instrument's own words, with its verdict on each. The tables on
 * `/measured` are chosen from these. A row of an app the site does not name
 * stops the build. */
export function measured(rec) {
  const count = (verdict) => rec.rows.filter((r) => r.verdict === verdict).length;
  const stray = rec.rows.find((r) => !SPEED.some((t) => t.app === r.app));
  if (stray) throw new Error(`${RECORD}: a row of an app the site does not name, ${stray.app}`);
  const tables = SPEED.map(
    (t) => `<h2 id="${t.app}">${escapeHtml(t.title)}</h2>
${verdictTable(t.title, rec.rows.filter((r) => r.app === t.app).map((r) => [r.what, r]))}`,
  );
  const shaped = rec.network ? ` The rows marked slow-4g are shaped as ${escapeHtml(rec.network)}.` : "";
  return {
    path: "/measured/every-row",
    title: "Every row measured",
    description: `Every row of Pleris's head-to-head against React, Svelte, Next.js and SvelteKit, with the instrument's verdict on each: ${count("win")} rows where Pleris is ahead, ${count("loss")} where another stack is.`,
    body: `<article class="prose wide">
<p class="crumbs"><a href="/measured">Measured, losses included</a></p>
<h1>Every row measured</h1>
<p class="lead">Each row of the head-to-head that Pleris is in, in the instrument's words, with its verdict: Pleris ahead of every other stack in ${count("win")}, another stack ahead of Pleris in ${count("loss")}, and neither in ${count("neither")}.</p>
<p>${provenance(rec)} A time is the median of ${rec.runs} runs, and a server's number the median of ${rec.serverRuns}.${shaped} A marked number is the instrument's verdict, and the last column names who is ahead. A row near the line between two verdicts can fall either side of it from one run to the next.</p>
${tables.join("\n")}
</article>`,
  };
}

/** The two pages for an address with nothing at it: the site's, and the
 * codes'. */
const NOT_FOUND = {
  site: {
    path: "/404",
    title: "Not found",
    lead: "There is no page at this address.",
    links: '<a href="/">Pleris</a> · <a href="/guide/">The guide</a> · <a href="/e/">Error codes</a>',
  },
  codes: {
    path: "/e/404",
    title: "No such code",
    lead: "The compiler prints no code with this number.",
    links: '<a href="/e/">Every code</a>, with its rule.',
  },
};

function notFound(inCodes) {
  const { path, title, lead, links } = inCodes ? NOT_FOUND.codes : NOT_FOUND.site;
  return {
    path,
    title,
    description: "There is no page here.",
    body: `<article class="prose">
<h1>${title}</h1>
<p class="lead">${lead}</p>
<p>${links}</p>
</article>`,
  };
}

// --- the policy and the rest -------------------------------------------------

/** **The guide's Markdown, for an agent** (`llms.txt`): each page as it is
 * in the repository, its links made whole, so that a reader with no
 * browser follows them. */
function markdownCopy(md) {
  return md.replace(/\]\(([^)\s]+)\)/g, (_, url) => `](${copyLink(url)})`);
}

/** A link of the guide's Markdown, made whole: to a page of the guide, that
 * page's Markdown here; to anything else, where `guideLink` sends it. */
function copyLink(url) {
  const [path, hash] = url.split("#");
  const page = ABSOLUTE.test(url) ? null : guidePageAt(path);
  return page ? `${ORIGIN}/guide/${page.name}.md${hash ? `#${hash}` : ""}` : guideLink(url);
}

/** **What an agent reads first** (llmstxt.org): what Pleris is, and where
 * the guide and the codes are, as Markdown. */
function llms(codeCount) {
  const pages = GUIDE.map((p) => `- [${p.short}](${ORIGIN}/guide/${p.name}.md): ${p.about}`).join("\n");
  return `# Pleris

> Pleris is a language for web apps, with a compiler and a server for it. You write the data, the server's reads and writes, and the pages in one language, and the compiler refuses programs with whole classes of bugs that TypeScript, React, Next.js and Svelte let through. A research project, not released yet.

Every example in the guide is a whole program that a test compiles. Every diagnostic the compiler prints carries a code, such as \`[PW0606]\`, and ${ORIGIN}/e/PW0606 explains it: ${codeCount} codes, from the compiler's registry.

## The guide

${pages}

## Optional

- [Error codes](${ORIGIN}/e/): one page for each code, with its rule
- [Source](${REPO}): the compiler, the server, the decisions (ADRs) and their evidence
`;
}

/** What each response says beside the page (`_headers`): the pages' policy
 * allows their one style and the lessons' page style, each by its hash;
 * scripts and the compiler's module from this origin alone, which the home
 * page and the lessons load; and nothing else. No page may be framed or
 * framed into another's.
 *
 * One rule holds for every path. Cloudflare joins the values two matching
 * rules give a header, so a looser policy for some paths would not loosen
 * anything, and a rule for `/` cannot take away what `/*` sets after it. That
 * the other pages hold no script is held by the site's test. */
function headers() {
  return `/*
  Content-Security-Policy: default-src 'none'; style-src '${STYLE_HASH}' '${PAGE_STYLE_HASH}'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=()
  Cross-Origin-Opener-Policy: same-origin
  Cross-Origin-Resource-Policy: same-origin
  Strict-Transport-Security: max-age=63072000; includeSubDomains; preload

/favicon.svg
  Cache-Control: public, max-age=86400
`;
}

/** The compiler, built for a browser (`just site-compiler`). */
const COMPILER = join(ROOT, "target/wasm32-unknown-unknown/browser/pw_playground.wasm");

/** `check(source, lesson)`, from the module the site serves. */
export async function compiler() {
  if (!existsSync(COMPILER)) throw new Error(`${COMPILER} is not built: run \`just site-compiler\` first`);
  return checker(await WebAssembly.compile(readFileSync(COMPILER)));
}

/** Writes the site into `out`. Returns what it wrote, by path. */
export async function build(out = join(SITE, "dist")) {
  examples.clear();
  rmSync(out, { recursive: true, force: true });
  const check = await compiler();
  const rec = record();
  // The guide first: its pages keep the examples a code's page shows.
  const pages = GUIDE.flatMap((entry, i) =>
    entry.name === "learn" ? learnPages({ md: LEARN, link: guideLink, check, rec, keep: keepEdit }) : [guidePage(entry, i)],
  );
  const catalog = codes();
  const app = readFileSync(join(ROOT, "examples/notes/Notes.pw"), "utf8");
  pages.push(...codePages(catalog), home({ check, rec, standing: standing(rec), app, repo: REPO }));
  pages.push(measuredPage(rec), measured(rec), notFound(false), notFound(true));
  const written = writePages(out, pages);
  writeFiles(out, pages, catalog);
  return { written, catalog };
}

function codePages(catalog) {
  return [
    codesIndex(catalog),
    ...catalog.active.map((c) => codePage(c)),
    ...catalog.retired.map((c) => retiredPage(c)),
    ...catalog.renumbered.map((c) => renumberedPage(c)),
  ];
}

/** Each page, written to the file it is served from. Returns each page's
 * HTML, by path. */
function writePages(out, pages) {
  const written = new Map();
  for (const p of pages) {
    const file = join(out, fileOf(p.path));
    mkdirSync(dirname(file), { recursive: true });
    const html = page(p);
    writeFileSync(file, html);
    written.set(p.path, html);
  }
  return written;
}

/** The rest: the static files, the guide's Markdown, `llms.txt`, the
 * policy and the sitemap. */
function writeFiles(out, pages, catalog) {
  for (const f of readdirSync(join(SITE, "static"))) copyFileSync(join(SITE, "static", f), join(out, f));
  mkdirSync(join(out, "client"));
  for (const f of readdirSync(join(SITE, "client"))) copyFileSync(join(SITE, "client", f), join(out, "client", f));
  copyFileSync(COMPILER, join(out, "client/pleris.wasm"));
  for (const p of GUIDE) {
    writeFileSync(join(out, "guide", `${p.name}.md`), markdownCopy(readFileSync(join(ROOT, "docs/guide", `${p.name}.md`), "utf8")));
  }
  writeFileSync(join(out, "llms.txt"), llms(catalog.active.length));
  writeFileSync(join(out, "_headers"), headers());
  writeFileSync(join(out, "sitemap.xml"), sitemap(pages));
}

function sitemap(pages) {
  const listed = pages.filter((p) => !p.path.endsWith("404")).map((p) => `<url><loc>${ORIGIN}${p.path}</loc></url>`);
  return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${listed.join("\n")}\n</urlset>\n`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const out = process.argv[2] ?? join(SITE, "dist");
  const { written, catalog } = await build(out);
  console.log(`pleris.dev: ${written.size} pages (${catalog.active.length} codes) in ${out}`);
}
