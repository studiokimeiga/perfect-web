// ADR-0456: a thread that takes no more replies says so where one was sent, keeps
// what was written, and is still there to read. Until the bound was set, enough
// replies made a thread's page answer 503 to everyone.
import { test } from "@playwright/test";
import { expect } from "../../assertion-expect.mjs";
import { FEED_PORTS } from "../../host-metadata.mjs";

test.use({
  baseURL: async ({}, use, testInfo) => {
    await use(`http://127.0.0.1:${FEED_PORTS[testInfo.project.name]}`);
  },
});

test("a reply too deep in its thread is refused in words, and kept", async ({ browser, page }) => {
  const other = await browser.newContext();
  let presses = 0;
  const asked = async (command, data) => {
    const answer = await other.request.post(`/command/feed.app.${command}`, {
      headers: { "content-type": "application/json", "pw-interaction": `${command}-${Date.now()}-${++presses}` },
      data,
    });
    expect(answer.status()).toBe(202);
  };
  const newest = async (path) => {
    const html = await (await other.request.get(path)).text();
    return [...html.matchAll(/href="\/post\/(p\d+)"/g)].map((found) => found[1]);
  };
  await asked("post", ["The first of many"]);
  let at = (await newest("/"))[0];
  // The spec has this host to itself, so each answer has the next number.
  for (let deep = 1; deep <= 60; deep++) {
    await asked("reply", [at, `Answer ${deep}`]);
    at = `p${Number(at.slice(1)) + 1}`;
  }
  await other.close();
  await page.goto(`/post/${at}`);
  await expect(page.locator("main")).toContainText("Answer 60");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  const words = page.getByLabel("Your reply");
  await words.fill("One more");
  await page.getByRole("button", { name: "Reply", exact: true }).click();
  await expect(page.locator("#full")).toHaveText("This thread is full: no more replies fit here.");
  await expect(words).toHaveValue("One more");
  await expect(page.locator("#counts")).toContainText("0 replies");
});
