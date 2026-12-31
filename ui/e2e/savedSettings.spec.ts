import { expect, test, type Page } from "@playwright/test";

async function open(page: Page) {
  await page.goto("/?token=e2e");
  await closeWizard(page);
}

// A log with no callsign yet opens the setup wizard at every load.
async function closeWizard(page: Page) {
  const wizard = page.getByRole("dialog", { name: "QRZero setup" });
  if (await wizard.waitFor({ timeout: 3000 }).then(() => true, () => false)) await wizard.getByRole("button", { name: "Close", exact: true }).click();
}

// The desktop app has a new address each start, so only what is copied to the log database survives.
test("closing the update notice is remembered when the browser's storage is gone", async ({ page }) => {
  await page.clock.install();
  await page.route("**/api/updates", (r) => r.fulfill({ json: { enabled: true, current: "1.0.0", update: { version: "9.9.9", url: "https://example.com" } } }));
  await open(page);
  const notice = page.locator(".update-notice");
  await page.clock.fastForward(60_000);
  await expect(notice).toContainText("Version 9.9.9 is available");
  const saved = page.waitForResponse((r) => r.request().method() === "PUT" && /ui\.local$/.test(r.url()) && (r.request().postData() ?? "").includes("9.9.9"));
  await notice.getByRole("button", { name: "Hide the update notice" }).click();
  await page.clock.fastForward(1_000);
  await saved;
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await closeWizard(page);
  const checked = page.waitForResponse("**/api/updates");
  await page.clock.fastForward(60_000);
  await checked;
  await expect(notice).toHaveCount(0);
});

test("the Marathon mode filter is remembered", async ({ page }) => {
  await open(page);
  const marathon = async () => {
    await page.getByRole("tab", { name: "Awards" }).click();
    await page.getByRole("button", { name: "Marathon", exact: true }).click();
  };
  await marathon();
  const mode = page.getByLabel("Marathon mode");
  await mode.selectOption("cw");
  await page.reload();
  await closeWizard(page);
  await marathon();
  await expect(mode).toHaveValue("cw");
  // Put things back for the specs that follow.
  await mode.selectOption("mixed");
  await page.getByRole("button", { name: "DXCC", exact: true }).click();
  await page.getByRole("tab", { name: "Log" }).click();
});
