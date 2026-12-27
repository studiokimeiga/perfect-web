// ADR-0448 — what the browser draws after a press keeps what is typed in it.
//
// A press is shown before it is answered (ADR-0172). What the browser drew for
// it was made anew at the next press, and once more when the server's own
// came, and what its reader had typed there went with it. Each test types in
// one such place while the answers are held, and looks again once they came.

import { test, expect } from "@playwright/test";

/** The page, its cart holding the menu's first `items`. From here no press is
 * answered until `answered()`, and then each of them. */
async function redrawn(page, items) {
  await page.goto("/demo/redrawn/47");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  for (let i = 0; i < items; i++) await page.locator(".add").nth(i).click();
  await reconciled(page, items);
  let go;
  const until = new Promise((resolve) => (go = resolve));
  let asked = 0;
  await page.route("**/command/**", async (route) => {
    asked += 1;
    await until;
    await route.fallback();
  });
  return async (presses) => {
    await expect.poll(() => asked).toBeGreaterThan(0);
    go();
    await reconciled(page, items + presses);
  };
}

/** That `count` presses in all are no longer only shown: the page holds what
 * the server made of each. */
const reconciled = (page, count) =>
  expect
    .poll(() => page.evaluate(() => window.__pw.log.filter((l) => /^(reconciled|restored) cart/.test(l)).length))
    .toBe(count);

/** Set by a test whose page is to be read again. Any other that is (ADR-0443)
 * would show what it should, and not by what this file is about. */
let isReadAgain = false;
test.beforeEach(() => (isReadAgain = false));
test.afterEach(async ({ page }) => {
  const again = await page.evaluate(() => [window.__pw?.takenAt, window.__pw?.refused].some((n) => n !== undefined));
  expect(again, "the page was read again").toBe(isReadAgain);
});

const row = (page, at) => page.locator("#lines > li").nth(at);
/** `field` typed in, and marked, to be told from one put in its place. */
async function type(field, text) {
  await field.fill(text);
  await field.evaluate((node) => {
    node.__mine = true;
    node.setSelectionRange(1, 1);
  });
}
/** `field` as it was left. */
async function isAsTyped(field, text) {
  await expect(field).toHaveValue(text);
  expect(await field.evaluate((node) => node.__mine), "the same field").toBe(true);
}
/** And typed in still, where the caret was. */
async function isTypedIn(field) {
  await expect(field).toBeFocused();
  expect(await field.evaluate((node) => node.selectionStart)).toBe(1);
}

test("a row a press adds is typed in while it waits, and is the server's after", async ({ page }) => {
  const answered = await redrawn(page, 1);
  await page.locator(".add").nth(1).click();
  await expect(page.locator("#lines > li")).toHaveCount(2);
  await type(row(page, 1).locator(".note"), "no sugar");
  await page.evaluate(() => document.querySelectorAll("#lines .more")[1].click());
  await expect(row(page, 1).locator(".more")).toHaveText("2");
  await expect(row(page, 1).locator(".many")).toBeVisible();
  await isAsTyped(row(page, 1).locator(".note"), "no sugar");
  await answered(2);
  await expect(page.locator("#lines > li")).toHaveCount(2);
  await isAsTyped(row(page, 1).locator(".note"), "no sugar");
  await isTypedIn(row(page, 1).locator(".note"));
  // It is the server's: what it says of the row from here is of this one.
  await row(page, 1).locator(".more").click();
  await reconciled(page, 4);
  await expect(row(page, 1).locator(".more")).toHaveText("3");
  await isAsTyped(row(page, 1).locator(".note"), "no sugar");
  await row(page, 1).locator(".gone").click();
  await reconciled(page, 5);
  await expect(page.locator("#lines > li")).toHaveCount(1);
});

test("a row the server drew keeps what is typed in it as a press shows more", async ({ page }) => {
  const answered = await redrawn(page, 2);
  await type(row(page, 0).locator(".note"), "a gift");
  await page.evaluate(() => document.querySelector("#lines .more").click());
  await expect(row(page, 0).locator(".many")).toBeVisible();
  await isAsTyped(row(page, 0).locator(".note"), "a gift");
  await isTypedIn(row(page, 0).locator(".note"));
  await answered(1);
  await isAsTyped(row(page, 0).locator(".note"), "a gift");
  await isTypedIn(row(page, 0).locator(".note"));
});

test("a block keeps what is typed in it as a press changes it", async ({ page }) => {
  const answered = await redrawn(page, 1);
  await type(page.locator("#sent-to"), "Ada");
  await page.evaluate(() => document.querySelector("#lines .more").click());
  await expect(page.locator("#within")).toHaveText("2 to send");
  await isAsTyped(page.locator("#sent-to"), "Ada");
  await answered(1);
  await isAsTyped(page.locator("#sent-to"), "Ada");
  await isTypedIn(page.locator("#sent-to"));
});

test("a block's list shows what a press makes of each row (ADR-0449)", async ({ page }) => {
  const answered = await redrawn(page, 2);
  const packing = page.locator("#packing > li");
  await expect(packing).toHaveText([/^1 of /, /^1 of /]);
  await page.evaluate(() => document.querySelector("#lines .more").click());
  // Shown before it is answered, and as the server has it after.
  await expect(packing).toHaveText([/^2 of /, /^1 of /]);
  await page.evaluate(() => document.querySelectorAll(".add")[2].click());
  await expect(packing).toHaveText([/^2 of /, /^1 of /, /^1 of /]);
  await answered(2);
  await expect(packing).toHaveText([/^2 of /, /^1 of /, /^1 of /]);
});

test("a block's list keeps each row's own, one a press added among them", async ({ page }) => {
  const answered = await redrawn(page, 2);
  const box = (at) => page.locator("#packing > li").nth(at).locator(".box");
  await type(box(1), "the blue one");
  await page.evaluate(() => document.querySelectorAll(".add")[2].click());
  await expect(page.locator("#packing > li")).toHaveCount(3);
  await isAsTyped(box(1), "the blue one");
  await type(box(2), "the red one");
  await answered(1);
  await expect(page.locator("#packing > li")).toHaveCount(3);
  await isAsTyped(box(1), "the blue one");
  await isAsTyped(box(2), "the red one");
  await isTypedIn(box(2));
  // The first goes, and each of the others is still its own.
  await page.locator("#lines .gone").first().click();
  await reconciled(page, 4);
  await expect(page.locator("#packing > li")).toHaveCount(2);
  await isAsTyped(box(0), "the blue one");
  await isAsTyped(box(1), "the red one");
});

test("what another tab changes meanwhile leaves the row a press added as it is typed in", async ({ page }) => {
  const answered = await redrawn(page, 1);
  await page.locator(".add").nth(1).click();
  await type(row(page, 1).locator(".note"), "no sugar");
  const other = await page.context().newPage();
  await other.goto("/demo/redrawn/47");
  await other.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await other.locator(".add").nth(2).click();
  await reconciled(other, 1);
  await other.close();
  // The server's rows, and after them the one that is still only shown.
  await expect(page.locator("#lines > li")).toHaveCount(3);
  await isAsTyped(row(page, 2).locator(".note"), "no sugar");
  await isTypedIn(row(page, 2).locator(".note"));
  await answered(1);
  await expect(page.locator("#lines > li")).toHaveCount(3);
  await isAsTyped(row(page, 2).locator(".note"), "no sugar");
});

test("a row that another tab gives another shape is the row it was", async ({ page }) => {
  await redrawn(page, 2);
  await type(row(page, 0).locator(".note"), "a gift");
  const other = await page.context().newPage();
  await other.goto("/demo/redrawn/47");
  await other.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await other.locator("#lines .more").first().click();
  await reconciled(other, 1);
  await other.close();
  await expect(row(page, 0).locator(".many")).toBeVisible();
  await expect(page.locator("#lines .name")).toHaveText([/.+/, /.+/]);
  await isAsTyped(row(page, 0).locator(".note"), "a gift");
  await isTypedIn(row(page, 0).locator(".note"));
});

test("a row a press added shows what the server has of it, where the next press is refused", async ({ page }) => {
  await redrawn(page, 1);
  await page.unrouteAll();
  const waiting = [];
  await page.route("**/command/**", async (route) => {
    const refused = await new Promise((answer) => waiting.push(answer));
    if (refused) await route.fulfill({ status: 202, contentType: "application/json", body: '{"committed":false}' });
    else await route.fallback();
  });
  await page.locator(".add").nth(1).click();
  await type(row(page, 1).locator(".note"), "no sugar");
  await page.evaluate(() => document.querySelectorAll("#lines .more")[1].click());
  await expect(row(page, 1).locator(".more")).toHaveText("2");
  await expect.poll(() => waiting.length).toBeGreaterThan(0);
  waiting.shift()(false);
  await expect.poll(() => waiting.length).toBeGreaterThan(0);
  waiting.shift()(true);
  await expect(row(page, 1).locator(".more")).toHaveText("1");
  await expect(row(page, 1).locator(".many")).toHaveCount(0);
  await isAsTyped(row(page, 1).locator(".note"), "no sugar");
});

test("a row a press added shows what the server has of it, where the press guessed wrong", async ({ page }) => {
  let hear;
  const until = new Promise((resolve) => (hear = resolve));
  await page.route("**/stream**", async (route) => {
    await until;
    await route.fallback();
  });
  await redrawn(page, 0);
  await page.unroute("**/command/**");
  // Another tab has one already, which this page has not heard.
  const other = await page.context().newPage();
  await other.goto("/demo/redrawn/47");
  await other.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await other.locator(".add").first().click();
  await reconciled(other, 1);
  await other.close();
  await page.locator(".add").first().click();
  await expect(row(page, 0).locator(".more")).toHaveText("1");
  await type(row(page, 0).locator(".note"), "no sugar");
  hear();
  await expect(row(page, 0).locator(".more")).toHaveText("2");
  await expect(page.locator("#lines > li")).toHaveCount(1);
  await isAsTyped(row(page, 0).locator(".note"), "no sugar");
});

test("a block's rows that came before the page's first press are the server's too", async ({ page }) => {
  await redrawn(page, 0);
  const other = await page.context().newPage();
  await other.goto("/demo/redrawn/47");
  await other.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await other.locator(".add").nth(0).click();
  await other.locator(".add").nth(1).click();
  await reconciled(other, 2);
  await other.close();
  const box = page.locator("#packing > li").nth(1).locator(".box");
  await type(box, "the blue one");
  await page.evaluate(() => document.querySelector("#lines .more").click());
  await expect(page.locator("#within")).toHaveText("3 to send");
  await isAsTyped(box, "the blue one");
});

/** A change the server is said to have made: `patches` of the page's own
 * template, from what `made` makes of the markup of part `part`. */
const changed = (page, part, made) =>
  page.evaluate(
    ([part, made]) => {
      const parts = window.__pw.parts;
      const [html] = new RegExp(`<!--pw:s${part}-->.*<!--pw:e${part}-->`, "s").exec(document.body.innerHTML);
      const rows = html.match(/<!--pw:s(\d+)@([\w-]+)-->.*?<!--pw:e\1@\2-->/gs);
      const names = rows.map((row) => /@([\w-]+)-->/.exec(row)[1]);
      const patches = new Function("html", "rows", "names", `return ${made}`)(html, rows, names);
      window.__pwTestApply({
        frame: "patch_set",
        protocol: 1,
        basis: { resources: [{ entry: `a-change-of-${part}`, version: 1 }] },
        patches: patches.map((operation) => ({ target: { template: parts.schema, instances: [], part }, operation })),
      });
    },
    [part, made],
  );

test("a row of another shape in another place is the row it was, there", async ({ page }) => {
  await redrawn(page, 2);
  await type(row(page, 0).locator(".note"), "a gift");
  const [first, second] = await page.locator("#lines .name").allTextContents();
  await changed(
    page,
    1,
    `[{ op: "remove_instance", instance: names[0] },
      { op: "insert_after", instance: names[1], html: rows[0].replace("Remove</button>", "Remove</button><i>new</i>") }]`,
  );
  await expect(page.locator("#lines .name")).toHaveText([second, first]);
  await expect(row(page, 1).locator("i")).toHaveText("new");
  await expect(page.locator("#lines > li")).toHaveCount(2);
});

test("a block's rows that cannot be told apart are not taken for each other", async ({ page }) => {
  await redrawn(page, 2);
  // The server's word of a block is not of what the page holds.
  await changed(page, 9, `[{ op: "replace_range", html: html.replace(rows[0], "") }]`);
  await expect(page.locator("#packing > li")).toHaveCount(1);
  await type(page.locator("#packing .box"), "the blue one");
  await page.evaluate(() => document.querySelector("#lines .more").click());
  await expect(page.locator("#packing > li")).toHaveCount(2);
  await expect(page.locator("#packing .box").first()).toHaveValue("");
});

test("a block's row that is another's is not taken for the one in its place", async ({ page }) => {
  await redrawn(page, 2);
  const names = await page.locator("#lines .name").allTextContents();
  // As many rows as the page holds, and one of them is not of them.
  await changed(page, 9, `[{ op: "replace_range", html: html.replaceAll(names[0], "another").replaceAll("${names[0]}", "Mocha") }]`);
  await expect(page.locator("#packing > li").first()).toContainText("Mocha");
  await type(page.locator("#packing .box").first(), "for the mocha");
  await page.evaluate(() => document.querySelector("#lines .more").click());
  await expect(page.locator("#packing > li").first()).toContainText(names[0]);
  await expect(page.locator("#packing .box").first()).toHaveValue("");
});

test("a page read again knows its rows by its new document", async ({ page }) => {
  isReadAgain = true;
  await redrawn(page, 2);
  // As of a host that makes its addresses with another key.
  await page.route("**/demo/redrawn/47", async (route) => {
    if (route.request().isNavigationRequest()) return route.fallback();
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(/(?<=<!--pw:[se]\d+@)/g, "another-") });
  });
  await page.evaluate(() => window.__pwTestApply({ frame: "recovery", protocol: 1, recovery: { recovery: "reload" } }));
  await page.waitForFunction(() => window.__pw.takenAt > 0);
  const box = page.locator("#packing .box").nth(1);
  await type(box, "the blue one");
  await page.evaluate(() => document.querySelector("#lines .more").click());
  await expect(page.locator("#within")).toHaveText("3 to send");
  await isAsTyped(box, "the blue one");
});

test("a list the server renders whole has the row a press added, drawn again", async ({ page }) => {
  const answered = await redrawn(page, 1);
  await page.locator(".add").nth(1).click();
  await expect(page.locator("#lines > li")).toHaveCount(2);
  await page.evaluate(() => (window.__whole = true));
  await changed(page, 1, `[{ op: "replace_range", html: html.replace(rows[1], "") }]`);
  await expect(page.locator("#lines > li")).toHaveCount(1);
  await page.evaluate(() => window.__pwTestBatch({ frames: [] }));
  await expect(page.locator("#lines > li")).toHaveCount(2);
  await answered(1);
  await expect(page.locator("#lines > li")).toHaveCount(2);
});

test("a row whose press is refused goes, and the others keep theirs", async ({ page }) => {
  await redrawn(page, 1);
  await type(row(page, 0).locator(".note"), "a gift");
  await type(page.locator("#packing .box").first(), "the blue one");
  await page.unrouteAll();
  let refuse;
  const until = new Promise((resolve) => (refuse = resolve));
  await page.route("**/command/**", async (route) => {
    await until;
    await route.fulfill({ status: 202, contentType: "application/json", body: '{"committed":false}' });
  });
  await page.locator(".add").nth(1).click();
  await expect(page.locator("#lines > li")).toHaveCount(2);
  refuse();
  await expect(page.locator("#lines > li")).toHaveCount(1);
  await expect(page.locator("#packing > li")).toHaveCount(1);
  await isAsTyped(row(page, 0).locator(".note"), "a gift");
  await isAsTyped(page.locator("#packing .box").first(), "the blue one");
});

test("a block that shows its other arm is another", async ({ page }) => {
  const answered = await redrawn(page, 1);
  await type(page.locator("#sent-to"), "Ada");
  await page.locator("#lines .gone").click();
  await expect(page.locator("#wish")).toBeVisible();
  await expect(page.locator("#sent-to")).toHaveCount(0);
  await answered(1);
  await page.locator(".add").first().click();
  await expect(page.locator("#sent-to")).toHaveValue("");
});

/** Each row under `list` whose field says it was typed for another. */
const mixedUp = (page, list = "#lines") =>
  page.locator(`${list} > li`).evaluateAll((rows) =>
    rows
      .map((row) => [(row.querySelector(".name") ?? row).textContent.trim(), row.querySelector("input").value])
      .filter(([name, typed]) => typed !== "" && typed !== `for ${name}`),
  );

/** Each field under `list` typed in with the name of its own row. */
async function typeEach(page, list = "#lines") {
  for (const li of await page.locator(`${list} > li`).all()) {
    const name = (await li.locator(".name").count()) > 0 ? li.locator(".name") : li;
    await li.locator("input[type=text]").first().fill(`for ${(await name.textContent()).trim()}`);
  }
}

const names = (page) => page.locator("#lines .name").allTextContents();

/** Another tab of the reader's, at the page. */
async function otherTab(page) {
  const other = await page.context().newPage();
  await other.goto("/demo/redrawn/47");
  await other.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  return other;
}

test("a page told late, as two presses wait, has each row's own in it", async ({ page }) => {
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  let hear;
  const until = new Promise((resolve) => (hear = resolve));
  await page.route("**/stream**", async (route) => {
    await until;
    await route.fallback();
  });
  const answered = await redrawn(page, 0);
  await page.locator(".add").nth(2).click();
  await page.locator(".add").nth(0).click();
  await expect(page.locator("#lines > li")).toHaveCount(2);
  await typeEach(page);
  // Longer than a host tells a page that does not ask (ADR-0297).
  await page.waitForTimeout(3500);
  const other = await otherTab(page);
  await other.locator(".add").nth(1).click();
  await reconciled(other, 1);
  hear();
  await expect(page.locator("#lines > li")).toHaveCount(3);
  expect(await mixedUp(page)).toEqual([]);
  // And one of what waits here is added there too.
  await other.locator(".add").nth(0).click();
  await reconciled(other, 2);
  await expect(page.locator("#lines .more").nth(1)).toHaveText("2");
  expect(await mixedUp(page)).toEqual([]);
  await answered(2);
  await expect.poll(() => names(page)).toEqual(await names(await otherTab(page)));
  expect(await mixedUp(page)).toEqual([]);
  // None of what was typed is lost, either.
  const typed = await page.locator("#lines .note").evaluateAll((notes) => notes.map((n) => n.value).filter(Boolean));
  expect(typed).toHaveLength(2);
  expect(errors).toEqual([]);
});

test("a page told late of the row its press is on says what the server has of it", async ({ page }) => {
  let hear;
  const until = new Promise((resolve) => (hear = resolve));
  await redrawn(page, 1);
  await page.route("**/stream**", async (route) => {
    await until;
    await route.fallback();
  });
  await page.goto("/demo/redrawn/47");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await page.locator("#lines .more").click();
  await expect(page.locator("#lines .more")).toHaveText("2");
  await page.waitForTimeout(3500);
  const other = await otherTab(page);
  await other.locator("#lines .more").click();
  await reconciled(other, 1);
  hear();
  // The other tab's, and this page's, which still waits.
  await expect(page.locator("#lines .more")).toHaveText("3");
  await expect(page.locator("#lines .many")).toHaveCount(1);
  await expect(page.locator("#within")).toHaveText("3 to send");
});

/** The page's presses, and what they add to a cart as `added` makes it: the
 * lines for a new `line` in a cart that had `was`. */
const adding = (page, added) =>
  page.route("**/speculation/demo.redrawn*", async (route) => {
    const response = await route.fetch();
    const body = (await response.text()).replace("export const commands =", "const made =");
    const altered = `
      const added = ${added};
      const isIn = (was, line) => was.some((l) => l.item_id === line.item_id);
      const over = (was, now) => ({ ...now, lines: now.lines.flatMap((line) => (isIn(was.lines, line) ? line : added(line, was.lines))) });
      export const commands = Object.fromEntries(Object.entries(made).map(([name, all]) => [name, all.map((s) =>
        ({ ...s, transition: (value, args) => over(value, s.transition(value, args)) }))]));`;
    await route.fulfill({ response, body: body + altered });
  });

/** A new line keyed by how many there are, as the feed's and the guestbook's
 * are, whose key the server is to make. */
const keyedByCount = (page) => adding(page, "(line, was) => ({ ...line, item_id: `pending-${was.length}` })");

test("a row keyed by how many there are is its press's, as another tab adds one", async ({ page }) => {
  await keyedByCount(page);
  await redrawn(page, 0);
  await page.locator(".add").nth(1).click();
  await page.locator(".add").nth(2).click();
  await expect(page.locator("#lines > li")).toHaveCount(2);
  for (const list of ["#lines", "#packing", "#shelf"]) await typeEach(page, list);
  await row(page, 1).locator(".note").focus();
  const other = await otherTab(page);
  await other.locator(".add").nth(0).click();
  await reconciled(other, 1);
  await expect(page.locator("#lines > li")).toHaveCount(3);
  for (const list of ["#lines", "#packing", "#shelf"]) expect(await mixedUp(page, list), list).toEqual([]);
  // Nor does what is typed next go in another's.
  await expect(page.locator("#cart")).toBeFocused();
});

test("two rows of one press, keyed by what the page holds, are each its own as that changes", async ({ page }) => {
  await adding(
    page,
    `(line, was) => ["", " too"].map((more, i) => ({ ...line, name: line.name + more, item_id: \`pending-\${Number(was[0]?.unit_price ?? 0) + i}\` }))`,
  );
  await redrawn(page, 1);
  await page.locator(".add").nth(1).click();
  await expect(page.locator("#lines > li")).toHaveCount(3);
  for (const list of ["#lines", "#packing", "#shelf"]) await typeEach(page, list);
  // Its price goes up by one, which no part of the page shows: the second's
  // key is the first's from here.
  await page.evaluate(() => {
    const { entry, value } = window.__pw.parts.entries.cart;
    const espresso = { item_id: "espresso", name: "Espresso", quantity: 1, unit_price: 351 };
    window.__pwTestBatch({ frames: [{ frame: "entry_value", protocol: 1, entry, version: 1e9, value: { ...value, lines: [espresso] } }] });
  });
  await expect(page.locator("#lines > li")).toHaveCount(3);
  for (const list of ["#lines", "#packing", "#shelf"]) {
    expect(await mixedUp(page, list), list).toEqual([]);
    await expect(page.locator(`${list} input`).first(), list).not.toHaveValue("");
  }
});

/** From here each press waits for its own answer: what this gives refuses the
 * first that waits, or has the server answer it. */
async function eachHeld(page) {
  await page.unroute("**/command/**");
  const waiting = [];
  await page.route("**/command/**", async (route) => {
    const as = await new Promise((answer) => waiting.push(answer));
    if (as !== "refused") return route.fallback();
    await route.fulfill({ status: 202, contentType: "application/json", body: '{"committed":false}' });
  });
  return async (as) => {
    await expect.poll(() => waiting.length).toBeGreaterThan(0);
    waiting.shift()(as);
  };
}

test("a row keyed by how many there are is its press's, as the one before is refused", async ({ page }) => {
  await keyedByCount(page);
  await redrawn(page, 1);
  const answer = await eachHeld(page);
  await page.locator(".add").nth(1).click();
  await page.locator(".add").nth(2).click();
  await expect(page.locator("#lines > li")).toHaveCount(3);
  for (const list of ["#lines", "#packing", "#shelf"]) await typeEach(page, list);
  await row(page, 2).locator(".more").focus();
  await answer("refused");
  await expect(page.locator("#lines > li")).toHaveCount(2);
  await expect(page.locator("#cart")).toBeFocused();
  for (const list of ["#lines", "#packing", "#shelf"]) {
    expect(await mixedUp(page, list), list).toEqual([]);
    // The server's own row keeps its.
    await expect(page.locator(`${list} input`).first()).not.toHaveValue("");
  }
});

test("rows of another value than the page holds are not taken for each other", async ({ page }) => {
  isReadAgain = true;
  await redrawn(page, 2);
  await page.unroute("**/command/**");
  let go;
  const until = new Promise((resolve) => (go = resolve));
  await page.route("**/command/**", async (route) => {
    await until;
    await route.fallback();
  });
  await page.route("**/demo/redrawn/47", async (route) => {
    const response = await route.fetch();
    const said = (await response.text()).replace(/(<script[^>]*id="pw-parts"[^>]*>)(.*?)(<\/script>)/s, (_, open, json, close) => {
      const parts = JSON.parse(json);
      parts.entries.cart.value.lines.shift();
      return open + JSON.stringify(parts).replaceAll("<", "\\u003c") + close;
    });
    await route.fulfill({ response, body: said });
  }, { times: 1 });
  await page.goto("/demo/redrawn/47");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  for (const list of ["#lines", "#packing", "#shelf"]) await typeEach(page, list);
  await page.locator(".add").nth(2).click();
  await page.waitForFunction(() => window.__pw.log.some((l) => /^speculated/.test(l)));
  for (const list of ["#lines", "#packing", "#shelf"]) expect(await mixedUp(page, list), list).toEqual([]);
  // It reads itself again once its press is answered, and goes on.
  go();
  // Waited for: the press shows three rows before it is answered.
  await page.waitForFunction(() => window.__pw.takenAt > 0);
  await expect(page.locator("#lines > li")).toHaveCount(3);
  await expect(page.locator("#packing > li")).toHaveCount(3);
  for (const list of ["#lines", "#packing", "#shelf"]) expect(await mixedUp(page, list), list).toEqual([]);
});

test("a view that is given the value keeps each row's own", async ({ page }) => {
  const answered = await redrawn(page, 2);
  const mark = (at) => page.locator("#shelf .mark").nth(at);
  await type(mark(1), "the blue one");
  await page.evaluate(() => document.querySelectorAll(".add")[2].click());
  await expect(page.locator("#shelf > li")).toHaveCount(3);
  await isAsTyped(mark(1), "the blue one");
  await type(mark(2), "the red one");
  await answered(1);
  await expect(page.locator("#shelf > li")).toHaveCount(3);
  await isAsTyped(mark(1), "the blue one");
  await isAsTyped(mark(2), "the red one");
  await isTypedIn(mark(2));
});

test("a block that is a view's use of itself keeps each row's own", async ({ page }) => {
  await redrawn(page, 2);
  // The page with its block as such a use (ADR-0203): an instance, whose own
  // address is the first in what it shows. No cart holds a cart, so no page
  // here has one.
  await page.route("**/demo/redrawn/47", async (route) => {
    const response = await route.fetch();
    const asInstance = (_, open, json, close) => {
      const parts = JSON.parse(json);
      const chunks = parts.regions["9"].then.filter((c) => c.value?.id !== 10);
      const inner = parts.parts.filter((p) => p.id > 9 && p.id < 14);
      parts.regions["9"] = { part: "instance", id: 9, path: "m.Packing~ui", args: [["cart", "cart"]], elements: 0, deepest: 3 };
      parts.templates = { ...parts.templates, "m.Packing~ui": { template: { path: "m.Packing~ui", params: ["cart"], chunks }, parts: inner } };
      Object.assign(parts.parts.find((p) => p.id === 9), { kind: "instance", value: "m.Packing~ui" });
      return open + JSON.stringify(parts).replaceAll("<", "\\u003c") + close;
    };
    const body = (await response.text())
      .replace(/<!--pw:([se])9-->/g, "<!--pw:$19@theirs-->")
      .replace(/(<p id="within">)<!--pw:s10-->.*?<!--pw:e10-->/s, "$1")
      .replace(/(<script[^>]*id="pw-parts"[^>]*>)(.*?)(<\/script>)/s, asInstance);
    await route.fulfill({ response, body });
  });
  await page.goto("/demo/redrawn/47");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await typeEach(page, "#packing");
  await page.evaluate(() => document.querySelectorAll(".add")[2].click());
  await expect(page.locator("#packing > li")).toHaveCount(3);
  expect(await mixedUp(page, "#packing")).toEqual([]);
  for (const at of [0, 1]) await expect(page.locator("#packing .box").nth(at)).toHaveValue(/^for /);
});

for (const [what, control] of [["what is typed", ".note"], ["a key pressed on a button", ".more"]]) {
  test(`${what} as a press is refused is for no other row`, async ({ page }) => {
    await redrawn(page, 1);
    const answer = await eachHeld(page);
    await page.locator(".add").nth(1).click();
    await page.locator(".add").nth(1).click();
    await expect(row(page, 1).locator(".more")).toHaveText("2");
    await row(page, 1).locator(control).focus();
    await answer("refused");
    await expect(row(page, 1).locator(".more")).toHaveText("1");
    await page.keyboard.type("gar");
    await expect(page.locator("#cart")).toBeFocused();
    await expect(row(page, 0).locator(".note")).toHaveValue("");
  });
}

for (const [where, isHere] of [["this page", true], ["another tab", false]]) {
  test(`what is typed in a row that ${where} takes away is for no other row`, async ({ page }) => {
    await redrawn(page, 3);
    const at = isHere ? page : await otherTab(page);
    await row(page, 1).locator(".note").focus();
    await page.keyboard.type("no su");
    // Pressed with focus left where it is, as Safari leaves it.
    await row(at, 1).locator(".gone").evaluate((button) => button.click());
    await expect(page.locator("#lines > li")).toHaveCount(2);
    await page.keyboard.type("gar");
    await expect(page.locator("#cart")).toBeFocused();
    for (const n of [0, 1]) await expect(row(page, n).locator(".note")).toHaveValue("");
  });
}

test("what is typed in a row keyed by how many there are is for no other, as its press is answered", async ({ page }) => {
  await keyedByCount(page);
  await redrawn(page, 0);
  const answer = await eachHeld(page);
  await page.locator(".add").nth(1).click();
  await page.locator(".add").nth(2).click();
  await row(page, 0).locator(".note").focus();
  await page.keyboard.type("for Cor");
  await answer("by the server");
  await reconciled(page, 1);
  await expect.poll(() => names(page)).toEqual(["Cortado", "Cold Brew"]);
  await page.keyboard.type("tado");
  await expect(row(page, 1).locator(".note")).toHaveValue("");
  await expect(page.locator("#cart")).toBeFocused();
});

for (const [does, control] of [["removes", ".gone"], ["adds one to", ".more"]]) {
  test(`a key pressed as its row's press is answered ${does} no other row`, async ({ page }) => {
    // The server's row has another key than the press gave it, so the row its
    // reader is on goes, and another comes.
    await keyedByCount(page);
    await redrawn(page, 0);
    const answer = await eachHeld(page);
    await page.locator(".add").nth(1).click();
    await page.locator(".add").nth(2).click();
    await row(page, 0).locator(control).focus();
    await answer("by the server");
    await reconciled(page, 1);
    await expect.poll(() => names(page)).toEqual(["Cortado", "Cold Brew"]);
    await page.keyboard.press("Enter");
    await expect(page.locator("#cart")).toBeFocused();
    expect(await names(page)).toEqual(["Cortado", "Cold Brew"]);
    await expect(page.locator("#lines .more")).toHaveText(["1", "1"]);
  });
}

test("what is typed in a list that nothing labels is for no other row of it", async ({ page }) => {
  await keyedByCount(page);
  await redrawn(page, 0);
  await page.locator(".add").nth(1).click();
  await page.locator(".add").nth(2).click();
  await expect(page.locator("#shelf > li")).toHaveCount(2);
  await typeEach(page, "#shelf");
  await page.locator("#shelf .mark").nth(1).focus();
  const other = await otherTab(page);
  await other.locator(".add").nth(0).click();
  await reconciled(other, 1);
  await expect(page.locator("#shelf > li")).toHaveCount(3);
  await page.keyboard.type("no sugar");
  expect(await mixedUp(page, "#shelf")).toEqual([]);
  await expect(page.locator("body")).toBeFocused();
});

test("a row is its press's place in it, as the press before is refused", async ({ page }) => {
  // The first press adds one row and the second two, keyed by how many there
  // are: the second's first row has then the key its other had.
  await adding(
    page,
    `(line, was) => (line.name === "Cortado" ? [""] : ["", " too"]).map((more, i) =>
      ({ ...line, name: line.name + more, item_id: \`pending-\${was.length + i}\` }))`,
  );
  await redrawn(page, 0);
  const answer = await eachHeld(page);
  await page.locator(".add").nth(1).click();
  await page.locator(".add").nth(2).click();
  await expect(page.locator("#lines > li")).toHaveCount(3);
  for (const list of ["#lines", "#packing", "#shelf"]) await typeEach(page, list);
  await answer("refused");
  await expect(page.locator("#lines > li")).toHaveCount(2);
  for (const list of ["#lines", "#packing", "#shelf"]) expect(await mixedUp(page, list), list).toEqual([]);
});

/** The page at `path`, not heard of for longer than a host tells a page that
 * does not ask (ADR-0297), and what has it heard of again. */
async function cutOff(page, path) {
  let hear;
  const until = new Promise((resolve) => (hear = resolve));
  await page.route("**/stream**", async (route) => {
    await until;
    await route.fallback();
  });
  await page.goto(path);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await page.waitForTimeout(3500);
  return hear;
}

test("a page told late that another tab undid its press shows it no more", async ({ page }) => {
  await redrawn(page, 0);
  await page.unroute("**/command/**");
  const hear = await cutOff(page, "/demo/redrawn/47");
  await page.locator(".add").nth(1).click();
  await expect(page.locator("#lines > li")).toHaveCount(1);
  const other = await otherTab(page);
  await other.locator("#lines .gone").first().click();
  await reconciled(other, 1);
  hear();
  await expect(page.locator("#lines > li")).toHaveCount(0);
  await expect(page.locator("#wish")).toBeVisible();
});

test("a page told late by what it asked for has the cart its rows are of", async ({ page }) => {
  await redrawn(page, 2);
  await page.unroute("**/command/**");
  const hear = await cutOff(page, "/demo/again");
  await typeEach(page);
  const other = await otherTab(page);
  await other.locator("#lines .gone").first().click();
  await reconciled(other, 1);
  await other.locator(".add").nth(2).click();
  await reconciled(other, 2);
  await page.locator("#word").fill("tea");
  await page.waitForTimeout(700);
  hear();
  await expect(page.locator("#said")).toHaveText("You said tea.");
  await expect.poll(() => names(page)).toEqual(["Cortado", "Cold Brew"]);
  await typeEach(page);
  const answer = await eachHeld(page);
  await page.locator("#lines .more").first().click();
  await expect(page.locator("#lines .more").first()).toHaveText("2");
  expect(await names(page)).toEqual(["Cortado", "Cold Brew"]);
  expect(await mixedUp(page)).toEqual([]);
  await answer("by the server");
  await reconciled(page, 1);
  expect(await names(page)).toEqual(["Cortado", "Cold Brew"]);
  expect(await mixedUp(page)).toEqual([]);
});

test("what is typed in a row goes on there, as other rows come and go", async ({ page }) => {
  await redrawn(page, 0);
  const answer = await eachHeld(page);
  await page.locator(".add").nth(1).click();
  await expect(page.locator("#lines > li")).toHaveCount(1);
  const note = row(page, 0).locator(".note");
  await note.focus();
  await page.keyboard.type("no ");
  await note.evaluate((it) => (window.typedIn = it));
  const isTypedIn = () => page.evaluate(() => document.activeElement === window.typedIn);
  const other = await otherTab(page);
  // One before it and one after it, by the server's order.
  for (const [at, n] of [[0, 2], [2, 3]]) {
    await other.locator(".add").nth(at).click();
    await reconciled(other, n - 1);
    await expect(page.locator("#lines > li")).toHaveCount(n);
    expect(await isTypedIn(), `row ${n} came`).toBe(true);
  }
  await page.keyboard.type("sugar");
  await answer("by the server");
  await reconciled(page, 1);
  expect(await isTypedIn(), "answered").toBe(true);
  await page.keyboard.type(", please");
  await expect(page.locator("#lines > li", { hasText: "Cortado" }).locator(".note")).toHaveValue("no sugar, please");
});
