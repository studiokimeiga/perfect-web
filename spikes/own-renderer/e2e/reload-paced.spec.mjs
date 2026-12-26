// ADR-0444 — a page read again to recover, and told to again at once, waits.
//
// A host that answers every document with `reload` was asked again as fast
// as it answered: 438 documents in three seconds, by one open page
// (ADR-0220, amended 2026-12-24). The first reload is made at once, as
// before; each after it, while documents go on failing within ten seconds,
// waits twice as long as the last.
//
// The clock is the test's, so a wait is exact, and passed over.
//
// A page is read again where it stands since ADR-0443, or loaded whole where
// its document is not its own. Both wait by the one rule, and a document is
// one either way.

import { test, expect } from "@playwright/test";

const RELOAD = '{"cursor":0,"frames":[{"frame":"recovery","protocol":1,"recovery":{"recovery":"reload"}}]}\n';

/** A page on a clock that stands still, its half of each wait that chance
 * decides `chance`, and each document's subscription told to reload, as far
 * as the `told.last`th document. What was asked for, counted. */
async function toldToReload(page, chance = 0) {
  const told = { last: Infinity, documents: 0, asked: 0 };
  await page.clock.install({ time: new Date("2026-12-24T12:00:00Z") });
  await page.clock.pauseAt(new Date("2026-12-24T12:00:01Z"));
  await page.addInitScript((chance) => (Math.random = () => chance), chance);
  page.on("request", (r) => {
    if (r.isNavigationRequest() || r.url() === page.url()) {
      told.documents += 1;
      told.asked = 0;
    }
  });
  await page.route("**/stream?**", (route) => {
    told.asked += 1;
    if (told.documents > told.last) return route.fallback();
    return route.fulfill({ contentType: "application/x-ndjson", body: RELOAD });
  });
  return told;
}

/** The `n`th document, started, and answered what it is told. */
async function document(page, told, n) {
  await expect.poll(() => told.documents).toBe(n);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  await expect.poll(() => told.asked).toBeGreaterThan(0);
}

/** The page told to reload, as by a frame of its host's. */
const reload = (page) => page.evaluate((frame) => window.__pwTestApply(frame), JSON.parse(RELOAD).frames[0]);

/** A change the page cannot apply. */
const refused = (page) =>
  page.evaluate(() =>
    window.__pwTestApply({
      frame: "patch_set",
      protocol: 1,
      basis: { resources: [{ entry: "a-new-entry", version: 1 }] },
      patches: [
        { target: { template: window.__pw.parts.schema, instances: [], part: 9999 }, operation: { op: "replace_text", text: "x" } },
      ],
    }),
  );

/** What a page would have asked for by now, had it, is asked for. */
const answered = (page) => page.evaluate(() => fetch("/pw-handlers").then((r) => r.text()));

/** That nothing is read again in `ms`, but for its last millisecond. */
async function waits(page, told, ms) {
  const { documents } = told;
  await page.clock.runFor(ms - 1);
  await answered(page);
  expect(told.documents).toBe(documents);
  await page.clock.runFor(1);
  await expect.poll(() => told.documents).toBe(documents + 1);
}

/** Each document of the page's with no mark, as one for every reader has. */
async function unmarked(page) {
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(/"mark":"\w+"/, '"mark":null') });
  });
}

for (const [how, before] of [["read again", () => {}], ["loaded again", unmarked]]) {
test(`a page told to reload is ${how} at once, and then waits twice as long each time`, async ({ page }) => {
  await before(page);
  const told = await toldToReload(page);
  await page.goto("/cart");
  // The first's own reload, with no wait: the clock has not moved.
  await document(page, told, 2);
  for (const [i, ms] of [500, 1000, 2000, 4000, 8000, 16_000, 30_000, 30_000].entries()) {
    await document(page, told, 2 + i);
    await waits(page, told, ms);
  }
});
}

test("a wait is as much as twice as long, by chance", async ({ page }) => {
  const told = await toldToReload(page, 1);
  await page.goto("/cart");
  await document(page, told, 2);
  await page.evaluate(() => history.replaceState({ ...history.state, other: "kept" }, ""));
  await waits(page, told, 1000);
  await document(page, told, 3);
  // What else its history entry holds, as the place it was scrolled to.
  expect(await page.evaluate(() => history.state.other)).toBe("kept");
  await waits(page, told, 2000);
});

test("a page that waits asks a host that has nothing for it less and less", async ({ page }) => {
  const told = await toldToReload(page, 7);
  await page.goto("/cart");
  // Four seconds, by this chance.
  await document(page, told, 2);
  for (const [i, ms] of [250, 500, 1000, 2000].entries()) {
    expect(told.asked).toBe(1 + i);
    await page.clock.runFor(ms - 1);
    await answered(page);
    expect(told.asked).toBe(1 + i);
    await page.clock.runFor(1);
    await expect.poll(() => told.asked).toBe(2 + i);
    await answered(page);
  }
  expect(told.documents).toBe(2);
});

test("a host that has something again is asked as before", async ({ page }) => {
  const told = await toldToReload(page, 7);
  await page.goto("/cart");
  await document(page, told, 2);
  // Told once more, then answered: with nothing new, and at once.
  told.last = 0;
  let now = 0;
  await page.route("**/stream?**", (route) => {
    now += 1;
    return now > 3 ? route.fallback() : route.fulfill({ contentType: "application/x-ndjson", body: "" });
  });
  await page.clock.runFor(250);
  await expect.poll(() => now).toBe(4);
});

test("a page hidden and shown again as it waits to ask has one subscription", async ({ page }) => {
  const told = await toldToReload(page, 7);
  await page.goto("/cart");
  await document(page, told, 2);
  await page.evaluate(() => {
    dispatchEvent(new PageTransitionEvent("pagehide", { persisted: true }));
    dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }));
  });
  await expect.poll(() => told.asked).toBe(2);
  await answered(page);
  await page.clock.runFor(250);
  await expect.poll(() => told.asked).toBe(3);
  await answered(page);
  expect(told.asked).toBe(3);
});

test("a page that went on for ten seconds is read again at once", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 1;
  await page.goto("/cart");
  await document(page, told, 2);
  await page.clock.runFor(10_000);
  expect(told.documents).toBe(2);
  await reload(page);
  await document(page, told, 3);
  // And one that went on for less waits.
  await page.clock.runFor(9999);
  await reload(page);
  await waits(page, told, 500);
});

test("a page that the browser said it leaves, and did not, is read again where it stands", async ({ page }) => {
  const told = await toldToReload(page);
  await page.goto("/cart");
  await document(page, told, 2);
  // As at a link to a file that it downloads (ADR-0445).
  await page.evaluate(() => {
    window.__kept = true;
    dispatchEvent(new Event("beforeunload"));
  });
  told.last = 2;
  await page.clock.runFor(1000);
  await document(page, told, 3);
  expect(await page.evaluate(() => window.__kept)).toBe(true);
});

test("a press under way is answered before its page is read again", async ({ page }) => {
  const told = await toldToReload(page);
  await page.goto("/stores/47");
  await document(page, told, 2);
  told.last = 0;
  let send;
  const held = new Promise((resolve) => (send = resolve));
  let pressed = false;
  await page.route("**/command/**", async (route) => {
    pressed = true;
    await held;
    await route.fallback();
  });
  await page.getByRole("button", { name: "Add Espresso" }).click();
  await expect.poll(() => pressed).toBe(true);
  await page.clock.runFor(5000);
  await answered(page);
  expect(told.documents).toBe(2);
  const done = page.waitForResponse("**/command/**");
  send();
  expect((await done).ok()).toBe(true);
  await document(page, told, 3);
  await expect(page.locator("#cart-lines li")).toHaveCount(1);
});

test("a press made as another is answered is answered too", async ({ page }) => {
  const told = await toldToReload(page);
  await page.goto("/stores/47");
  await document(page, told, 2);
  told.last = 0;
  const sent = [];
  await page.route("**/command/**", async (route) => {
    await new Promise((resolve) => sent.push(resolve));
    await route.fallback();
  });
  const add = page.getByRole("button", { name: "Add Espresso" });
  await add.click();
  await expect.poll(() => sent.length).toBe(1);
  await page.clock.runFor(5000);
  await add.click();
  await expect.poll(() => sent.length).toBe(2);
  const first = page.waitForResponse("**/command/**");
  sent[0]();
  await (await first).finished();
  // Real time, in which a page that waited for the first alone is read again.
  await page.waitForTimeout(500);
  expect(told.documents).toBe(2);
  sent[1]();
  await document(page, told, 3);
  await expect(page.locator("#cart-lines")).toContainText("2");
});

test("a clock set back is no reload just made", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 0;
  await page.goto("/cart");
  await document(page, told, 1);
  await page.evaluate(() => history.replaceState({ again: [Date.now() + 3_600_000, 6] }, ""));
  await page.reload();
  await document(page, told, 2);
  await reload(page);
  await document(page, told, 3);
});

test("a page loaded again keeps what else its history entry holds", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 0;
  await page.goto("/stores/47");
  await document(page, told, 1);
  await unmarked(page);
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  expect(await page.evaluate(() => history.state.pw)).toBe(true);
  await reload(page);
  await document(page, told, 2);
  const { pw, again } = await page.evaluate(() => history.state);
  expect(pw).toBe(true);
  expect(again).toHaveLength(2);
});

test("a page that waits for its next one, which was none, is read again then", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 0;
  await page.goto("/cart");
  await document(page, told, 1);
  let answer;
  const asked = new Promise((resolve) => {
    void page.route((url) => url.pathname === "/", (route) => {
      answer = () => route.fulfill({ status: 204 });
      resolve();
    });
  });
  await page.locator('header a[href="/"]').click();
  await asked;
  await reload(page);
  for (let i = 0; i < 5; i++) await page.clock.runFor(1000);
  await answered(page);
  expect(told.documents).toBe(1);
  await answer();
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  for (let i = 0; i < 2; i++) await page.clock.runFor(1000);
  await document(page, told, 2);
});

test("two reasons at once are one reload", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 0;
  await page.goto("/cart");
  await document(page, told, 1);
  const waited = await page.evaluate((frame) => {
    const waited = [];
    window.setTimeout = (_, ms) => waited.push(ms);
    window.__pwTestApply(frame);
    window.__pwTestApply(frame);
    return waited;
  }, JSON.parse(RELOAD).frames[0]);
  // A second would wait, and stop the first where its document is slow.
  expect(waited).toEqual([]);
  await document(page, told, 2);
});

test("a change that cannot be applied, again and again, waits as a reload does", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 0;
  await page.goto("/cart");
  await document(page, told, 1);
  await refused(page);
  await document(page, told, 2);
  await refused(page);
  await waits(page, told, 500);
});

test("a page left while it waits is not read again", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 2;
  await page.goto("/cart");
  await document(page, told, 2);
  await page.goto("/");
  await document(page, told, 3);
  await page.clock.runFor(60_000);
  await answered(page);
  expect(told.documents).toBe(3);
});

test("a page whose next page is on its way in its layout waits for that", async ({ page }) => {
  const told = await toldToReload(page);
  await page.goto("/");
  await document(page, told, 2);
  told.last = 0;
  let send;
  const held = new Promise((resolve) => (send = resolve));
  await page.route("**/cart", async (route) => {
    await held;
    await route.fallback();
  });
  await page.evaluate(() => (window.__kept = true));
  await page.locator("#header-cart").click();
  await page.clock.runFor(5000);
  await answered(page);
  expect(told.documents).toBe(2);
  send();
  await expect(page).toHaveURL(/\/cart$/);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  // The page left had one more wait to end, and is let go.
  await page.clock.runFor(60_000);
  await answered(page);
  expect(await page.evaluate(() => window.__kept)).toBe(true);
  expect(told.documents).toBe(2);
});
