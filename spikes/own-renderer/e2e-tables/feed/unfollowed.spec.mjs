// ADR-0456: a follow is told of on the open page of the one followed, and an unfollow
// takes it back there, with nothing read by loading the page again.
import { test } from "@playwright/test";
import { expect } from "../../assertion-expect.mjs";
import { FEED_PORTS } from "../../host-metadata.mjs";

test.use({
  baseURL: async ({}, use, testInfo) => {
    await use(`http://127.0.0.1:${FEED_PORTS[testInfo.project.name]}`);
  },
});

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");

test("an unfollow takes its notification from the open page of who was followed", async ({ browser, page }) => {
  // The post says whose it is, and so where the page of who wrote it is.
  const words = `Who follows me? ${Date.now()}`;
  const posted = await page.request.post("/command/feed.app.post", {
    headers: { "content-type": "application/json", "pw-interaction": `whose-${Date.now()}` },
    data: [words],
  });
  expect(posted.status()).toBe(202);
  await page.goto("/");
  const mine = page.locator("main > ul > li").filter({ hasText: words });
  const profile = await mine.locator("a.handle").getAttribute("href");
  await page.goto("/notifications");
  await ready(page);
  await page.evaluate(() => {
    window.__unreloaded = true;
  });
  await expect(page.locator("#unread-here")).toHaveText("0 unread");
  const context = await browser.newContext();
  const other = await context.newPage();
  await other.goto(profile);
  await ready(other);
  await other.locator("#follow").click();
  await expect(page.locator("#unread-here")).toHaveText("1 unread");
  await expect(page.locator("main")).toContainText("followed you");
  await expect(other.locator("#unfollow")).toHaveCount(1);
  await other.locator("#unfollow").click();
  await expect(page.locator("#unread-here")).toHaveText("0 unread");
  await expect(page.locator("main")).not.toContainText("followed you");
  expect(await page.evaluate(() => window.__unreloaded)).toBe(true);
  await context.close();
});
