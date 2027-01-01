// ADR-0482: a view given values the source fixes, in a browser.
//
// `examples/demo/stepper.pw` uses one view three times, each time with another text, two
// numbers and a truth, and another in a list's rows. What this shows:
// - each value is in the document the host sends, escaped where it is written, and no
//   element is left for a branch the source has already chosen;
// - a view's signal begins at the value it is given, and each use counts apart;
// - a press adds what this use was given: where the host rendered it, in a block the
//   browser renders, and in a row, beside a value that is the row's own.
import { expect, test } from "@playwright/test";

const STEPPERS = "/page/demo.stepper.StepperPage~ui";

async function ready(page) {
  await page.goto(STEPPERS);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
}

const step = async (page, id, shows) => {
  await page.locator(`#${id} button`).click();
  await expect(page.locator(`#${id} output`)).toHaveText(shows);
};

test("each value is in the document, where the view shows it", async ({ request }) => {
  const html = await (await request.get(STEPPERS)).text();
  // The document's text and tags, without the comments that mark its parts.
  const markup = html.split('<script type="application/json"')[0].split(/<!--[^]*?-->/).join("");
  expect(markup).toContain('aria-label="Tea"');
  expect(markup).toContain("<b>Add 5 of Tea</b>");
  expect(markup).toContain('aria-label="Rice &amp; &lt;beans>"');
  expect(markup).not.toContain("of Rice");
  expect(markup).toMatch(/<output>2<\/output>/);
  expect(markup).toMatch(/<output>-1<\/output>/);
  expect(markup).toContain("Lunch on Monday");
});

test("a press adds what this use was given", async ({ page }) => {
  await ready(page);
  await step(page, "tea", "7");
  await step(page, "tea", "12");
  // Another use, whose own count began elsewhere and adds another number.
  await step(page, "rice", "0");
  await expect(page.locator("#tea output")).toHaveText("12");
  await expect(page.locator("#rice button")).toHaveAccessibleName("Rice & <beans>");
});

test("so does one in a block the browser renders", async ({ page }) => {
  await ready(page);
  await expect(page.locator("#salt")).toHaveCount(0);
  await page.locator("#more").click();
  await expect(page.locator("#salt button")).toHaveText("Add 3 of Salt");
  await step(page, "salt", "3");
  await step(page, "salt", "6");
  await expect(page.locator("#tea output")).toHaveText("2");
});

test("a row's handler is given the row's value and the fixed one", async ({ page }) => {
  await ready(page);
  await expect(page.locator("#picked")).toHaveText("No meal yet");
  await page.getByRole("button", { name: "Dinner on Tuesday" }).click();
  await expect(page.locator("#picked")).toHaveText("Dinner Tuesday");
  await page.getByRole("button", { name: "Lunch on Monday" }).click();
  await expect(page.locator("#picked")).toHaveText("Lunch Monday");
});
