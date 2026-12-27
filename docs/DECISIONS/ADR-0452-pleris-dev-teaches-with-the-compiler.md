# ADR-0452: pleris.dev teaches one app a step at a time, with the compiler on the page

Status: proposed 2026-12-25, on the owner's request of the same day: "it would
be helpful if we could somehow magically figure out how to teach things more
gradually to get the reader into the position where its obvious to them that
pleris is the choice to use". Milestone: E14. Amends ADR-0408 (where the
measured rows are shown) and ADR-0343 (one more kind of example the guide's
test runs).

## Context

pleris.dev was true and dense. Its home page showed no Pleris program: three
TypeScript snippets, three excerpts of errors about code the reader had not
seen, and then sixteen measured rows. The guide began with the whole case for
the language and a tour of it. Nothing on the site let a reader do anything.

Seventeen sites and guides were read for how each teaches (Elm, Rust, Gleam,
Roc, TypeScript, Zig, Unison, Elixir, Phoenix, Zod, Effect, SQLite, the Go
tour, Learn Git Branching, Ciechanowski, Comeau, Diátaxis), by their text and
not their motion or layout. What the ones that teach well share:

- they start from a bug the reader knows, before any new syntax (TypeScript);
- one small program grows, one change a step (the Rust book's guessing game,
  TypeScript's four frames);
- the reader causes the failure (Gleam's "uncomment this line");
- they say when not to use the thing (SQLite's "when to use").

And what the weaker ones share: a list of benefits before the idea they follow
from, and an unrelated snippet for each.

## Decision

1. **The home page is one program, refused, and one word that repairs it.** Over
   it stands the owner's headline, "Building the perfect web framework." The
   rebuild had put a line about the program in its place, unasked and unsaid,
   and the owner put theirs back (2026-12-26). The
   compiler's note stands beside the line it is about, with the button that
   makes the repair. Then the same mistake in a framework the reader knows,
   seven bug reports each beside the line of Pleris that rules it out, the
   finished app, one measured win and one loss, and whether to use Pleris yet,
   which is answered "Not yet, for anything people depend on".
2. **Ten lessons build one app** (`docs/guide/learn.md`, on the site at
   `/learn/`). Each adds one idea and marks the lines it added, and all but
   the last then break it on purpose. The ninth, a search, is a page of its
   own. The last program is `examples/notes/Notes.pw`, byte for byte.
3. **A mistake is an edit, not a second program.** A ` ```diff fails=PW… `
   block in the guide is applied to the last program that compiled. It must
   fit there in exactly one place, and what it makes must fail with exactly
   the codes it names and print what the page shows. So a lesson cannot show
   a mistake its own program could not hold.
4. **The compiler runs in the reader's browser.** `compiler/pw-playground` is
   the checker as WebAssembly, printing through the same report `pw check`
   prints through (`compiler/pw-core/src/report.rs`). The site's build asks it
   too, so a page's words and the browser's answers have one source.
   A page is drawn from the program as the reader has it: each signal's first
   value, and what the page works out, by running the function the compiler
   makes of each expression (ADR-0226). Only what a server alone has is
   given: what the page's queries answer, and which predicates hold for its
   reader. The caption says each one that the page was given, and no other. An
   answer is the lesson's own query's: it is given while the query's compiled
   code and contract, what it is asked with and the program's tables are the
   lesson's own. A page that asks for any other answer is not drawn, whether
   or not it shows it, since a server that gets no answer sends no page. The
   caption names what it needs.
   A function has what `pw-dev-server` gives one run, 50,000,000 of the
   engine's fuel and 16 MiB. A browser counts neither, so the compiler's
   module is written again to count for itself, never less than the engine
   would, and it stops itself (`src/meter.rs`). Its thread is not relied on to
   stop it, since WebKit runs WebAssembly on in a worker that was terminated.
5. **It costs nothing until it is used.** The module is 5.6 MB, 1.6 MB
   compressed. A worker fetches it at the reader's first change to a program.
   Before that, and with no script at all, the page already holds its program,
   what the compiler says of it and the page it makes.
6. **The policy stays closed.** Scripts come from this origin alone, and
   `'wasm-unsafe-eval'` allows compiling WebAssembly and no other evaluation.
   No script or handler is written into a page. Only the home page and the
   lessons have a script. A lesson's drawn page is a sandboxed frame that runs
   nothing and, by a policy of its own, loads nothing: an `<img src>` typed
   into a program would otherwise be asked of this origin, a letter at a time.
   The policy is one for every path, since Cloudflare joins the values of two
   rules that set one header, so that no page's differs.
7. **The measured rows move off the home page.** `/measured` has the standing
   and the chosen tables, and every row is at `/measured/every-row`. ADR-0408's
   rules hold for each: the record's values, its verdicts, and no copy. The
   home page's win and loss are rows of the record too, and a row the record
   judges otherwise stops the build.

## Alternatives

- **Checking on a server.** It would send what a reader types off their
  machine, and be a service to run and to defend. Nothing of the checker needs
  one.
- **Recorded answers without a compiler.** The page's own mistakes could be
  played back. A reader's own edit could not, and it is the one that convinces.
- **An editor component** (CodeMirror, Monaco). A dependency, larger than the
  page, for a program of at most 81 lines. A `<textarea>` over the coloured
  text gives selection, a screen reader's reading and a phone's keyboard as the
  browser has them, and undo, since what a button changes is put in as typing.
- **Running the app itself on the page.** The lessons show the page the server
  first sends, which the checker's module can draw. A running app needs a
  server; the tutorial has one.

## Consequences

- Building the site needs a Rust toolchain with `wasm32-unknown-unknown`
  (`just site-compiler`), where it needed Node alone. `just evidence-gates`
  builds the module before the site's tests.
- A change to a diagnostic's words fails the guide's test until the lesson
  shows the new ones, as for the rest of the guide.
- Old links hold: `/guide/…`, `/e/…` and `/measured` keep their addresses.
  The full table, which was at `/measured`, is a link away from it.

## Acceptance

`just e14-site` records all of it in `docs/evidence/E14/site.txt`:

- the module's own tests, against `pw check`'s printed output;
- `site/build.test.mjs`: every lesson's program and each of its mistakes, the
  policy, the scripts and where they are, and the measured rows;
- `spikes/own-renderer/e2e-site`, in Chromium, Firefox and WebKit, under the
  site's own headers: the repair and putting it back by keyboard, the note
  level with its line, a reader's own edit, undo, an address typed into a
  program and asked of no one, a page that cannot be drawn and says so, a
  compiler that did not load and is asked for again, a count worked out of the
  reader's own expression, a page that would never be worked out, a caption
  that follows the program and that says, once a check has taken half a
  second, whose page it is, a slow program that no other but the last waits
  for, what is said of the home page's repair said of no other program, a page
  that stays where its reader has it, a lesson with no script, no page wider
  than a phone, and there a note right under its program and a field that
  Safari does not enlarge the page for, each answer said to a screen reader
  with its line and its reason, and a drawn page that is there to be read and
  that neither the Tab key nor a press goes into;
- twenty-six mutants (`scripts/site_mutations.py`), each killed by the test it
  names.

`compiler/pw-conformance/tests/page_meter.rs`, with the workspace's tests,
holds the count to the engine: a function given one unit of fuel fewer than
the engine takes stops, given its own memory answers alike, and given a page
less does not.

`just e14-guide` holds the lessons' edits and drives `examples/notes`.

The independent review of `6ee11833` found claims on the site that the
compiler disproves (that no read of another's rows can be written, that each
report's line is needed for the program to build, that the museum's bugs were
tried in both frameworks), an address typed into a program being asked of this
origin, undo lost after a new line, and an invitation to edit that never
showed. Its second reading, of `f11f0465`, found the home page saying of any
program that compiled that its query is kept for one reader, and the site
saying that the compiler holds a command to what its page hides, which it does
not: it holds the page to the command. Each is repaired, and what can be tested
is.

An automated review of `78d57c35` found that a drawn page could show what an
earlier program worked out: the count beside a field was given to the page by
its place in it, so `String.length(draft) + 1` still showed 8. The first values
of signals were given in the same way, over the program's own. No test had
changed an expression and read the page. Neither is given now, both are read
from the program, and tests hold it in the module, in the site's build and in
each engine.

The independent review of that repair, `f46aef29`, found more of the same
kind. The lessons' answers were given by name alone, so a search for "milk"
still listed both notes, and a query rewritten to answer nothing still showed
them. The caption kept saying what the lesson's page was given after an edit
gave it nothing. A function without end was left to a two-second limit on its
thread, which WebKit does not stop. And a text that begins with a byte order
mark lost it.

The next reading, of `6a472383`, which repaired those, found two ways more. A
query that a page asked and showed nothing of could fail on a server, which
then sends no page, and the page was drawn here. And a function was allowed
more than the tutorial's server allows it, twenty million calls and turns of a
loop and 64 MiB, so a page was drawn that the server would not start with. The
count that replaced it was first of instructions alone, and the test against
the engine showed what it left out: the bytes of each copy, and the memory a
module begins with. The reading also found the old caption standing while a
program was checked, and programs a reader had typed past waiting in a line.
Each is repaired and has a test.

Its last reading, of `02a26127`, could make no page false past the half second
a check is given. It found the note beside a program standing through a slow
check, as the caption had. The note now says that the program is being checked.

Safari itself, tried once the site was out (2026-12-26), found two faults on a
phone. The note's place beside its line was set as a margin whatever the
width, so at less than 960px a press on the home page put the compiler's
answer 333px under the program, in every browser; the test of a phone pressed
a button in a lesson alone, where a rule undid it. And an iPhone enlarged the
page at a tap into a program, whose text was under 16px. The place is now
given to the layouts that have a margin, and under a finger the text is 16px.

VoiceOver, on an iPad's Safari in Apple's simulator (iOS 26.5, 2026-12-26),
was then listened to by the words it reports having spoken. It read a lesson's
program, its code and its headings well, and what the eye has from a color or
a place it did not say. A drawn page was `inert`, to keep the Tab key out,
which kept the reading out too. An answer was "Does not compile", with neither
line nor reason. The lines a lesson adds were not named, a table and its rows
had no names, and seven links of the home page were each "Try it". Each is
said now. Of eight pages compared with the site as it was, at three widths in
light and dark, seven are the same to the pixel, and `/measured` differs in
its count of mutants alone. The site in an iPad's Safari itself, upright and
sideways, had nothing to repair.

**WebKit on Linux runs the compiler wrongly now and then** (Playwright's
build 2248, x64, 2026-12-26, on hosted runners). The home page's program,
checked by a new instance each time, stopped part way in 16 of 5,552 first
checks, at many places. Some said "access to a null reference", and the
module is valid WebAssembly 2.0, which has no type such an access is of. The
same check made again by a new instance answered all 16, and of the 587
answers compared none was wrong. The worker now makes such a check once more;
before, the page told the reader that the compiler was at fault. How the module
is loaded does not matter: streamed, from its bytes, or compiled in one step,
each lost its share (6 of 6,520 in all).

More rarely it ends the page's process. In two pages that went silent, of
3,717 visits, the worker's thread had crashed it and the kernel was still
writing its core, so the browser said nothing for as long as that took.
`e14-site` failed on a runner twice with the same signs, at `78d57c35` and at
`7b2dae3f`: a page that answered until the check, and then did not. A page
cannot catch that, and the test fails when it happens. On a Mac, WebKit lost
none of 890.

**Its cause, found the same day**: WebKit bug 308691, fixed in WebKit in
February 2026. A signal that arrives as a WebAssembly call ends writes over
where the interpreter was to go on from. The tests ran on Playwright 1.58.0,
whose WebKit is from before the fix; on 1.66.1, which they now run on, the
compiler failed none of 14,110 runs where 1.58.0 failed 10 of 3,629
([the record](../diagnostics/webkit-308691-2026-12-26.md)). The worker still
makes a stopped check once more, for readers whose WebKit is older.

## Not claimed

- That WebKit on Linux always answers a reader: one from before the fix does
  not (the paragraphs above). With four visits at once on four cores,
  6 of 3,717 also took over 12 s to open the page, before a script of ours
  asked for the compiler, and why is not known.
- That it reads well in every screen reader. VoiceOver was heard on an iPad's
  simulator alone, moved by its own commands and not by a finger, and no
  person who uses one has tried the site. NVDA, JAWS, TalkBack and VoiceOver
  on a Mac were not tried.
- That undo steps are the same everywhere. Chromium and Firefox take back a
  button's change and then the reader's own typing. WebKit, as the tests drive
  it, may take both back as one step, or stop after the first, as it does in a
  `<textarea>` with no script. In Safari 27.0.1 one undo took back a button's
  change; typing and then a button was not tried there.
- That it teaches better. No reader has been timed or asked. The survey gives
  reasons to expect it, and nothing here measures it.
- That the drawn page is the app: it is the first page the server would send,
  where its queries answer what the caption says. The queries themselves are
  not run, so a page that asks a changed one is not drawn.
- That every page a server sends is drawn here. A function well short of a
  server's limits may be refused here alone, as upper-casing a text of about
  half the length the server allows is. So may one that calls itself more than
  some thousand times deep, for which a browser's stack is smaller than the
  server's: by the review's measure 1,696 deep in WebKit and 3,944 in
  Chromium, where the server ran 10,600.
- That the drawn page looks as the app would. Its frame takes no style and
  loads no image that the program names, and the caption says so of a page
  that a reader gives either.
- That every page can be drawn here. One that works something out of a list
  (`List.length(notes)`), or through a type's member, compiles and is not drawn.
- That a phone's first check is quick. The module's size is measured; the time
  to fetch and start it on a slow network is not.
