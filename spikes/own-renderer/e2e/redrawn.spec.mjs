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
