// **A program on the page, open to change** (ADR-0452). Without this module
// the page shows the program, what the compiler says of it and the page it
// makes, all written by the build. With it, a reader can type in the program,
// or press a button that makes one of the lesson's mistakes, and the same
// compiler answers here. Nothing a reader types is sent anywhere.

import { captionOf, keptCaption } from "./caption.mjs";
import { edited } from "./edit.mjs";
import { paint } from "./highlight.mjs";

/** How long after a key the compiler is asked. */
const PAUSE = 180;
/** How long what is said of a program may stand once it is another. */
const STANDS = 500;

let worker = null;
let asked = 0;
const waiting = new Map();

/** Asks the compiler, which loads on the first question. */
function ask(source, lesson) {
  if (!worker) {
    worker = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
    worker.onmessage = ({ data }) => {
      waiting.get(data.id)?.(data);
      waiting.delete(data.id);
    };
    worker.onerror = () => {
      for (const answer of waiting.values()) answer({ failed: "load" });
      waiting.clear();
      // The next question starts another.
      worker = null;
    };
  }
  const id = ++asked;
  return new Promise((answer) => {
    waiting.set(id, answer);
    worker.postMessage({ id, source, lesson });
  });
}

/** An element, its attributes and what it holds. */
function make(tag, attributes = {}, ...held) {
  const el = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) el.setAttribute(name, value);
  el.append(...held);
  return el;
}

/** The compiler's words, its `code` as code. */
function words(text) {
  return text.split(/(`[^`]+`)/).filter(Boolean).map((part) => (part.startsWith("`") ? make("code", {}, part.slice(1, -1)) : part));
}

const lineOf = (source, at) => source.slice(0, at).split("\n").length - 1;

/** How many lines `a` and `b` begin with alike. */
function alike(a, b) {
  let n = 0;
  while (n < a.length && a[n] === b[n]) n++;
  return n;
}

/** Enter alone, and not as part of a word being composed. */
const newLine = (e) => e.key === "Enter" && !(e.isComposing || e.metaKey || e.ctrlKey);

/** Where a finding is, and what it points to. */
const marksOf = (f) => [
  { start: f.start, end: Math.max(f.end, f.start + 1), kind: f.error ? "bad" : "warn" },
  ...f.related.map((r) => ({ start: r.start, end: r.end, kind: "see" })),
];

/** The field a program is changed in, over the text that shows it. */
function fieldOf(root, note) {
  return make("textarea", {
    "aria-label": root.dataset.program,
    "aria-describedby": note.id,
    autocapitalize: "off",
    autocomplete: "off",
    autocorrect: "off",
    spellcheck: "false",
    wrap: "off",
    rows: "1",
  });
}

/** What names a style, or a file to load, of which a drawn page's frame takes
 * neither. */
const STYLES_OR_LOADS = "style, link, image, feImage, use, [style], [src], [srcset], [poster], [data], [background]";

/** Whether a page has one. Read in a document that runs and loads nothing. */
const leftOut = (html) => new DOMParser().parseFromString(html, "text/html").querySelector(STYLES_OR_LOADS) !== null;

/** The page's own repair of its program, where it offers one. */
function repairOf(root, source) {
  const fix = root.querySelector("[data-fix]");
  return fix && edited(source, fix.dataset.edit);
}

class Program {
  constructor(root) {
    this.root = root;
    this.code = root.querySelector("[data-code]");
    this.note = root.querySelector("[data-note]");
    this.state = root.querySelector("[data-state]");
    this.back = root.querySelector("[data-back]");
    this.frame = root.querySelector("iframe");
    this.caption = root.querySelector("figcaption");
    // What a screen reader says of each answer. It is empty until the reader
    // changes the program, so the page says nothing over its own reading.
    this.heard = make("p", { class: "unseen", role: "status" });
    root.append(this.heard);
    this.first = this.given();
    // What the page says of its repair, it says of no other program.
    this.repaired = repairOf(root, this.first.source);
    // What only a server has of its page, which it has of this program.
    this.lesson = root.dataset.given ? { program: this.first.source, given: JSON.parse(root.dataset.given) } : null;
    this.turn = 0;
    this.field = fieldOf(root, this.note);
    this.field.value = this.first.source;
    this.code.parentElement.after(this.field);
    this.code.parentElement.setAttribute("aria-hidden", "true");
    this.code.parentElement.removeAttribute("tabindex");
    this.field.addEventListener("input", () => {
      // Where the page stands is the reader's from here on.
      this.scroll = false;
      this.changed(PAUSE);
    });
    this.field.addEventListener("keydown", (e) => this.indent(e));
    this.back.addEventListener("click", () => this.restore());
    root.classList.add("live");
  }

  /** The program and all that is said of it, as the page gave them. */
  given() {
    return {
      source: this.code.textContent,
      html: this.code.innerHTML,
      note: [...this.note.childNodes],
      noteClass: this.note.className,
      state: [this.state.textContent, this.state.className],
      page: this.frame?.srcdoc,
      caption: [...(this.caption?.childNodes ?? [])],
    };
  }

  /** A new line begins where the one before it did. */
  indent(event) {
    if (!newLine(event)) return;
    const before = this.field.value.slice(0, this.field.selectionStart);
    const lead = /[^\n]*$/.exec(before)[0].match(/^ */)[0];
    if (!lead) return;
    event.preventDefault();
    this.type(`\n${lead}`);
  }

  /** Puts `text` where the selection is, as typing does: the browser can
   * undo it, and the field says it changed. */
  type(text) {
    if (document.execCommand("insertText", false, text)) return;
    this.field.setRangeText(text, this.field.selectionStart, this.field.selectionEnd, "end");
    this.changed(PAUSE);
  }

  /** The whole program, replaced, without moving the page to its end. */
  replace(source) {
    const [left, top] = [window.scrollX, window.scrollY];
    this.field.focus({ preventScroll: true });
    this.field.select();
    this.type(source);
    // Firefox brings the caret into view after this, so it is put at the top.
    this.field.setSelectionRange(0, 0);
    window.scrollTo({ left, top, behavior: "instant" });
  }

  /** The program as `source`, which `button` asked for. The way back takes
   * the focus: it is what the reader is likely to want next, and it opens no
   * keyboard on a phone. */
  put(source, button) {
    this.replace(source);
    this.changed(0);
    this.pressed = button;
    this.back.focus({ preventScroll: true });
  }

  restore() {
    this.replace(this.first.source);
    this.asGiven();
    (this.pressed ?? this.field).focus({ preventScroll: true });
    this.pressed = null;
  }

  /** All that is said of the program, as the page gave it. */
  asGiven() {
    this.turn++;
    clearTimeout(this.timer);
    this.settled();
    this.scroll = false;
    this.code.innerHTML = this.first.html;
    this.note.replaceChildren(...this.first.note);
    this.note.className = this.first.noteClass;
    this.note.style.removeProperty("--at");
    [this.state.textContent, this.state.className] = this.first.state;
    if (this.frame) {
      this.frame.srcdoc = this.first.page;
      this.frame.classList.remove("old");
      this.caption.replaceChildren(...this.first.caption);
    }
    this.back.hidden = true;
    this.tell("The program is as it was.", `${this.state.textContent}.`);
    this.legend(true);
    offerFixes(this);
  }

  /** What the blue lines are: the lesson's own, until the reader changes one. */
  legend(own) {
    const legend = this.root.querySelector(".legend");
    if (legend) legend.hidden = !own;
  }

  changed(pause) {
    const source = this.field.value;
    if (source === this.first.source) return this.asGiven();
    this.code.innerHTML = paint(source, { lines: this.touched(source) });
    this.legend(false);
    this.back.hidden = false;
    this.say("Checking", "state");
    this.late ??= setTimeout(() => this.waits(), STANDS);
    const turn = ++this.turn;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.check(source, turn), pause);
  }

  /** Asks of the program as it is once the last question is answered, so that
   * programs a reader has typed past never wait in a line. */
  async check(source, turn) {
    await this.asking;
    if (turn !== this.turn) return;
    this.asking = ask(source, this.lesson);
    const { answer, failed } = await this.asking;
    if (turn !== this.turn) return;
    this.settled();
    if (failed) this.lost(failed);
    else this.answered(source, answer);
  }

  /** An answer is slow to come, so nothing is said of the program yet. */
  waits() {
    this.keep({});
    this.note.className = "note";
    this.note.replaceChildren(make("p", { class: "says" }, "Checking the program as it is now."));
    this.tell(this.says());
  }

  /** What is said is of the program as it is. */
  settled() {
    clearTimeout(this.late);
    this.late = null;
  }

  /** The lines the reader has changed or put in. */
  touched(source) {
    const [now, first] = [source.split("\n"), this.first.source.split("\n")];
    const top = alike(now, first);
    // Counted in what the beginnings leave, so that no line is in both.
    const end = alike(now.slice(top).reverse(), first.slice(top).reverse());
    return new Map(now.slice(top, now.length - end).map((_, i) => [top + i, "new"]));
  }

  say(text, className) {
    this.state.textContent = text;
    this.state.className = className;
  }

  /** Says what changed to a reader who does not see it. The same is said
   * once. */
  tell(...said) {
    const all = said.join(" ");
    if (all !== this.heard.textContent) this.heard.textContent = all;
  }

  /** The note's first sentence. */
  says() {
    return this.note.querySelector(".says").textContent;
  }

  lost(why) {
    this.say("Not checked", "state");
    this.keep({});
    this.note.className = "note";
    const says = why === "stopped" ? "The compiler stopped part way through this program. That is a fault in the compiler. It starts afresh at your next change." : "The compiler did not load, so this program is not checked. It is asked for again at your next change.";
    this.note.replaceChildren(make("p", { class: "says" }, says));
    this.tell("Not checked.", says);
  }

  answered(source, answer) {
    const { findings, ok } = answer;
    const touched = this.touched(source);
    this.code.innerHTML = paint(source, { marks: findings.flatMap(marksOf), lines: touched });
    this.say(...(ok ? ["Compiles", "state good"] : ["Does not compile", "state bad"]));
    if (findings.length) this.found(source, findings);
    else this.holds(source, [...touched.keys()]);
    this.draw(answer);
    offerFixes(this, ok);
    if (this.scroll) this.root.scrollIntoView({ block: "start" });
    this.scroll = false;
  }

  /** The note of a program nothing is said against, beside its first change. */
  holds(source, [line]) {
    this.note.className = "note good";
    this.note.replaceChildren(make("p", { class: "says" }, ...words(source === this.repaired ? this.root.dataset.holds : "It compiles.")));
    this.tell(this.says());
    if (line === undefined) this.note.style.removeProperty("--at");
    else this.level(line);
  }

  /** The note of the first finding, beside its line, and the others under it. */
  found(source, [first, ...rest]) {
    this.note.className = first.error ? "note bad" : "note";
    const line = lineOf(source, first.start);
    this.note.replaceChildren(...this.finding(first, line), ...(rest.length ? [this.more(source, rest)] : []));
    this.tell(`${this.state.textContent}.`, this.says(), ...(rest.length ? [`And ${rest.length} more.`] : []));
    this.level(line);
  }

  finding(f, line) {
    const parts = [make("p", { class: "says" }, make("span", { class: "unseen" }, `Line ${line + 1}: `), ...words(f.message))];
    if (f.help.length) parts.push(make("p", { class: "fix" }, ...words(`To fix it, ${f.help[0]}.`)));
    if (f.why) parts.push(make("details", {}, make("summary", {}, "Why"), make("p", {}, ...words(f.why))));
    parts.push(make("p", { class: "code" }, make("a", { href: `/e/${f.code}` }, f.code)));
    return parts;
  }

  more(source, rest) {
    return make("div", { class: "more" }, make("p", {}, "And also:"), make("ul", {}, ...rest.slice(0, 4).map((f) => make("li", {}, `Line ${lineOf(source, f.start) + 1}: `, ...words(f.message)))));
  }

  /** Puts the note beside its line, where there is a margin for it. */
  level(line) {
    this.note.style.setProperty("--at", `calc(var(--bar) + ${line} * var(--lh))`);
  }

  /** The page, drawn again from the program as it is now. */
  draw(answer) {
    if (!answer.page) return this.keep(answer);
    if (!this.frame) return;
    this.frame.classList.remove("old");
    this.caption.replaceChildren(...words(captionOf(this.lesson.given, answer.page) + (leftOut(answer.page.html) ? " What it styles or loads is left out here." : "")));
    const head = /^[\s\S]*?<\/style>/.exec(this.first.page)[0];
    this.frame.srcdoc = head + answer.page.html;
  }

  /** The last page that was drawn, kept, and said to be. */
  keep(answer) {
    if (!this.frame) return;
    this.frame.classList.add("old");
    this.caption.replaceChildren(...words(keptCaption(answer)));
  }
}

/** A fix is offered while the program is as the page gave it. */
function offerFixes(program, ok = false) {
  for (const b of program.root.querySelectorAll("[data-fix]")) b.hidden = ok || program.field.value !== program.first.source;
}

const programs = [...document.querySelectorAll("[data-program]")].map((root) => new Program(root));

// What only a page that can answer says, in a program's note or beside it.
for (const el of document.querySelectorAll("[data-live]")) el.hidden = false;

for (const button of document.querySelectorAll("[data-edit]")) {
  const program = programs[0];
  button.hidden = false;
  button.addEventListener("click", () => {
    program.put(edited(program.first.source, button.dataset.edit), button);
    // Again once the compiler has answered: a note over the program moves it.
    program.scroll = button.dataset.fix === undefined;
    if (program.scroll) program.root.scrollIntoView({ block: "start" });
  });
}
