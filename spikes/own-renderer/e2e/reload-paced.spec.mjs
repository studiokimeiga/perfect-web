// ADR-0444 — a page read again to recover, and told to again at once, waits.
//
// A host that answers every document with `reload` was asked again as fast
// as it answered: 438 documents in three seconds, by one open page
// (ADR-0220, amended 2026-12-24). The first reload is made at once, as
// before; each after it, while documents go on failing within ten seconds,
// waits twice as long as the last.
//
// The clock is the test's, so a wait is exact, and passed over.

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
    if (r.isNavigationRequest() && r.frame() === page.mainFrame()) {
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

/** That nothing is read again in `ms`, but for its last millisecond. */
async function waits(page, told, ms) {
  const { documents } = told;
  await page.clock.runFor(ms - 1);
  // What a reload would have asked for by now, had it been made.
  await page.evaluate(() => fetch("/pw-handlers").then((r) => r.text()));
  expect(told.documents).toBe(documents);
  await page.clock.runFor(1);
  await expect.poll(() => told.documents).toBe(documents + 1);
}

test("a page told to reload is read again at once, and then waits twice as long each time", async ({ page }) => {
  const told = await toldToReload(page);
  await page.goto("/cart");
  // The first's own reload, with no wait: the clock has not moved.
  await document(page, told, 2);
  for (const [i, ms] of [500, 1000, 2000, 4000, 8000, 16_000, 30_000, 30_000].entries()) {
    await document(page, told, 2 + i);
    await waits(page, told, ms);
  }
});

test("a wait is as much as twice as long, by chance", async ({ page }) => {
  const told = await toldToReload(page, 1);
  await page.goto("/cart");
  await document(page, told, 2);
  await waits(page, told, 1000);
  await document(page, told, 3);
  await waits(page, told, 2000);
});

test("a page that waits asks its host nothing more", async ({ page }) => {
  const told = await toldToReload(page);
  await page.goto("/cart");
  await document(page, told, 2);
  await page.clock.runFor(400);
  await page.evaluate(() => fetch("/pw-handlers").then((r) => r.text()));
  expect(told.asked).toBe(1);
});

test("a page that went on for ten seconds is read again at once", async ({ page }) => {
  const told = await toldToReload(page);
  told.last = 1;
  await page.goto("/cart");
  await document(page, told, 2);
  await page.clock.runFor(10_000);
  expect(told.documents).toBe(2);
  await page.evaluate((frame) => window.__pwTestApply(frame), JSON.parse(RELOAD).frames[0]);
  await expect.poll(() => told.documents).toBe(3);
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
  const refused = () =>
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
  await document(page, told, 1);
  await refused();
  await document(page, told, 2);
  await refused();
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
  await page.evaluate(() => fetch("/pw-handlers").then((r) => r.text()));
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
  await page.evaluate(() => fetch("/pw-handlers").then((r) => r.text()));
  expect(told.documents).toBe(2);
  send();
  await expect(page).toHaveURL(/\/cart$/);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  // The page left had one more wait to end, and is let go.
  await page.clock.runFor(60_000);
  await page.evaluate(() => fetch("/pw-handlers").then((r) => r.text()));
  expect(await page.evaluate(() => window.__kept)).toBe(true);
  expect(told.documents).toBe(2);
});
