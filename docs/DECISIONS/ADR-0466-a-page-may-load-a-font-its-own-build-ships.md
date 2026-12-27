# ADR-0466: a page may load a font its own build ships

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-27.
Milestone: E14 (charter §7.8, §8.1). Amends ADR-0333, as ADR-0416 did for a
stylesheet's images, and takes out a limit of ADR-0464.

## Context

A build can ship a font (`pw build --asset shop.woff2=shop.woff2`, ADR-0429), and
the host serves it as one. No page could use it. A page's policy begins at
`default-src 'none'` and named no source for a font, so a browser refused

    @font-face { font-family: Shop; src: url(/shop.woff2) }

at the page's own origin, in a stylesheet file and in a `<style>` alike, and the
page was shown in the font it falls back to. `pw check` and `pw build` said
nothing, and only a browser's console did.

Seen before the repair, in Chromium, Firefox and WebKit, under the policy the host
writes: both refused as `font-src`, and the text at its fallback's width.

ADR-0333's rule is that what a page may do is generated from what its build needs.
A font the build ships is something it needs, and the policy did not look.

## Decision

A build that ships a font gets `font-src 'self'` in the policy of each of its pages.
Any other build keeps the policy it had, to the byte. It is read from the build's
files when the host starts: a file beside its documents that this host serves as a
font, `.woff2` or `.woff` today, by the one table that says what it is served as.

**An answer that runs nothing keeps the policy it has** (`csp::BARE`). A page not
found, a page moved and the identity's own pages are the host's, and link no
stylesheet of the build's. The other answer it is sent with, a page rendered with
no runtime, is written by the renderer's own spike and by no app: `pw build` writes
no document. The other policies the host writes are a stored blob's and the
development payment provider's page, and neither shows a font.

## Why not

- **`font-src 'self'` for every build.** It is short and nearly harmless, and still
  what most pages have no use for, against ADR-0333.
- **Where a stylesheet names one**, as for an image (ADR-0416). An image is written
  in the stylesheet itself, and a font is a file: a build that ships it means to
  use it, whatever names it, a file, a `<style>` or a preload.
- **`data:` too.** A font written out in a stylesheet is a third larger, and is sent
  again whenever the sheet changes. A file of its own costs neither.
- **Refuse a `@font-face` in the compiler where no font is shipped.** `pw check`
  reads the sources, and an asset is named to `pw build` alone.

## Why this is safe

A font runs no script, and one from this origin sends nothing to another. No reader
chooses what is loaded: the policy is read from the build's files, and the
stylesheets that may name a font are the build's own. `script-src` and
`default-src 'none'` are as they were.

## Limits

- **`.woff2` and `.woff` alone.** The host has no type for a `.ttf` or an `.otf`,
  serves it as bytes, and a build that ships only such a file has pages that load no
  font.
- **Nothing says that a font is missing.** A `@font-face` at a path the build does not
  ship is refused by the browser, or answered 404, and neither `pw check` nor `pw
  build` reads it.
- **Every page of the build is allowed it**, whether or not it names one, since a
  navigation that keeps its layout keeps its first page's policy (ADR-0333).
- **Nothing preloads it.** What is shown before it arrives is `font-display`'s to say.
- **Another host's policy is its own.** pleris.dev's pages are served by a static
  host, from `site/build.mjs`, and load no font.
- **A `data:` image in a `<style>` is still refused** (ADR-0464), and allowed in a
  stylesheet file. It was looked at here. The host finds a file's by its text, and the
  compiler would have to allow in a `<style>` exactly what the host then finds: an
  escape or an `image-set("data:..")` is an address to one and not to the other, and
  what differs passes the check and is refused in the browser. One reading for both
  puts the compiler's reader into the production host, which links it for its tests
  alone.

## Acceptance

- `spikes/own-renderer/server/src/tests/page_policy.rs`: which files are a font; one
  policy with its source and one without, which differ in that alone; and every page
  of a build that ships one, beside the same build with none and a page not found.
- `e2e/lettering.spec.mjs` over `examples/lettering`, in three engines. Its font
  draws every character two ems wide, so the width of the text says whether it is
  used: from a file and from a `<style>`, nothing refused. The control is the same
  page under the policy without the font's source, which is shown in neither. A font
  of another origin, and one written out as `data:`, are refused still.
- The font is this repository's own: `scripts/make_blocks_font.py` makes it from
  nothing, byte for byte the same each time.
- `scripts/page_fonts_mutations.py`.

`just e14-page-fonts` records them.
