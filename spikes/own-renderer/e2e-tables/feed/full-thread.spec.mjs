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
  // Other specs write to this host too, so each post is found by where it is: the first
  // by its words, and each answer on the page of the post it answers.
  const reader = await other.newPage();
  const words = `The first of many ${Date.now()}`;
  await asked("post", [words]);
  await reader.goto("/");
  const first = reader.locator("main > ul > li").filter({ hasText: words });
  let at = (await first.locator('a[href^="/post/"]').first().getAttribute("href")).slice("/post/".length);
  for (let deep = 1; deep <= 60; deep++) {
    await asked("reply", [at, `Answer ${deep}`]);
    const html = await (await other.request.get(`/post/${at}`)).text();
    const linked = [...html.matchAll(/href="\/post\/(p\d+)"/g)].map((found) => found[1]);
    at = linked.find((id) => id !== at);
    expect(at).toMatch(/^p\d+$/);
  }
  await other.close();
  await page.goto(`/post/${at}`);
  await expect(page.locator("main")).toContainText("Answer 60");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  const reply = page.getByLabel("Your reply");
  await reply.fill("One more");
  await page.getByRole("button", { name: "Reply", exact: true }).click();
  await expect(page.locator("#full")).toHaveText("This thread is full: no more replies fit here.");
  await expect(reply).toHaveValue("One more");
  await expect(page.locator("#counts")).toContainText("0 replies");
});
