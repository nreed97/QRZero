import { expect, test } from "@playwright/test";

// The window needs a country file, which the shared e2e server may not have, so its two answers
// are stood in for here; the counting itself is covered by the server's tests.
test("best time to try: pick a country and see bands by hour", async ({ page }) => {
  await page.route("**/api/cty/entities", (r) => r.fulfill({ json: [{ prefix: "JA", name: "Japan", dxcc: 339, cont: "AS" }] }));
  await page.route("**/best-time?*", (r) => {
    const hours = (band: string) => Array.from({ length: 24 }, (_, h) => (band === "15m" && h === 23 ? { days: 4, qsos: 6, calls: ["JA1ABC"] } : { days: 0, qsos: 0, calls: [] }));
    return r.fulfill({
      json: {
        name: "Japan", lat: 36.4, lon: 138.4, distance: 9400, radius: 0, country_qsos: 6, qsos: 6,
        near: [{ name: "Japan", qsos: 6 }], bands: ["20m", "15m"].map((band) => ({ band, hours: hours(band) })),
        on_air: Array(24).fill(1), bets: [{ band: "15m", from: 22, to: 1, days: 4 }],
      },
    });
  });
  await page.goto("/?token=e2e");
  // A fresh server opens the setup wizard: close it first.
  const later = page.getByRole("dialog").getByRole("button", { name: "Close" }).first();
  await page.getByRole("button", { name: "Menu" }).waitFor();
  if (await later.isVisible({ timeout: 3000 }).catch(() => false)) await later.click();
  await page.getByRole("button", { name: "Menu" }).click();
  await page.getByRole("menuitem", { name: "Best time to try…" }).click();
  const dialog = page.getByRole("dialog", { name: "Best time to try" });
  await dialog.getByLabel("Country to reach").fill("ja");
  await dialog.getByLabel("Country to reach").press("Enter");
  await expect(dialog.getByText("from 6 QSOs with it")).toBeVisible();
  await expect(dialog.getByText("22-01Z")).toBeVisible();
  await expect(dialog.getByRole("table", { name: "Bands and hours for Japan" })).toContainText("4");
});
