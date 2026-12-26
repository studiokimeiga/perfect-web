// pleris.dev's programs, in a reader's browser (ADR-0448): the compiler runs
// in the page, under the site's own policy, and says there what it says at a
// terminal. Without it, or before it, the page already says it all.
import { test } from "@playwright/test";
import { expect } from "../assertion-expect.mjs";

const program = (page) => page.locator("[data-program]");
const field = (page) => program(page).locator("textarea");
const state = (page) => program(page).getByRole("status");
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

test("with no script, a lesson still has its program, its page and what the compiler says", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto("/learn/whose-notes-they-are");
  await expect(program(page).locator("pre")).toContainText("owned by author");
  await expect(page.getByText("MyNotes is User<UserId> and declares a shared cache").first()).toBeVisible();
  await expect(page.getByText("The page it makes, as the server first sends it.")).toBeVisible();
  // No button that would do nothing.
  await expect(page.getByRole("button")).toHaveCount(0);
  await context.close();
});

test("on a phone, a lesson's note stands over its program, and no page is wider than the screen", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of ["/", "/learn/", "/learn/at-once", "/measured", "/guide/why", "/e/PW5106"]) {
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
