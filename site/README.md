# pleris.dev

The project's site. `build.mjs` builds it into static HTML from the
repository:

- the home page (`home.mjs`): one program the compiler refuses, which a
  reader can repair on the page;
- the lessons (`learn.mjs`, from `docs/guide/learn.md`): one app a step at a
  time, each step's program checked in the reader's browser (ADR-0452);
- `/measured`, the head-to-head's record
  (`docs/evidence/E14/head-to-head.json`, ADR-0408), and every row of it;
- the guide (`docs/guide/*.md`);
- a page for every diagnostic code, from `docs/guide/diagnostics.md`, which
  `scripts/guide_diagnostics.py` writes from the compiler's registry.

Cloudflare serves the result as it is.

## Build and check

```sh
just site-compiler               # the compiler, as a browser runs it
node site/build.mjs              # into site/dist
node --test site/build.test.mjs
just site                        # builds it all and serves it on 127.0.0.1:7790
```

The build needs one thing built first, the compiler as WebAssembly
(`compiler/pw-playground`): it asks it what every lesson's program and
mistake gets, and puts the answers in the pages. It has no other dependency:
`markdown.mjs` reads the Markdown the guide writes. `serve.mjs` sends the
headers in `dist/_headers`, so a page meets the policy here that it will meet
in production. The tests hold:

- the reader, construct by construct;
- Pleris highlighting, which adds spans and changes no text;
- each of the lessons' mistakes, refused by the browser's compiler with the
  code and the words `pw check` prints;
- the whole built site:
  - every guide page, every lesson and every code has a page;
  - the pages that teach have one script, and no other page has any;
  - no page has a style the policy did not hash;
  - no internal link or anchor lands nowhere;
- what the pages show from the head-to-head's record: every value the
  record's, each row's winner as the instrument judged it, the standing
  over the whole record, every row on `/measured/every-row`, and no record the
  instrument refused, measured on a changed tree, or changed since its
  commit.

`just e14-site` runs these tests, the lessons in three browser engines
(`spikes/own-renderer/e2e-site`) and the mutation controls
(`scripts/site_mutations.py`).

The build reads the record at the commit that last changed it, and links
to it there: commit a new record before building from it, and deploy from
a pushed commit.

## What it serves

- **Pages:**
  - `/`, the home page;
  - `/learn/`, the lessons, and a page for each;
  - `/measured`, where Pleris stands in the head-to-head, and
    `/measured/every-row`, every row that Pleris is in, with the
    instrument's verdict on each;
  - `/guide/…`, the guide, in its reading order;
  - `/e/<code>`, a page for each code, retired codes and old numbers
    included. Where the guide has an example the compiler refuses with
    that code, the page shows it with the compiler's output;
  - `/e/`, every code, with its rule;
  - `/llms.txt`, what an agent reads first: what Pleris is, and where the
    guide is, as Markdown (`/guide/<page>.md`, each page with its links
    made whole). The guide is written for an AI agent as much as for a
    developer.
- **One script, where it teaches:** the home page and the lessons load
  `/client/editor.mjs`. On a reader's first change to a program it starts a
  worker with the compiler (`/client/pleris.wasm`, about 1.6 MB compressed),
  which checks the program on the reader's machine. A reader who changes
  nothing is not sent it. With no script a lesson has its program, the page
  it makes, and what the compiler says of each mistake; its buttons are not
  shown.
- **Nothing else runs or loads:** no script on any other page, no cookie,
  nothing from another origin, and nothing a reader types is sent anywhere.
  Cloudflare's own Network Error Logging headers stay: a
  browser reports a request that failed to Cloudflare, and nothing else.
  The zone's Real User Measurements are off, so Cloudflare injects no
  script.
- **Policy (`_headers`):** the one stylesheet is written into each page and
  allowed by its hash, and so is the one a lesson's drawn page uses. Scripts
  come from this origin alone, and `'wasm-unsafe-eval'` lets them compile
  WebAssembly and nothing else. HSTS is on, and no page may be framed. The
  policy is one for every path: Cloudflare joins the values of two rules that
  set one header, so a second policy could only narrow the first.
  `connect-src 'self'` lets the worker fetch the compiler, and a browser's
  own tools, such as Lighthouse, read `robots.txt` and `llms.txt`.

## Deploy

The site runs on Cloudflare's Workers static assets:

- **`pleris.dev`** (`wrangler.jsonc`) serves `dist` as it is. No Worker
  script runs, so a request costs nothing.
- **`www.pleris.dev`** (`www/`) answers every request with a 301 to the
  same path on `pleris.dev`.

Build first (`just site-compiler && node site/build.mjs`).

```sh
cd site && npx --yes wrangler@4.152.0 deploy
cd site/www && npx --yes wrangler@4.152.0 deploy
```

wrangler is pinned to 4.152.0, released 2026-10-22, with no patch release
since. Run `wrangler login` once, in a browser, before the first deploy.

## The runtime's codes

The browser runtime's refusal codes will get pages here too. Its log lines
will link to `pleris.dev/e/<code>`, from the change that gives them codes.

## Next: built with Pleris

This is the site where Pleris should prove itself, and it is not built with
Pleris yet. A Pleris app today runs on its own Rust server, which
Cloudflare's edge does not run, and Pleris has no static or edge build. The
site moves to Pleris when Pleris has:

1. **A static build:** `pw build` writing each known route's HTML (the
   guide's pages, the codes) at build time.
2. **Content Pleris can render:** the guide's Markdown as pages, or its
   content as Pleris data.
3. **A deploy target:** an edge or static host (Cloudflare's), or a hosted
   Pleris server.

Until then the content stays in the repository's Markdown. A Pleris build
can then take over this generator's job without moving any page.
