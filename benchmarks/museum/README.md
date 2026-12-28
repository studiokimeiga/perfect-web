# The bug museum

Bugs that shipped, or that documentation warns of, each reproduced so that it can be seen to happen. Every exhibit has two halves
([ADR-0342](../../docs/DECISIONS/ADR-0342-the-claim-measured.md)):

- **The bug, happening** in Next.js or in SvelteKit: the same small store, with
  the bug put in (G01's was there already), built and served, and a browser test
  that passes when the bug is there. The usual repair is then made, and the same
  test has to fail.
- **What Pleris does** with the same change to the same store: the compiler
  refuses it, by the code named here, or a test shows that it cannot happen.

| Exhibit | What goes wrong | Shown in | Pleris |
|---|---|---|---|
| [F01](F01-markup-from-text/exhibit.json) | Text another user wrote runs as script in a customer's page | SvelteKit | refused, [PW5010](https://pleris.dev/e/PW5010) |
| [G01](G01-retried-command-twice/exhibit.json) | One press is applied twice when its request is delivered twice | Next.js | refused, [PW0338](https://pleris.dev/e/PW0338) |
| [H07](H07-n-plus-one/exhibit.json) | One round trip per row, so a page's work grows with its list | Next.js | refused, [PW0405](https://pleris.dev/e/PW0405) |
| [J01](J01-stale-page-after-save/exhibit.json) | The page shown after a save is the one read before it | Next.js | cannot happen: a page is read after the save commits ([ADR-0280](../../docs/DECISIONS/ADR-0280-a-handler-navigates-after-its-command-commits.md)) |
| [J08](J08-shared-server-state/exhibit.json) | One customer's cart is shown to another, from state the server shares | SvelteKit | refused, [PW5001](https://pleris.dev/e/PW5001) |

An exhibit's `exhibit.json` says where the bug is written of, with a date and a
link, how it is reproduced, and why the change to the Pleris store is the same
one. Each bug is shown in one framework, and nothing is claimed of the others:
most of these can be written in any of them. Pleris missed H07 when the museum
first ran. A check that was being written at the time refuses it now (ADR-0340).

The exhibits are run by `just e14-museum`, and the last recorded run is
[docs/evidence/E14/museum.txt](../../docs/evidence/E14/museum.txt).
