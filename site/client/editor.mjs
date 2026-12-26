// **A program on the page, open to change** (ADR-0448). Without this module
// the page shows the program, what the compiler says of it and the page it
// makes, all written by the build. With it, a reader can type in the program,
// or press a button that makes one of the lesson's mistakes, and the same
// compiler answers here. Nothing a reader types is sent anywhere.

import { edited } from "./edit.mjs";
import { paint } from "./highlight.mjs";

/** How long after a key the compiler is asked. */
const PAUSE = 180;

let worker = null;
let asked = 0;
const waiting = new Map();

/** Asks the compiler, which loads on the first question. */
function ask(source, shown) {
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
    worker.postMessage({ id, source, shown });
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

class Program {
  constructor(root) {
    this.root = root;
    this.code = root.querySelector("[data-code]");
    this.note = root.querySelector("[data-note]");
    this.state = root.querySelector("[data-state]");
    this.back = root.querySelector("[data-back]");
    this.frame = root.querySelector("iframe");
    this.first = { source: this.code.textContent, html: this.code.innerHTML, note: [...this.note.childNodes], noteClass: this.note.className };
    this.first.state = [this.state.textContent, this.state.className];
    this.first.page = this.frame?.srcdoc;
    this.caption = this.frame?.parentElement.querySelector("figcaption");
    this.first.caption = this.caption?.textContent;
    this.shown = root.dataset.shown ? JSON.parse(root.dataset.shown) : null;
    // The page's own repair, and what it says of that program and no other.
    const fix = root.querySelector("[data-fix]");
    this.repaired = fix && edited(this.first.source, fix.dataset.edit);
    this.turn = 0;
    this.field = make("textarea", {
      "aria-label": root.dataset.program,
      "aria-describedby": this.note.id,
      autocapitalize: "off",
      autocomplete: "off",
      autocorrect: "off",
      spellcheck: "false",
      wrap: "off",
      rows: "1",
    });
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
    // What only a page that can answer says, in the program's note or beside it.
    for (const el of document.querySelectorAll("[data-live]")) el.hidden = false;
  }

  /** A new line begins where the one before it did. */
  indent(event) {
    if (event.key !== "Enter" || event.isComposing || event.metaKey || event.ctrlKey) return;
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
    this.scroll = false;
    this.code.innerHTML = this.first.html;
    this.note.replaceChildren(...this.first.note);
    this.note.className = this.first.noteClass;
    this.note.style.marginTop = "";
    [this.state.textContent, this.state.className] = this.first.state;
    if (this.frame) {
      this.frame.srcdoc = this.first.page;
      this.frame.classList.remove("old");
      this.caption.textContent = this.first.caption;
    }
    this.back.hidden = true;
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
    const turn = ++this.turn;
    clearTimeout(this.timer);
    this.timer = setTimeout(async () => {
      const { answer, failed } = await ask(source, this.shown);
      if (turn !== this.turn) return;
      if (failed) this.lost(failed);
      else this.answered(source, answer);
    }, pause);
  }

  /** The lines the reader has changed or put in. */
  touched(source) {
    const [now, first] = [source.split("\n"), this.first.source.split("\n")];
    let top = 0;
    while (top < now.length && now[top] === first[top]) top++;
    let end = 0;
    while (end < now.length - top && end < first.length - top && now.at(-1 - end) === first.at(-1 - end)) end++;
    return new Map(now.slice(top, now.length - end).map((_, i) => [top + i, "new"]));
  }

  say(text, className) {
    this.state.textContent = text;
    this.state.className = className;
  }

  lost(why) {
    this.scroll = false;
    this.say("Not checked", "state");
    if (this.frame) {
      this.frame.classList.add("old");
      this.caption.textContent = "The page before your change.";
    }
    this.note.className = "note";
    const says = why === "stopped" ? "The compiler stopped part way through this program. That is a fault in the compiler. It starts afresh at your next change." : "The compiler did not load, so this program is not checked. It is asked for again at your next change.";
    this.note.replaceChildren(make("p", { class: "says" }, says));
  }

  answered(source, answer) {
    const found = answer.findings;
    const marks = found.flatMap((f) => [
      { start: f.start, end: Math.max(f.end, f.start + 1), kind: f.error ? "bad" : "warn" },
      ...f.related.map((r) => ({ start: r.start, end: r.end, kind: "see" })),
    ]);
    const touched = this.touched(source);
    this.code.innerHTML = paint(source, { marks, lines: touched });
    this.say(answer.ok ? "Compiles" : "Does not compile", answer.ok ? "state good" : "state bad");
    const [first, ...rest] = found;
    if (!first) {
      this.note.className = "note good";
      this.note.replaceChildren(make("p", { class: "says" }, ...words(source === this.repaired ? this.root.dataset.holds : "It compiles.")));
      const [line] = touched.keys();
      if (line === undefined) this.note.style.marginTop = "";
      else this.level(line);
    } else {
      this.note.className = first.error ? "note bad" : "note";
      this.note.replaceChildren(...this.finding(first), ...(rest.length ? [this.more(source, rest)] : []));
      this.level(lineOf(source, first.start));
    }
    this.draw(answer);
    offerFixes(this, answer.ok);
    if (this.scroll) this.root.scrollIntoView({ block: "start" });
    this.scroll = false;
  }

  finding(f) {
    const parts = [make("p", { class: "says" }, ...words(f.message))];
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
    this.note.style.marginTop = `calc(var(--bar) + ${line} * var(--lh))`;
  }

  /** The page, drawn again from the program as it is now. */
  draw(answer) {
    if (!this.frame) return;
    const old = !answer.page;
    this.frame.classList.toggle("old", old);
    this.caption.textContent = !old ? this.first.caption : answer.ok ? "The page before your change. The new one compiles, but cannot be drawn here." : "The page before your change.";
    if (old) return;
    const head = /^[\s\S]*?<\/style>/.exec(this.first.page)[0];
    this.frame.srcdoc = head + answer.page.html;
  }
}

/** A fix is offered while the program is as the page gave it. */
function offerFixes(program, ok = false) {
  for (const b of program.root.querySelectorAll("[data-fix]")) b.hidden = ok || program.field.value !== program.first.source;
}

const programs = [...document.querySelectorAll("[data-program]")].map((root) => new Program(root));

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
