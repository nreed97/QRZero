import { expect, test, type Page } from "@playwright/test";

const now = Math.floor(Date.now() / 1000);
const spot = { call: "3Y0K", freq_hz: 14025000, band: "20m", mode: "CW", comment: "up 1", grid: null, time: now - 60 };
const dxped = {
  items: [{
    id: 0, manual: false, call: "3Y0K", start: "2026-10-01", end: "2026-11-01", note: "Bouvet", active: true, entity: "Bouvet", prefix: "3Y", dxcc: 24,
    need: { new_dxcc: false, bands: ["20m"], modes: [], unknown: false }, needed: true, spot,
    slots: [
      { band: "20m", group: "CW", worked: false, spot },
      { band: "40m", group: "CW", worked: true, spot: null },
    ],
  }],
  fetched_at: now, error: null, url: "",
};

async function closeWizard(page: Page) {
  const wizard = page.getByRole("dialog", { name: "QRZero setup" });
  if (await wizard.waitFor({ timeout: 3000 }).then(() => true, () => false)) await wizard.getByRole("button", { name: "Close", exact: true }).click();
}

test("a DXpedition opens into its band and mode scorecard", async ({ page }) => {
  await page.route("**/api/dxpeditions", (r) => (r.request().method() === "GET" ? r.fulfill({ json: dxped }) : r.continue()));
  await page.goto("/?token=e2e");
  await closeWizard(page);
  const tab = page.getByRole("tab", { name: "DXpeditions" });
  if (!(await tab.isVisible())) {
    await page.getByRole("button", { name: /^Layout/ }).click();
    await page.getByRole("menu").getByLabel("DXpeditions").check();
    await page.getByRole("button", { name: /^Layout/ }).click();
  }
  await tab.click();

  const pane = page.locator(".dxped-pane");
  await expect(pane.getByText("1 new on now")).toBeVisible();
  const toggle = pane.getByRole("button", { name: "3Y0K bands and modes" });
  await toggle.click();
  const card = pane.getByLabel("3Y0K scorecard");
  await expect(card.getByTitle(/^40m CW: worked/)).toHaveText("W");
  await expect(card.getByTitle(/^20m CW: not worked\. 3Y0K spotted on 14025\.0/)).toHaveText("*");
  await toggle.click();
  await expect(card).toHaveCount(0);
});
