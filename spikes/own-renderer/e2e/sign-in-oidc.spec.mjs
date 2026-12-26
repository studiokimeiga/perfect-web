// ADR-0450: signed in through an OpenID provider at its own origin, in three
// engines. The feed's host is told of a provider at another site
// (`PW_IDENTITY=oidc`), which the test runs (`openid-provider.mjs`):
//   - a host serves while its provider cannot be reached, and says that a
//     sign-in could not start; once it can be, its link to try again starts one;
//   - the feed's own form goes to the origin its provider names, which is not
//     its issuer's and which its page's policy lets it, and the reader comes
//     back signed in, by a new session;
//   - one who goes back without signing in is told that they did not.
import { expect, test } from "@playwright/test";
import { SIGN_IN_PORTS, openIssuer } from "../host-metadata.mjs";
import { ADA, openIdProvider } from "./openid-provider.mjs";

test.use({
  baseURL: async ({}, use, testInfo) => {
    await use(`http://127.0.0.1:${SIGN_IN_PORTS[testInfo.project.name]}`);
  },
});

test.describe.configure({ mode: "serial" });

/** The provider, while a test runs it. */
let provider = null;
const starts = async (testInfo) => {
  provider = await openIdProvider(openIssuer("sign-in", testInfo.project.name));
};

/** The provider begun, and read by the host: a page's policy names what its
 * provider last said. */
const isRead = async (page, testInfo) => {
  await starts(testInfo);
  await expect(async () => {
    const answer = await page.request.get("/sign-in", { maxRedirects: 0 });
    expect(answer.status()).toBe(303);
  }).toPass({ timeout: 20_000 });
};

test.afterEach(async () => {
  await provider?.end();
  provider = null;
});

/** The home page, its handlers attached. */
async function home(page) {
  await page.goto("/");
  await page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");
}

const signIn = (page) => page.getByRole("button", { name: "Sign in" }).click();
const atTheProvider = (page) => page.getByRole("heading", { name: "The provider" });
const session = async (page) => (await page.context().cookies()).find((cookie) => cookie.name === "pw-session");

test("a host whose provider cannot be reached serves, and says that no sign-in started", async ({ page }, testInfo) => {
  await home(page);
  await expect(page.locator("#signed-out")).toBeVisible();
  await signIn(page);
  await expect(page.getByRole("alert")).toHaveText("Sign-in could not start.");
  await starts(testInfo);
  // Not asked again for a moment, whoever comes.
  await expect(async () => {
    await page.getByRole("link", { name: "Try again" }).click();
    await expect(atTheProvider(page)).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 20_000 });
});

test("a reader signs in at the provider's own origin and comes back who they are", async ({ page }, testInfo) => {
  await isRead(page, testInfo);
  const refused = [];
  page.on("console", (message) => {
    if (/content.security.policy|form-action/i.test(message.text())) refused.push(message.text());
  });
  await home(page);
  const policy = (await page.request.get("/")).headers()["content-security-policy"];
  expect(policy).toContain(`form-action 'self' ${provider.readersAt}`);
  const before = await session(page);
  await signIn(page);
  await expect(atTheProvider(page)).toBeVisible();
  expect(new URL(page.url()).hostname).toBe("localhost");
  const [asked] = provider.asked;
  expect(asked.get("scope")).toBe("openid profile");
  expect(asked.get("code_challenge_method")).toBe("S256");
  expect(asked.has("prompt")).toBe(false);

  await page.getByRole("link", { name: `Continue as ${ADA.name}` }).click();
  await expect(page.locator("#me")).toHaveText(`Signed in as ${ADA.name}`);
  // The code and the state are not left in the address.
  expect(new URL(page.url()).pathname + new URL(page.url()).search).toBe("/");
  const after = await session(page);
  expect(after.value).not.toBe(before.value);
  expect(after).toMatchObject({ httpOnly: true, sameSite: "Lax" });
  expect(refused).toEqual([]);

  await home(page);
  await expect(page.locator("#me")).toHaveText(`Signed in as ${ADA.name}`);
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.locator("#signed-out")).toBeVisible();
});

test("one who goes back without signing in is told so, and is no one", async ({ page }, testInfo) => {
  await isRead(page, testInfo);
  await home(page);
  await signIn(page);
  await page.getByRole("link", { name: "Cancel" }).click();
  await expect(page.getByRole("alert")).toContainText("Sign-in was not completed");
  await home(page);
  await expect(page.locator("#signed-out")).toBeVisible();
});
