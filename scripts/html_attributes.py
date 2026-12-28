#!/usr/bin/env python3
"""Write the compiler's table of HTML's attributes from the standard's index.

ADR-0471: which attributes an element has is the HTML standard's to say, so the
table is made from its index and never written by hand. The index is one page,
https://html.spec.whatwg.org/multipage/indices.html. To make the table again,
save that page to a file and run, from anywhere:

    python3 scripts/html_attributes.py FILE DATE

where DATE is the day it was read, `2026-12-27`. With `--check` first it says
whether the two files it writes are what FILE and DATE make, and writes nothing.

The page says the same thing twice, for people to look up either way: a list of
elements, each with its attributes, and a list of attributes, each with its
elements. The table is both together, since each leaves something out that the
other has, which this prints. The list of elements is written beside the tests
too, as the standard has it: `tests/attribute_names.rs` holds the table to it.

The page is data. Nothing in it is run, and only names are taken from it: this
stops at a name that is not letters, digits and hyphens.
"""

import collections
import html
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TABLE = ROOT / "compiler/pw-core/src/html_attributes.rs"
LISTED = ROOT / "compiler/pw-core/tests/html_elements.txt"

# What the page calls elements that are no one element's name.
EVERY = "HTML elements"
NOT_ONE_NAME = {
    "autonomous custom elements",
    "form-associated custom elements",
    "MathML math",
    "SVG svg",
}


def text(cell):
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", cell))).strip()


def rows(page, start):
    """The cells of each row of the table that begins at `start`, its head
    aside. HTML lets a row and a cell go without an end tag, and these do."""
    at = page.index(start)
    table = page[at : page.index("</table>", at)]
    out = []
    for row in re.split(r"<tr[^>]*>", table)[1:]:
        cells = [text(c) for c in re.split(r"<t[dh][^>]*>", row)[1:]]
        if "<td" in row:
            out.append(cells)
    return out


def name(written):
    if not re.fullmatch(r"[a-z][a-z0-9-]*", written):
        sys.exit(f"not a name: {written!r}")
    return written


def read(page):
    """(elements, {attribute: elements}, elements that take any, what the
    list of elements says as {element: attributes}, the attributes whose
    presence is their value, the page's own date)"""
    listed, anything = {}, []
    for cells in rows(page, "List of elements"):
        if cells[0] in NOT_ONE_NAME:
            continue
        written = [a.strip().rstrip("*") for a in cells[-2].split(";")]
        if written[0] != "globals":
            sys.exit(f"{cells[0]}: does not begin with `globals`")
        for element in cells[0].split(","):
            element = name(element.strip())
            if "any" in written:
                anything.append(element)
            listed[element] = [
                name(a) for a in written[1:] if a != "any" and not a.startswith("on")
            ]

    indexed, boolean = collections.defaultdict(set), set()
    for cells in rows(page, "id=attributes-1>"):
        if cells[3].startswith("Boolean attribute"):
            boolean.add(name(cells[0]))
        # `source (in video or audio)`, and `video img`, which lacks its `;`.
        for element in re.split(r";|(?<=video) (?=img)", cells[1]):
            element = re.sub(r"\(.*", "", element).strip()
            if element == EVERY:
                indexed[name(cells[0])].add("*")
            elif element and element not in NOT_ONE_NAME:
                if element not in listed:
                    sys.exit(f"{cells[0]}: on no element there is: {element!r}")
                indexed[name(cells[0])].add(element)

    both = {a: set(on) for a, on in indexed.items()}
    for element, attributes in listed.items():
        for a in attributes:
            if element not in indexed.get(a, ()) and "*" not in indexed.get(a, ()):
                print(f"only the list of elements has `{a}` on `<{element}>`")
            both.setdefault(a, set()).add(element)
    for a, on in indexed.items():
        for element in sorted(on - {"*"}):
            if a not in listed[element] and "*" not in on:
                print(f"only the list of attributes has `{a}` on `<{element}>`")
    dated = re.search(r"Last Updated <span class=pubdate>([^<]+)<", page)
    return listed, both, anything, boolean, dated[1] if dated else sys.exit("no date")


def table(listed, both, anything, boolean, updated, read_on):
    def quoted(names):
        return ", ".join(f'"{n}"' for n in names)

    every = sorted(a for a, on in both.items() if "*" in on)
    lines = "\n".join(
        f'    ("{a}", &[{quoted(sorted(on - {"*"}))}]),'
        for a, on in sorted(both.items())
        if on - {"*"} and "*" not in on
    )
    return f"""\
//! **Which attributes HTML gives each element** (ADR-0471), as the HTML
//! standard's own index says:
//! <https://html.spec.whatwg.org/multipage/indices.html>, last updated
//! {updated}, read on {read_on}.
//!
//! Made by `python3 scripts/html_attributes.py`, which says how to make it
//! again. Do not write in it by hand.

/// Every element in the standard's list, but `svg` and `math`, whose
/// attributes are other standards'.
pub const ELEMENTS: &[&str] = &[{quoted(sorted(listed))}];

/// The elements that take an attribute of any name.
pub const TAKE_ANY: &[&str] = &[{quoted(sorted(anything))}];

/// The attributes every element has, beside `data-*`, `role` and `aria-*`.
pub const GLOBAL: &[&str] = &[{quoted(every)}];

/// The attributes whose presence is their value, whatever it says.
pub const BOOLEAN: &[&str] = &[{quoted(sorted(boolean))}];

/// Each other attribute, and the elements that have it.
pub const ATTRIBUTES: &[(&str, &[&str])] = &[
{lines}
];
"""


def main(arguments):
    check = arguments[:1] == ["--check"]
    arguments = arguments[1:] if check else arguments
    if len(arguments) != 2 or not re.fullmatch(r"\d{4}-\d\d-\d\d", arguments[1]):
        sys.exit(__doc__)
    page = pathlib.Path(arguments[0]).read_text(encoding="utf-8")
    listed, both, anything, boolean, updated = read(page)
    made = table(listed, both, anything, boolean, updated, arguments[1])
    formatted = subprocess.run(
        ["rustfmt", "--edition", "2024"], input=made, capture_output=True, text=True, check=True
    )
    every = {"*": sorted(a for a, on in both.items() if "*" in on)}
    beside = "".join(
        f"{e}: {' '.join(a)}".rstrip() + "\n" for e, a in sorted((every | listed).items())
    )
    stale = 0
    for path, content in [(TABLE, formatted.stdout), (LISTED, beside)]:
        if not check:
            path.write_text(content)
        elif not path.exists() or path.read_text() != content:
            print(f"{path.relative_to(ROOT)} is not what the page makes")
            stale = 1
    print(f"{len(listed)} elements, {len(both)} attributes")
    return stale


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
