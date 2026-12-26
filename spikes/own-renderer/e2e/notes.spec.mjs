// The app the guide's lessons end with (`docs/guide/learn.md`): the notes in
// `examples/notes/Notes.pw`, one file, in three engines, on hosts of its own
// (NOTES_PORTS), signed in through the development identity provider. What
// the last lesson and pleris.dev say the app does, it does:
//   - signed out, a reader is given no form, and is asked to sign in;
//   - a note is shown at once, before the server answers, and saved;
//   - a second tab of the same reader is told of it, without a reload;
//   - another reader never sees it;
//   - the same note again is refused, in the app's words, and is not doubled;
//   - removed, it goes from both tabs.
import { test } from "@playwright/test";
import { expect } from "../assertion-expect.mjs";
import { NOTES_PORTS } from "../host-metadata.mjs";

test.use({
  baseURL: async ({}, use, testInfo) => {
    await use(`http://127.0.0.1:${NOTES_PORTS[testInfo.project.name]}`);
  },
});

test.describe.configure({ mode: "default" });

async function home(page) {
  await page.goto("/");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
}

/** A handle no other test or engine has: at most 15 of a-z, 0-9 and _. */
const handle = (testInfo, who) =>
  `${who}${testInfo.project.name.slice(0, 2)}${(Date.now() % 1e7).toString(36)}`.slice(0, 15);

const notes = (page) => page.locator("main li");
const field = (page) => page.getByLabel("New note");
const said = (page) => page.locator("main p[role=status]");

/** A new reader, signed up, on the notes. */
async function reader(browser, testInfo, who) {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto("/sign-up");
  await page.getByLabel("Handle").fill(handle(testInfo, who));
  await page.getByLabel("Name").fill(who);
  await page.getByLabel("Password").fill("correct horse battery");
  await page.getByRole("button", { name: "Sign up" }).click();
  await expect(page).toHaveURL(/\/$/);
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
  return { context, page };
}

async function add(page, text) {
  await field(page).fill(text);
  await page.getByRole("button", { name: "Add" }).click();
}

test("signed out, a reader is given no form and is asked to sign in", async ({ page }) => {
  await home(page);
  await expect(page.getByRole("button", { name: "Sign in" })).toBeVisible();
  await expect(field(page)).toBeHidden();
  await expect(notes(page)).toHaveCount(0);
});

test("a note is one reader's: in each of their tabs without a reload, and in no one else's", async ({ browser }, testInfo) => {
  const ada = await reader(browser, testInfo, "ada");
  const tab = await ada.context.newPage();
  await home(tab);
  const grace = await reader(browser, testInfo, "grace");

  await add(ada.page, "Buy milk");
  await expect(notes(ada.page)).toHaveText([/^\s*Buy milk/]);
  await expect(said(ada.page)).toHaveText("Saved.");
  await expect(field(ada.page)).toHaveValue("");
  await expect(notes(tab)).toHaveText([/^\s*Buy milk/]);

  // Told of nothing: grace's own note arrives, and is the only one.
  await add(grace.page, "Call Ada");
  await expect(said(grace.page)).toHaveText("Saved.");
  await expect(notes(grace.page)).toHaveText([/^\s*Call Ada/]);
  await grace.page.reload();
  await expect(notes(grace.page)).toHaveText([/^\s*Call Ada/]);

  await tab.getByRole("button", { name: "Remove" }).click();
  await expect(notes(tab)).toHaveCount(0);
  await expect(notes(ada.page)).toHaveCount(0);
  await ada.context.close();
  await grace.context.close();
});

test("a note already there is refused in the app's words, and is not shown twice", async ({ browser }, testInfo) => {
  const ada = await reader(browser, testInfo, "dup");
  await add(ada.page, "Buy milk");
  await expect(said(ada.page)).toHaveText("Saved.");
  await add(ada.page, "Buy milk");
  await expect(said(ada.page)).toHaveText("You already have that one.");
  await expect(notes(ada.page)).toHaveCount(1);
  await ada.context.close();
});

test("a note is shown before the server answers", async ({ browser }, testInfo) => {
  const ada = await reader(browser, testInfo, "slow");
  // The command's answer is held until the note is seen.
  let answer;
  const held = new Promise((resolve) => (answer = resolve));
  let sent = 0;
  await ada.page.route("**/*", async (route) => {
    if (route.request().method() !== "POST") return route.continue();
    sent += 1;
    await held;
    await route.continue();
  });
  await add(ada.page, "Water the plants");
  await expect(notes(ada.page)).toHaveText([/^\s*Water the plants/]);
  await expect(said(ada.page)).toHaveText("");
  expect(sent).toBe(1);
  answer();
  await expect(said(ada.page)).toHaveText("Saved.");
  await expect(notes(ada.page)).toHaveCount(1);
  await ada.context.close();
});
