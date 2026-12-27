// **The home page**: one bug, refused, in a program a reader can change; the
// same bug where it ships; the bugs a reader has met, each with the line that
// closes it; the whole app; what is measured, a loss beside the win; and who
// should not use it yet. Each part leads to a lesson or a page that shows it.

import { edited } from "./client/edit.mjs";
import { escapeHtml, paint } from "./client/highlight.mjs";
import { noteOf, pageFrame, programFigure } from "./learn.mjs";

/** The program the page opens on, as it is refused, and the edit that
 * repairs it. The build runs both. */
export const HERO = {
  program: `module Notes

import capability.{ User, UserId }

type Note = Note { author: UserId, text: String }

table Notes
    row   Note
    key   author, text
    owned by author

query MyNotes(me: User<UserId>) -> List<Note>
    cache shared
{
    Notes.of_author(me)
}`,
  repair: "-    cache shared\n+    cache private",
  code: "PW5001",
};

/** The same mistake in TypeScript, which has no word for it. */
const ELSEWHERE = `export async function GET() {
  const notes = await notesOf(await currentUser());
  return Response.json(notes, {
    headers: { "Cache-Control": "public, max-age=60" },
  });
}`;

/** Bugs as the people who meet them report them, each with the line of
 * Pleris that closes it and the lesson that breaks it. */
const REPORTS = [
  {
    said: "I added it and it isn’t there. I reloaded, and it is.",
    line: "invalidates   AllNotes()",
    closed: "A write says what it makes out of date. Leave one out and the compiler names it, unless the read says how old its answer may be.",
    at: "/learn/something-you-can-add-to#forget-what-it-changes",
  },
  {
    said: "I pressed it once and it ordered twice.",
    line: "idempotent_by PressId",
    closed: "Each press carries its own id, and the server runs a press once, however often it arrives. Pressing twice is still two presses.",
    at: "/learn/something-you-can-add-to#forget-that-it-can-arrive-twice",
  },
  {
    said: "I press Save and nothing happens.",
    line: 'Err(note) => said = "You already have that one."',
    closed: "A failure the page has no answer for does not compile. Saying nothing is still allowed, but somebody has to write it.",
    at: "/learn/when-the-answer-is-no#forget-the-failure",
  },
  {
    said: "It let me fill in the whole form, then said I’m not allowed.",
    line: "hidden={!SignedIn}",
    closed: "The page asks what the server will ask. A form that only signed-in readers may send, shown to everyone, does not compile, unless the page marks it as one that may be refused.",
    at: "/learn/who-may-add#show-the-form-to-everyone",
  },
  {
    said: "I can see somebody else’s notes.",
    line: "owned by author",
    closed: "A row belongs to its author, and each reader is given their own. A read of everybody’s does not compile, unless the table says it is public.",
    at: "/learn/whose-notes-they-are#read-everybodys",
  },
  {
    said: "I searched for milk and got the results for mil.",
    line: "on_key_change cancel",
    closed: "A question that changes says what becomes of the one already on its way.",
    at: "/learn/a-question-that-changes#leave-the-old-question-running",
  },
  {
    said: "The link in the footer is broken.",
    line: '<a href="/about">About</a>',
    closed: "A link is checked against the pages the app has.",
    at: "/learn/a-page#mistype-the-link",
  },
];

/** One row of the record, by app and by what the instrument calls it: each
 * stack's value, as the record writes it. */
function valuesOf(rec, app, what, verdict) {
  const found = rec.rows.filter((r) => r.app === app && r.what === what);
  if (found.length !== 1) throw new Error(`the record holds ${found.length} rows for ${app}: ${what}`);
  if (found[0].verdict !== verdict) throw new Error(`the home page calls this row a ${verdict}, and the record a ${found[0].verdict}: ${what}`);
  return Object.fromEntries(found[0].values.map((v) => [v.label, v.shown]));
}

/** The two rows the home page states: one Pleris is ahead in, and the one it
 * is furthest behind in. */
export function winAndLoss(rec) {
  const win = valuesOf(rec, "todomvc", "interactive, ms, median (chromium, cold, slow-4g)", "win");
  const loss = valuesOf(rec, "store", "source the developer writes: app lines plus the code it needs in its server in another language", "loss");
  const own = valuesOf(rec, "store", "source the developer writes: app lines", "loss");
  const lines = (s) => Number(s).toLocaleString("en-US");
  return `<dl class="scores">
<div><dt>Ahead</dt><dd>TodoMVC on a slow phone network is ready to use in <strong>${win.Pleris}</strong> on a first visit. TodoMVC’s own React app takes ${win.React}, and its Svelte app ${win.Svelte}.</dd></div>
<div><dt class="behind">Behind</dt><dd>The store app takes <strong>${lines(loss.Pleris)} lines</strong>: ${lines(own.Pleris)} of Pleris, and the rest Rust that keeps its data. The same store is ${lines(loss["Next.js"])} lines in Next.js and ${lines(loss.SvelteKit)} in SvelteKit.</dd></div>
</dl>`;
}

/** The bug museum, by the framework each bug is shown in. */
export function museum(rec) {
  const v = valuesOf(rec, "store", "the museum's bug classes the stack lets ship (fewer is better)", "win");
  const [[ours, all], [next], [svelte]] = ["Pleris", "Next.js", "SvelteKit"].map((stack) => {
    const read = /^(\d+)\/(\d+)(?: \(shown in it\))?$/.exec(v[stack] ?? "");
    if (!read) throw new Error(`the record's museum row does not count ${stack}'s: ${v[stack]}`);
    return read.slice(1).map(Number);
  });
  // Each bug is shown in one framework, and nothing is said of the other.
  if (ours !== 0 || next + svelte !== all) throw new Error("the home page says each of the museum's bugs is shown in one framework and none in Pleris, and the record does not");
  const word = (n) => ["none", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"][n] ?? n;
  const said = `${word(all)} are reproduced so far, ${word(next)} in Next.js and ${word(svelte)} in SvelteKit, and Pleris stops all ${word(all)}.`;
  return said[0].toUpperCase() + said.slice(1);
}

function hero(check) {
  const said = check(HERO.program);
  const [finding] = said.findings;
  if (said.findings.length !== 1 || finding.code !== HERO.code) throw new Error(`the home page's program is refused otherwise than with ${HERO.code}:\n${said.printed}`);
  const repaired = check(edited(HERO.program, HERO.repair));
  if (!repaired.ok) throw new Error(`the home page's repair does not compile:\n${repaired.printed}`);
  const line = HERO.program.slice(0, finding.start).split("\n").length - 1;
  return programFigure({
    id: "program",
    label: "A Pleris program, Notes.pw",
    program: HERO.program,
    marks: [{ ...finding, kind: "bad" }, ...finding.related.map((r) => ({ ...r, kind: "see" }))],
    state: { ok: false },
    note: {
      kind: `note bad at-${line}`,
      html: `${noteOf(finding, line)}<p data-live hidden><button type="button" class="button" data-edit="${escapeHtml(HERO.repair)}" data-fix hidden>Make it private</button></p>`,
    },
    holds: "It compiles. `MyNotes` is kept for one reader at a time.",
  });
}

function report(r) {
  // Seven links say "Try it": what each tries is said to a reader who hears
  // them in a list, away from what stands around them.
  const tries = r.at.split("#")[1].replaceAll("-", " ");
  return `<li><blockquote><p>${escapeHtml(r.said)}</p></blockquote>
<div><pre tabindex="0"><code>${paint(r.line)}</code></pre><p>${escapeHtml(r.closed)} <a href="${r.at}">Try it<span class="unseen">: ${tries}</span></a></p></div></li>`;
}

export function home({ check, rec, standing, app, repo }) {
  const given = { notes: ["Buy milk", "Ring the plumber"], "SignedIn~holds": true };
  const drawn = check(app, { program: app, given });
  if (!drawn.page) throw new Error("examples/notes does not draw its page on the home page");
  const body = `<section class="hero">
<h1>Building the perfect web framework.</h1>
<p class="lead">Most code never says whose data it is, so nothing can check it. Pleris is a language for web apps in which it does, and the compiler checks every query, cache and page against it.</p>
</section>
${hero(check)}
<p class="under">One word is wrong in this program: <code>shared</code>. It puts one person’s notes in the cache that answers everybody. <span data-live hidden>This is the compiler itself, running in your browser, so change anything.</span></p>

<section class="section">
<h2>The same mistake, where it ships</h2>
<div class="pair">
<pre tabindex="0"><code>${escapeHtml(ELSEWHERE)}</code></pre>
<div>
<p>Here the wrong word is <code>public</code>. Every type is right, so TypeScript has nothing to say. The tests pass too, because the tests have one user.</p>
<p>Nobody was careless. The program had no place to write down that these notes belong to somebody, so the fact stayed in somebody’s head.</p>
<p>We keep <a href="${repo}/tree/master/benchmarks/museum">a museum of bugs like this one</a>, each reproduced in Next.js or SvelteKit. ${museum(rec)}</p>
</div>
</div>
</section>

<section class="section">
<h2>You have read these bug reports</h2>
<p class="sub">Each one is a fact the program left out. In Pleris the fact is a line of the program, and the compiler holds the rest of the program to it.</p>
<ul class="reports">
${REPORTS.map(report).join("\n")}
</ul>
</section>

<section class="section">
<h2>The rest is left out, because it follows</h2>
<div class="pair app">
${pageFrame(drawn.page, 230, "A page of notes, with a Remove button beside each", given)}
<div>
<p>This app is one file of ${app.trimEnd().split("\n").length} lines. It signs you in and keeps your notes to yourself. It shows a note before the server answers and takes it back if the answer is no. Open it in two tabs, and each follows the other.</p>
<p>It has no API route, no fetch, no refetch, no second copy of the list and no socket. You said whose notes they are, who may add one and what that makes out of date. The compiler refuses a cache, a read or a form that goes against that, and the rest is worked out from it.</p>
<p><a class="button primary" href="/learn/">Build it in ten steps</a></p>
</div>
</div>
</section>

<section class="section">
<h2>Measured, losses included</h2>
${winAndLoss(rec)}
<p class="sub">${standing} <a href="/measured">See what is measured</a>.</p>
</section>

<section class="section" id="status">
<h2>Should you use it?</h2>
<p class="sub">Not yet, for anything people depend on. Pleris is a research project and is not released. <a href="/guide/questions">Questions people ask first</a> says who makes it, what it works with and what it cannot do.</p>
<div class="weigh">
<div><h3>What is missing</h3>
<ul>
<li>A release: today you build the compiler from its source.</li>
<li>A sign-in tried with Google itself. It is built, and has been tested only against stand-ins.</li>
<li>More than one server in production, and a static or edge build.</li>
<li>A project file, a <code>pw new</code>, and support in your editor.</li>
<li>Packages from npm, and other people’s answers.</li>
</ul>
<p><a href="/guide/why#what-it-does-not-do-yet">The whole list</a></p></div>
<div><h3>What is worth doing now</h3>
<ul>
<li><a href="/learn/">Learn it here</a>, in ten steps, with nothing to install.</li>
<li><a href="/guide/tutorial">Run an app on your own machine</a> with the tutorial.</li>
<li>Read <a href="/e/">what the compiler refuses</a>, a page for each rule.</li>
<li>Follow the work <a href="${repo}">on GitHub</a>, where every decision is written down with its reasons.</li>
</ul></div>
</div>
</section>

<section class="section last">
<h2>Lacking nothing</h2>
<p class="lead">The name is Greek: <span lang="el">πλήρης</span>, full, complete, lacking nothing. That is the aim: one language for all of a web app, in which every bug a compiler could rule out is ruled out. It is not there yet, and this site says where it falls short.</p>
<p><a class="button primary" href="/learn/a-page">Start with a page</a></p>
</section>`;
  return {
    path: "/",
    title: "Pleris, a language for web apps",
    teaches: true,
    description:
      "In Pleris you say whose data it is, who may change it and what a change makes out of date, and the compiler checks every query, cache and page against it. Try it in the page.",
    body,
  };
}
