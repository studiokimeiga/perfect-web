// ADR-0464 — a page's own `<style>` is CSS, as it is written.
//
// `examples/demo/styled.pw` has one at the top of its page, one in each row of
// a list and one in a block that a press shows. What this shows, in each
// engine:
// - each applies under the page's policy, which allows it by the hash of its
//   text (ADR-0333), so the browser read that very text: with a `>` sent as
//   `&gt;`, or a byte of it another, the browser would refuse or misread it;
// - one that a press puts in the page is allowed as one the page came with is;
// - the control: a stylesheet the build did not write is refused.
import { createHash } from "node:crypto";
import { expect, test } from "@playwright/test";

const ROW = "li > .name { background-color: rgb(13, 14, 15) }";
const LIT = "#lit > p { color: rgb(16, 17, 18) }";

/** The page, started, with what its policy refuses kept, and its policy. */
async function open(page) {
  await page.addInitScript(() => {
    window.__refused = [];
    window.addEventListener(
      "securitypolicyviolation",
      (e) => window.__refused.push(`${e.effectiveDirective} ${e.blockedURI}`),
      true,
    );
  });
  const response = await page.goto("/demo/styled");
  expect(response.status()).toBe(200);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1", null, { polling: 50 });
  return response.headers()["content-security-policy"];
}

const refused = (page) => page.evaluate(() => window.__refused);
const color = (page, selector, property = "color") =>
  page.locator(selector).evaluate((node, name) => getComputedStyle(node)[name], property);
/** The policy's name for a stylesheet of this text. */
const hashed = (css) => `'sha256-${createHash("sha256").update(css, "utf8").digest("base64")}'`;
/** Each `<style>` in the page's body: its text, and whether the browser took
 * it. One a policy refuses has no sheet. */
const styles = (page) =>
  page.evaluate(() =>
    [...document.querySelectorAll("body style")].map((s) => ({ text: s.textContent, taken: s.sheet !== null })),
  );

test("a page's own stylesheet applies, and its policy allows that text alone", async ({ page }) => {
  const policy = await open(page);
  expect(await color(page, "#plain")).toBe("rgb(1, 2, 3)");
  // A `>`, a nested rule beside `--rest: {}`, an at-rule and a string.
  expect(await color(page, "#swatches > li:nth-child(2) > .name")).toBe("rgb(4, 5, 6)");
  expect(await color(page, "#swatches > li:nth-child(1) > .name")).not.toBe("rgb(4, 5, 6)");
  expect(await color(page, "#nested")).toBe("rgb(7, 8, 9)");
  expect(await color(page, "#wide")).toBe("rgb(10, 11, 12)");
  expect(await page.locator("#said").evaluate((node) => getComputedStyle(node, "::after").content)).toBe(
    '"{ > } &amp;"',
  );
  const served = await styles(page);
  expect(served.length, "the page's, and one in each of two rows").toBe(3);
  const directive = policy.split("; ").find((d) => d.startsWith("style-src "));
  for (const { text, taken } of served) {
    expect(taken, text).toBe(true);
    expect(directive).toContain(hashed(text));
  }
  expect(directive).not.toContain("unsafe-inline");
  expect(await refused(page)).toEqual([]);
});

test("one in a loop's row applies in each row, and in a row a press adds", async ({ page }) => {
  const policy = await open(page);
  const rows = page.locator("#swatches > li");
  await expect(rows).toHaveCount(2);
  expect(policy.split(hashed(ROW)).length - 1, "one text, allowed once").toBe(1);
  await page.locator("#add").click();
  await expect(rows).toHaveCount(3);
  // The rows before it would color it too, so its own is asked for.
  const own = await rows.evaluateAll((all) =>
    all.map((li) => ({ text: li.querySelector("style").textContent, taken: li.querySelector("style").sheet !== null })),
  );
  expect(own).toEqual(Array(3).fill({ text: ROW, taken: true }));
  for (const at of [1, 2, 3]) {
    expect(await color(page, `#swatches > li:nth-child(${at}) > .name`, "backgroundColor")).toBe("rgb(13, 14, 15)");
  }
  // And the page's own reaches a row that came after it.
  expect(await color(page, "#swatches > li:nth-child(3) > .name")).toBe("rgb(4, 5, 6)");
  expect(await refused(page)).toEqual([]);
});

test("one in a block applies each time a press shows it", async ({ page }) => {
  const policy = await open(page);
  // Not in the page yet, and allowed already: it is in the build.
  expect((await styles(page)).map((s) => s.text)).not.toContain(LIT);
  expect(policy).toContain(hashed(LIT));
  for (let shown = 0; shown < 2; shown++) {
    await page.locator("#light").click();
    await expect(page.locator("#lit > p")).toBeVisible();
    expect(await color(page, "#lit > p")).toBe("rgb(16, 17, 18)");
    expect(await styles(page)).toContainEqual({ text: LIT, taken: true });
    await page.locator("#light").click();
    await expect(page.locator("#lit")).toHaveCount(0);
  }
  // What was drawn again around it kept the page's own.
  expect(await color(page, "#plain")).toBe("rgb(1, 2, 3)");
  expect(await refused(page)).toEqual([]);
});

test("the control: a stylesheet the build did not write is refused", async ({ page }) => {
  await open(page);
  const taken = await page.evaluate(() => {
    const style = document.createElement("style");
    style.textContent = "#plain { color: rgb(100, 100, 100) }";
    document.body.append(style);
    return style.sheet !== null;
  });
  expect(taken).toBe(false);
  expect(await color(page, "#plain")).toBe("rgb(1, 2, 3)");
  await expect.poll(async () => (await refused(page)).join("\n")).toMatch(/^style-src/);
});
