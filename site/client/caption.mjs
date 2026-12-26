// What is said under a page that a program makes, by the site's build and, when
// a reader changes the program, in their browser.

/** What `page` is, and what it holds true of: each thing it was given that
 * only a server has. `given` holds all that a lesson could give, by name. */
export function captionOf(given, page) {
  const said = page.given.map((name) =>
    name.endsWith("~holds") ? `\`${name.replace("~holds", "")}\` holds` : `\`${name}\` is ${given[name].map((v) => `“${v.text ?? v}”`).join(" and ")}`,
  );
  return `The page it makes, as the server first sends it${said.length ? `, where ${said.join(", and ")}` : ""}.`;
}

/** What is said under the page that is kept where a changed program has none:
 * whose it is; and of a program that compiles, why its own is not drawn. */
export function keptCaption({ ok, needs }) {
  const kept = "The page before your change.";
  if (!ok) return kept;
  const why = needs ? `its page needs \`${needs}\` from a server` : "its page cannot be drawn here";
  return `${kept} The new program compiles, but ${why}.`;
}
