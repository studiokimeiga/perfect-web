// **An edit of a program**, as the guide writes one (`diff fails=PW5106`):
// lines that begin with a space, `-` or `+`. The build makes each edit to show
// what the compiler says of it, and a reader's browser makes the same one.
// `compiler/pw-cli/tests/guide.rs` reads an edit by the same rule.

/** `program` with `edit` made: its ` ` and `-` lines, found exactly once in
 * the program, give way to its ` ` and `+` lines. */
export function edited(program, edit) {
  const rows = edit.split("\n").filter((l) => l !== "");
  const side = (mark) => rows.filter((l) => l[0] === " " || l[0] === mark).map((l) => l.slice(1));
  const [before, after] = [side("-"), side("+")];
  const lines = program.split("\n");
  const places = lines.flatMap((_, i) => (before.every((l, k) => lines[i + k] === l) ? [i] : []));
  if (places.length !== 1) throw new Error(`an edit's lines are in the program ${places.length} times:\n${edit}`);
  return [...lines.slice(0, places[0]), ...after, ...lines.slice(places[0] + before.length)].join("\n");
}
