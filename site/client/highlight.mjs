// **Pleris source, coloured** (site/README.md): by the build, for every page,
// and by a reader's browser, for a program they edit. One file does both, so
// a line looks the same before and after they touch it.

/** Text as HTML: safe in an element's content and in a quoted attribute. */
export function escapeHtml(s) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

const KEYWORDS = new Set(
  (
    "module import type opaque fn view page route query command signal source event predicate layout " +
    "let match if else for in as each return host requires says holds reads emits changes publish " +
    "cache key freshness consistency concurrency timeout on_key_change invalidates invalidates_on idempotent_by " +
    "optimistic placement transactions schedule invoked_by not_found_on session user public private " +
    "shared read_your_writes one_per_key cancel supersede keep table row bounded owned written by true false"
  ).split(" "),
);

/** The class of each of the reader's groups, in order: a comment, a string,
 * a block's keyword, a tag, a number, a type. A word, the seventh, is a
 * keyword or nothing. */
const KINDS = [null, "c", "s", "k", "tag", "n", "t"];

/** The words of `src` that take a colour, in order: where each starts and
 * ends, and its class. None crosses a line's end. */
function tokensOf(src) {
  const re =
    /(\/\/[^\n]*)|("(?:[^"\\\n]|\\.)*")|(\{[#:/][a-z]+)|(<\/?[a-z][\w-]*)|(\b\d[\d_]*(?:\.\d+)?\b)|(\b[A-Z][A-Za-z0-9_]*\b)|(\b[a-z_][A-Za-z0-9_]*\b)/g;
  return [...src.matchAll(re)]
    .map((m) => ({ start: m.index, end: m.index + m[0].length, kind: inMarkup(src, m) ? null : kindOf(m) }))
    .filter((t) => t.kind);
}

/** Whether a word is markup's and not the language's: an attribute's name,
 * as in `type="submit"`, or the text after a tag. */
function inMarkup(src, m) {
  if (!m[7]) return false;
  const before = src.slice(src.lastIndexOf("\n", m.index) + 1, m.index);
  return /^=["{]/.test(src.slice(m.index + m[0].length)) || /<\/?[a-z][^{}]*>[^{}<]*$/.test(before);
}

function kindOf(m) {
  const group = m.findIndex((g, n) => n > 0 && g);
  return KINDS[group] ?? (KEYWORDS.has(m[0]) ? "k" : null);
}

/** `src`, coloured. Only `<span>`s are added: the text the reader copies is
 * the program as written. */
export function highlightPw(src) {
  return pieces(src, 0, src.length, tokensOf(src), []);
}

/** **`src` a line at a time**, each a `<span class="ln">` that holds its
 * line's end: `marks` are ranges with a class of their own (what the compiler
 * points at), and `lines` a class for a line, by its number from 0. A mark
 * that runs past its first line is drawn on that line alone. */
export function paint(src, { marks = [], lines = new Map() } = {}) {
  const tokens = tokensOf(src);
  const out = [];
  let at = 0;
  src.split("\n").forEach((line, i, all) => {
    const end = at + line.length;
    const here = marks.filter((m) => m.start >= at && m.start <= end);
    const cls = lines.get(i);
    const text = pieces(src, at, end, tokens, here) + (i < all.length - 1 ? "\n" : "");
    if (text) out.push(`<span class="ln${cls ? ` ${cls}` : ""}">${text}</span>`);
    at = end + 1;
  });
  return out.join("");
}

/** `src` from `from` to `to`, cut where a word or a mark begins or ends, and
 * each piece given the classes of what covers it. */
function pieces(src, from, to, tokens, marks) {
  const over = [...tokens, ...marks].filter((r) => r.start < to && r.end > from);
  const cuts = [...new Set([from, to, ...over.flatMap((r) => [r.start, r.end])])].filter((c) => c >= from && c <= to).sort((a, b) => a - b);
  let out = "";
  for (let i = 0; i + 1 < cuts.length; i++) {
    const [a, b] = [cuts[i], cuts[i + 1]];
    const kinds = over.filter((r) => r.start <= a && r.end >= b).map((r) => r.kind);
    const text = escapeHtml(src.slice(a, b));
    out += kinds.length ? `<span class="${kinds.join(" ")}">${text}</span>` : text;
  }
  return out;
}
