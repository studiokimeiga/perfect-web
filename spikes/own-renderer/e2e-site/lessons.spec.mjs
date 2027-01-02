// pleris.dev's programs, in a reader's browser (ADR-0452): the compiler runs
// in the page, under the site's own policy, and says there what it says at a
// terminal. Without it, or before it, the page already says it all.
import { test as base } from "@playwright/test";
import { expect } from "../assertion-expect.mjs";

/** **A new tab, in the process the site will have.** Firefox gives a tab's
 * first page a new process, and Playwright 1.58.0 listens there only from
 * some time after it starts. A page as small as a lesson can be read by then:
 * its frame is one the driver never heard of (`childFrames` of undefined), or
 * its load is never told. So a tab opens a page with no frame first, again if
 * that load is not told, and each test opens its own page once. */
async function settled(page, browserName) {
  for (let left = 3; browserName === "firefox"; left--) {
    try {
      await page.goto("/e/PW5106", { timeout: 4000 });
      return page;
    } catch (error) {
      if (!left) throw error;
    }
  }
  return page;
}

const test = base.extend({
  page: async ({ page, browserName }, use) => use(await settled(page, browserName)),
});

const program = (page) => page.locator("[data-program]");
const field = (page) => program(page).locator("textarea");
const state = (page) => program(page).locator("[data-state]");
const heard = (page) => program(page).getByRole("status");
const note = (page) => program(page).locator("[data-note]");
const drawn = (page) => program(page).frameLocator("iframe");

/** Every address a page asks for, and everything its browser refuses. */
function watch(page) {
  const asked = [];
  const refused = [];
  page.on("request", (r) => asked.push(new URL(r.url()).pathname));
  page.on("console", (m) => m.type() === "error" && refused.push(m.text()));
  page.on("pageerror", (e) => refused.push(e.message));
  return { asked, refused };
}

test("the home page's program is refused; its repair compiles, and can be put back", async ({ page }) => {
  const { asked, refused } = watch(page);
  await page.goto("/");
  await expect(state(page)).toHaveText("Does not compile");
  await expect(note(page)).toContainText("MyNotes is User<UserId> and declares a shared cache");
  await expect(page.getByText("This is the compiler itself, running in your browser, so change anything.")).toBeVisible();
  // The compiler is large, and a reader who touches no program is sent none.
  expect(asked).not.toContain("/client/pleris.wasm");

  await page.getByRole("button", { name: "Make it private" }).click();
  await expect(state(page)).toHaveText("Compiles");
  await expect(note(page)).toContainText("MyNotes is kept for one reader at a time.");
  await expect(field(page)).toHaveValue(/cache private/);
  expect(asked).toContain("/client/pleris.wasm");

  await expect(page.getByRole("button", { name: "Put it back" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(state(page)).toHaveText("Does not compile");
  await expect(field(page)).toHaveValue(/cache shared/);
  await expect(page.getByRole("button", { name: "Make it private" })).toBeFocused();
  expect(refused).toEqual([]);
});

test("an answer is said to a screen reader with its line and its reason, and nothing is said before one", async ({ page }) => {
  await page.goto("/");
  await expect(heard(page)).toHaveText("");
  await page.getByRole("button", { name: "Make it private" }).click();
  await expect(heard(page)).toHaveText("It compiles. MyNotes is kept for one reader at a time.");
  await page.getByRole("button", { name: "Put it back" }).click();
  await expect(heard(page)).toHaveText("The program is as it was. Does not compile.");

  await page.clock.install();
  await page.goto("/learn/something-that-changes");
  await page.getByRole("button", { name: "Make this mistake in the program" }).first().click();
  await expect(heard(page)).toHaveText("Does not compile. Line 14: <input> has no associated label");
  // It is said to them alone: the note beside the line says the rest.
  expect(await heard(page).evaluate((el) => el.getBoundingClientRect().width)).toBeLessThanOrEqual(1);
  // Typing that changes no answer says nothing again, where the answer comes
  // before the page says that it checks. How soon that is depends on the
  // machine, so the page's clock stands still but for the pause after a key.
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 5000);
  await page.evaluate(() => {
    window.said = [];
    new MutationObserver(() => window.said.push(document.querySelector("[role=status]").textContent)).observe(document.querySelector("[role=status]"), { childList: true, subtree: true, characterData: true });
  });
  await change(page, `${await field(page).inputValue()}\n`);
  await expect(state(page)).toHaveText("Checking");
  await page.clock.runFor(180);
  await expect(state(page)).toHaveText("Does not compile");
  expect(await page.evaluate(() => window.said)).toEqual([]);
});

test("a drawn page is there to be read, and neither the Tab key nor a press goes into it", async ({ page }) => {
  await page.goto("/learn/something-that-changes");
  const frame = program(page).locator("iframe");
  expect(await frame.evaluate((el) => el.closest("[inert], [aria-hidden=true]"))).toBeNull();
  await expect(drawn(page).getByRole("textbox")).toBeVisible();
  await field(page).focus();
  for (let i = 0; i < 4; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => document.activeElement.tagName)).not.toBe("IFRAME");
  }
  await frame.scrollIntoViewIfNeeded();
  const box = await frame.boundingBox();
  expect(await page.evaluate(([x, y]) => document.elementFromPoint(x, y).tagName, [box.x + box.width / 2, box.y + box.height / 2])).not.toBe("IFRAME");
});

test("what the home page says of its repair, it says of no other program", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Make it private" }).click();
  await expect(note(page)).toContainText("kept for one reader at a time");
  // Compiles too, and keeps everybody's notes in the cache everybody shares.
  const shared = (await field(page).inputValue())
    .replace("table Notes", "public table Notes")
    .replace("owned by author", "owned by author\n    bounded 100")
    .replace("(me: User<UserId>)", "()")
    .replace("cache private", "cache shared")
    .replace("Notes.of_author(me)", "Notes.all()");
  for (const source of [shared, "module Notes\n"]) {
    await field(page).fill(source);
    await expect(state(page)).toHaveText("Compiles");
    await expect(note(page)).toHaveText("It compiles.");
  }
});

test("a lesson's mistake is made in its program, and the compiler answers beside the line", async ({ page }) => {
  const { refused } = watch(page);
  await page.goto("/learn/something-you-can-add-to");
  await expect(state(page)).toHaveText("Compiles");
  await page.getByRole("button", { name: "Make this mistake in the program" }).first().click();
  await expect(state(page)).toHaveText("Does not compile");
  await expect(field(page)).not.toHaveValue(/invalidates/);
  await expect(note(page)).toContainText("add writes Notes and does not invalidate AllNotes, which reads it");
  await expect(program(page).locator(".bad", { hasText: "Notes" }).first()).toBeVisible();
  // The note's first line is level with the line it is about.
  const line = await program(page).locator(".ln", { has: page.locator(".bad") }).boundingBox();
  const said = await note(page).boundingBox();
  expect(Math.abs(said.y - line.y)).toBeLessThan(line.height);
  await page.getByRole("button", { name: "Put it back" }).click();
  await expect(state(page)).toHaveText("Compiles");
  await expect(field(page)).toHaveValue(/invalidates {3}AllNotes\(\)/);
  expect(refused).toEqual([]);
});

test("a reader's own edit is checked, and draws the page again", async ({ page }) => {
  await page.goto("/learn/something-that-stays");
  await expect(drawn(page).getByRole("heading")).toHaveText("Notes");
  await expect(drawn(page).getByRole("listitem")).toHaveText(["Buy milk", "Ring the plumber"]);
  const source = await field(page).inputValue();
  await field(page).fill(source.replace("<h1>Notes</h1>", "<h1>Things to do</h1>"));
  await expect(drawn(page).getByRole("heading")).toHaveText("Things to do");
  await expect(state(page)).toHaveText("Compiles");
  // Typed at a line's end, a new line starts under the one before it.
  await field(page).evaluate((el) => el.setSelectionRange(el.value.indexOf("<main>") + 6, el.value.indexOf("<main>") + 6));
  await field(page).focus();
  await page.keyboard.press("Enter");
  await page.keyboard.type("<p>{milk}</p>");
  await expect(field(page)).toHaveValue(/ {8}<main>\n {8}<p>\{milk\}<\/p>\n/);
  await expect(state(page)).toHaveText("Does not compile");
  await expect(note(page)).toContainText("milk");
  // What the reader sees is what they typed, letter for letter.
  await expect.poll(() => program(page).locator("[data-code]").evaluate((el) => el.textContent)).toBe(await field(page).inputValue());
});

/** Puts `by` for `what`, which the program holds once, as typing it does. */
async function edit(page, what, by) {
  const source = await field(page).inputValue();
  expect(source.split(what).length, what).toBe(2);
  await field(page).fill(source.replace(what, by));
}

test("what a page works out is worked out of the reader's own program", async ({ page }) => {
  const { refused } = watch(page);
  await page.goto("/learn/something-that-changes");
  const count = drawn(page).getByRole("paragraph");
  const caption = program(page).locator("figcaption");
  await expect(count).toHaveText("0 of 80 characters");
  await edit(page, 'draft: String = ""', 'draft: String = "Buy milk"');
  await expect(count).toHaveText("8 of 80 characters");
  await expect(drawn(page).getByRole("textbox")).toHaveValue("Buy milk");
  await edit(page, "{String.length(draft)}", "{80 - String.length(draft)}");
  await expect(count).toHaveText("72 of 80 characters");
  await expect(caption).toHaveText("The page it makes, as the server first sends it.");
  // The policy lets the compiler's module run, and what it makes.
  expect(refused).toEqual([]);
});

test("a page that would never be worked out is given up, and the next change is answered", async ({ page }) => {
  const { asked } = watch(page);
  await page.goto("/learn/something-that-changes");
  const caption = program(page).locator("figcaption");
  const source = await field(page).inputValue();
  const twice = "fn twice(n: Int) -> Int {\n    if n < 2 { n } else { twice(n - 1) + twice(n - 2) }\n}\n\npage Home";
  const endless = source.replace("page Home", twice).replace("{String.length(draft)}", "{twice(String.length(draft) + 90)}");
  // Asked over and over, as while a reader types.
  for (let i = 0; i < 4; i++) {
    await field(page).fill(`${endless}${"\n".repeat(i)}`);
    await expect(caption).toHaveText("The page before your change. The new program compiles, but its page cannot be drawn here.");
  }
  await expect(note(page)).toHaveText("It compiles.");
  await field(page).fill(source.replace('draft: String = ""', 'draft: String = "Tea"'));
  await expect(drawn(page).getByRole("paragraph")).toHaveText("3 of 80 characters");
  await expect(caption).toHaveText("The page it makes, as the server first sends it.");
  // One compiler answered all of it, so none was stopped and begun again.
  expect(asked.filter((path) => path.endsWith(".wasm"))).toHaveLength(1);
});

test("a page says what it holds true of, as the program changes", async ({ page }) => {
  const caption = program(page).locator("figcaption");
  const given = "The page it makes, as the server first sends it";
  // A search for another word is a question for a server.
  await page.goto("/learn/a-question-that-changes");
  await expect(caption).toHaveText(`${given}, where found is “Buy milk” and “Ring the plumber”.`);
  await edit(page, 'term: String = ""', 'term: String = "milk"');
  await expect(caption).toHaveText("The page before your change. The new program compiles, but its page needs found from a server.");
  await page.getByRole("button", { name: "Put it back" }).click();
  await expect(caption).toHaveText(`${given}, where found is “Buy milk” and “Ring the plumber”.`);
  // A list of the program's own is not said to be a query's.
  await page.goto("/learn/something-that-stays");
  const source = await field(page).inputValue();
  await field(page).fill(
    source
      .replace("let notes = query AllNotes()", 'signal notes: List<String> = ["Feed the cat"]')
      .replace("as note (note.text)", "as note (note)")
      .replace("{note.text}", "{note}"),
  );
  await expect(drawn(page).getByRole("listitem")).toHaveText(["Feed the cat"]);
  await expect(caption).toHaveText(`${given}.`);
  // A style is the page's own, and this frame takes none but the site's. Nor
  // does it load what a page names.
  await page.goto("/learn/a-page");
  for (const by of ['<h1 style="color: red">Notes</h1>', '<h1>Notes</h1><video poster="/a.png"></video>', '<h1>Notes</h1><svg><image href="/a.png" /></svg>']) {
    await edit(page, "<h1>Notes</h1>", by);
    await expect(caption, by).toHaveText(`${given}. What it styles or loads is left out here.`);
    await page.getByRole("button", { name: "Put it back" }).click();
    await expect(caption).toHaveText(`${given}.`);
  }
});

test("while a check is slow, nothing is said of the program, and its page is said to be the one before it", async ({ page, context }) => {
  let answer;
  const held = new Promise((go) => (answer = go));
  await context.route("**/client/*.wasm", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/learn/something-that-stays");
  const caption = program(page).locator("figcaption");
  await edit(page, "Notes.all()", "[]");
  await expect(caption).toHaveText("The page before your change.");
  await expect(state(page)).toHaveText("Checking");
  await expect(note(page)).toHaveText("Checking the program as it is now.");
  await expect(heard(page)).toHaveText("Checking the program as it is now.");
  answer();
  await expect(note(page)).toHaveText("It compiles.");
  await expect(heard(page)).toHaveText("It compiles.");
  await expect(caption).toHaveText("The page before your change. The new program compiles, but its page needs notes from a server.");
});

test("only the program as it is waits for a slow one before it", async ({ page }) => {
  await page.addInitScript(() => {
    const post = Worker.prototype.postMessage;
    window.asked = [];
    Worker.prototype.postMessage = function (question) {
      window.asked.push(question.source);
      // The first answer is a second away, as a slow program's is.
      if (window.asked.length > 1) return post.call(this, question);
      setTimeout(() => post.call(this, question), 1000);
    };
  });
  await page.goto("/learn/a-page");
  const source = await field(page).inputValue();
  const typed = [1, 2, 3, 4].map((n) => source.replace("<h1>Notes</h1>", `<h1>Notes ${n}</h1>`));
  for (const program of typed) {
    await field(page).fill(program);
    // Longer than the page waits after a key.
    await page.waitForTimeout(220);
  }
  await expect(drawn(page).getByRole("heading")).toHaveText("Notes 4");
  expect(await page.evaluate(() => window.asked)).toEqual([typed[0], typed[3]]);
});

test("with no script, a lesson still has its program, its page and what the compiler says", async ({ browser, browserName }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await settled(await context.newPage(), browserName);
  await page.goto("/learn/whose-notes-they-are");
  await expect(program(page).locator("pre")).toContainText("owned by author");
  await expect(page.getByText("MyNotes is User<UserId> and declares a shared cache").first()).toBeVisible();
  await expect(program(page).locator("figcaption")).toHaveText("The page it makes, as the server first sends it, where notes is “Buy milk” and “Ring the plumber”, and SignedIn holds.");
  // No button that would do nothing.
  await expect(page.getByRole("button")).toHaveCount(0);
  await page.goto("/");
  await expect(note(page)).toContainText("MyNotes is User<UserId> and declares a shared cache");
  await expect(page.getByText("so change anything")).toBeHidden();
  await expect(page.getByRole("button")).toHaveCount(0);
  await context.close();
});

test("on a phone, a lesson's note stands over its program, and no page is wider than the screen", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of ["/", "/learn/", "/learn/at-once", "/measured", "/guide/why", "/guide/questions", "/e/PW5106"]) {
    await page.goto(path);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), path).toBeLessThanOrEqual(0);
  }
  await page.goto("/learn/at-once");
  await page.getByRole("button", { name: "Make this mistake in the program" }).click();
  await expect(state(page)).toHaveText("Does not compile");
  await expect(note(page)).toBeInViewport();
  const sheet = await program(page).locator(".sheet").boundingBox();
  expect((await note(page).boundingBox()).y).toBeLessThan(sheet.y);
});

/** How far under a program's sheet its note begins. */
const under = (page) =>
  program(page).evaluate((root) => {
    const [sheet, said] = [".sheet", "[data-note]"].map((s) => root.querySelector(s).getBoundingClientRect());
    return Math.round(said.top - sheet.bottom);
  });

test("with no margin beside it, the home page's note stays right under its program", async ({ page }) => {
  for (const width of [390, 900]) {
    await page.setViewportSize({ width, height: 844 });
    await page.goto("/");
    const given = await under(page);
    expect(given).toBeGreaterThanOrEqual(0);
    expect(given).toBeLessThan(40);
    await page.getByRole("button", { name: "Make it private" }).click();
    await expect(state(page)).toHaveText("Compiles");
    expect(await under(page), `${width}, repaired`).toBe(given);
    await field(page).fill((await field(page).inputValue()).replace("cache private", "cache nowhere"));
    await expect(state(page)).toHaveText("Does not compile");
    expect(await under(page), `${width}, refused`).toBe(given);
  }
});

test("under a finger, a program's text is large enough that Safari leaves the page its size", async ({ browser, browserName, baseURL }) => {
  const phone = { baseURL, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
  const page = await settled(await browser.newPage(phone), browserName);
  await page.goto("/learn/something-that-changes");
  expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches)).toBe(true);
  const sizes = await program(page).locator(".stack > *").evaluateAll((els) => els.map((el) => Number.parseFloat(getComputedStyle(el).fontSize)));
  // The text and the field over it, letter over letter.
  expect(sizes).toEqual([16, 16]);
  await page.close();
});

/** The page, scrolled to `top` by its reader. */
const scrolled = (page, top) =>
  page.evaluate((to) => {
    window.scrollTo({ top: to, behavior: "instant" });
    return window.scrollY;
  }, top);

/** The program, changed to `source` where it stands: `fill` scrolls to it. */
const change = (page, source) =>
  field(page).evaluate((el, to) => {
    el.value = to;
    el.dispatchEvent(new Event("input"));
  }, source);

/** The end of the first line that holds `text`, as the caret's place. */
const caretAfter = (page, text) =>
  field(page).evaluate((el, t) => {
    const at = el.value.indexOf("\n", el.value.indexOf(t));
    el.focus();
    el.setSelectionRange(at, at);
  }, text);

test("undo takes back what was typed, a new line's indent, and what a button changed", async ({ page, browserName }) => {
  await page.goto("/learn/a-page");
  const given = await field(page).inputValue();
  await caretAfter(page, "<h1>Notes</h1>");
  await page.keyboard.type("abc");
  await page.keyboard.press("Enter");
  await page.keyboard.type("def");
  const mine = given.replace("<h1>Notes</h1>\n", "<h1>Notes</h1>abc\n            def\n");
  await expect(field(page)).toHaveValue(mine);
  await expect(state(page)).toHaveText("Compiles");
  // The mistake is made in the lesson's program, and the reader's is not lost.
  await page.getByRole("button", { name: "Make this mistake in the program" }).first().click();
  await expect(field(page)).not.toHaveValue(/abc/);
  await field(page).focus();
  await page.keyboard.press("ControlOrMeta+z");
  // WebKit groups what it undoes by rules of its own: in a `<textarea>` alone
  // too, typing and then replacing it all is one step on one run and two on
  // the next. What holds there is that the mistake is taken back.
  if (browserName === "webkit") {
    await expect.poll(async () => [mine, given].includes(await field(page).inputValue())).toBe(true);
    return;
  }
  await expect(field(page)).toHaveValue(mine);
  for (let i = 0; i < 12 && (await field(page).inputValue()) !== given; i++) await page.keyboard.press("ControlOrMeta+z");
  await expect(field(page)).toHaveValue(given);
  // And with it, all that the page said of the program.
  await expect(state(page)).toHaveText("Compiles");
  await expect(page.getByRole("button", { name: "Put it back" })).toBeHidden();
});

test("an address typed into a program is asked of no one", async ({ page }) => {
  await page.goto("/learn/a-page");
  // What left the browser. Chromium says of a request that a policy stopped
  // that it was one, and that it failed by `csp`; the others say nothing.
  const sent = [];
  const left = (r) => sent.push(new URL(r.url()).pathname);
  page.on("requestfinished", left);
  page.on("requestfailed", (r) => r.failure()?.errorText !== "csp" && left(r));
  await caretAfter(page, "<h1>Notes</h1>");
  await page.keyboard.type('<img src="/dear-diary" alt="Mine" />');
  await expect(state(page)).toHaveText("Compiles");
  await expect(drawn(page).locator("img")).toHaveAttribute("src", "/dear-diary");
  await page.waitForTimeout(300);
  expect(sent.filter((path) => path.startsWith("/d"))).toEqual([]);
});

test("a page that cannot be drawn here is not passed off as the program's", async ({ page }) => {
  await page.goto("/learn/something-that-stays");
  const caption = program(page).locator("figcaption");
  const given = "The page it makes, as the server first sends it, where notes is “Buy milk” and “Ring the plumber”.";
  await expect(caption).toHaveText(given);
  const source = await field(page).inputValue();
  await field(page).fill(source.replaceAll("notes", "items"));
  await expect(state(page)).toHaveText("Compiles");
  await expect(caption).toHaveText("The page before your change. The new program compiles, but its page needs items from a server.");
  await page.getByRole("button", { name: "Put it back" }).click();
  await expect(caption).toHaveText(given);
});

test("a compiler that did not load is asked for again at the next change", async ({ page, context }) => {
  let refuse = true;
  await context.route("**/client/*.{wasm,mjs}", (route) => (refuse && /worker|wasm/.test(route.request().url()) ? route.abort() : route.continue()));
  await page.goto("/learn/a-page");
  const source = await field(page).inputValue();
  await field(page).fill(`${source}\n`);
  await expect(state(page)).toHaveText("Not checked");
  await expect(note(page)).toContainText("The compiler did not load");
  // The page beside it is not this program's.
  const caption = program(page).locator("figcaption");
  await expect(caption).toHaveText("The page before your change.");
  // A mistake that got no answer does not move the page at a later one.
  await page.getByRole("button", { name: "Make this mistake in the program" }).last().click();
  await expect(state(page)).toHaveText("Not checked");
  refuse = false;
  const there = await scrolled(page, 500);
  await change(page, `${source}\n\n`);
  await expect(state(page)).toHaveText("Compiles");
  await expect(caption).toHaveText("The page it makes, as the server first sends it.");
  expect(await page.evaluate(() => window.scrollY)).toBe(there);
});

/** Stops the next `n` checks part way, as a browser that runs the compiler
 * wrongly does. In the worker's own file: Firefox gives a route none that a
 * worker imports. */
async function stopping(context, n) {
  await context.route("**/client/worker.mjs", async (route) => {
    // Unpacked by its server: Firefox asks for zstd, which Playwright reads no
    // text out of, and pleris.dev sends it.
    const sent = await route.fetch({ headers: { ...route.request().headers(), "accept-encoding": "identity" } });
    const body = (await sent.text()).replace(
      'import { checker } from "./compiler.mjs";',
      `import { checker as whole } from "./compiler.mjs";
let stops = ${n};
const checker = async (module) => {
  const made = await whole(module);
  return (...asked) => {
    if (stops-- > 0) throw new WebAssembly.RuntimeError("Unreachable code should not be executed");
    return made(...asked);
  };
};`,
    );
    expect(body).toContain("checker as whole");
    await route.fulfill({ response: sent, body });
  });
}

test("a check that the browser stops part way is made again, and the reader hears of its answer alone", async ({ page, context }) => {
  await stopping(context, 1);
  await page.goto("/");
  await page.getByRole("button", { name: "Make it private" }).click();
  await expect(heard(page)).toHaveText("It compiles. MyNotes is kept for one reader at a time.");
});

test("a program that stops the compiler twice is said to, and the next one is checked", async ({ page, context }) => {
  await stopping(context, 2);
  await page.goto("/learn/a-page");
  const source = await field(page).inputValue();
  await change(page, `${source}\n`);
  await expect(state(page)).toHaveText("Not checked");
  await expect(note(page)).toContainText("The compiler stopped part way through this program.");
  await change(page, `${source}\n\n`);
  await expect(state(page)).toHaveText("Compiles");
});

test("a mistake put back before the answer leaves the page where the reader has it", async ({ page }) => {
  await page.goto("/learn/something-you-can-add-to");
  await page.getByRole("button", { name: "Make this mistake in the program" }).last().click();
  await page.getByRole("button", { name: "Put it back" }).click();
  const source = await field(page).inputValue();
  const there = await scrolled(page, 600);
  await change(page, `${source}\n`);
  await expect(page.getByRole("button", { name: "Put it back" })).toBeVisible();
  await expect(state(page)).toHaveText("Compiles");
  expect(await page.evaluate(() => window.scrollY)).toBe(there);
});

test("typing before a mistake's answer comes leaves the page where the reader has it", async ({ page, context }) => {
  let answer;
  const held = new Promise((go) => (answer = go));
  await context.route("**/client/*.wasm", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/learn/something-you-can-add-to");
  const source = await field(page).inputValue();
  await page.getByRole("button", { name: "Make this mistake in the program" }).last().click();
  const there = await scrolled(page, 700);
  await change(page, `${source}\n`);
  answer();
  await expect(state(page)).toHaveText("Compiles");
  expect(await page.evaluate(() => window.scrollY)).toBe(there);
});

test("putting a program back does not move the page", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  for (const lesson of ["at-once", "whose-notes-they-are"]) {
    await page.goto(`/learn/${lesson}`);
    await page.getByRole("button", { name: "Make this mistake in the program" }).first().click();
    await expect(state(page)).toHaveText("Does not compile");
    const there = await page.evaluate(() => window.scrollY);
    await page.getByRole("button", { name: "Put it back" }).click();
    await expect(state(page)).toHaveText("Compiles");
    // Two frames: a browser brings a caret into view as it draws the next.
    await page.evaluate(() => new Promise((go) => requestAnimationFrame(() => requestAnimationFrame(go))));
    expect(await page.evaluate(() => window.scrollY), lesson).toBe(there);
  }
});

test("the text and the caret's field are the same size, a program that ends in empty lines too", async ({ page }) => {
  await page.goto("/learn/a-page");
  await field(page).fill(`${await field(page).inputValue()}\n\n\n`);
  await expect(state(page)).toHaveText("Compiles");
  const [text, caret] = await program(page).locator(".stack").evaluate((el) => [el.querySelector("pre").scrollHeight, el.querySelector("textarea").scrollHeight]);
  expect(Math.abs(text - caret)).toBeLessThanOrEqual(1);
});
