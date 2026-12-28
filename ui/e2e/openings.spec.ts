import { expect, test } from "@playwright/test";

const headers = { "x-qrzero-token": "e2e" };

test("Band opening alerts are off by default, and save from the Alerts settings", async ({ page, request }) => {
  const before = (await (await request.get("/api/openings", { headers })).json()).config;
  expect(before.enabled).toBe(false);
  // Nothing listens on port 1, so the test never reaches PSK Reporter.
  await request.put("/api/openings", { headers, data: { ...before, host: "127.0.0.1", port: 1 } });
  try {
    await page.goto("/?token=e2e");
    const wizard = page.getByRole("dialog", { name: "QRZero setup" });
    if (await wizard.waitFor({ timeout: 3000 }).then(() => true, () => false)) await wizard.getByRole("button", { name: "Close", exact: true }).click();
    await page.locator(".topbar").getByRole("button", { name: "Menu" }).click();
    await page.locator(".topbar").getByRole("menuitem", { name: "Settings…" }).click();
    await page.getByRole("button", { name: "Alerts", exact: true }).click();

    const box = page.getByRole("group", { name: "Band openings" });
    const on = box.getByLabel("Alert when a band opens");
    await expect(on).not.toBeChecked();
    await on.check();
    await expect(box.getByLabel("Band", { exact: true })).toHaveValue("10m");
    await box.getByLabel("Area").selectOption("");
    await box.getByLabel("Country prefix").fill("ja");
    await box.getByRole("textbox", { name: "Grid" }).fill("em29");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expect(page.getByText("Saved.")).toBeVisible();

    const saved = (await (await request.get("/api/openings", { headers })).json()).config;
    expect(saved).toMatchObject({ enabled: true, grid: "EM29", rules: [{ band: "10m", continent: "", prefix: "JA" }] });
    await expect(box.getByLabel("Band openings now")).toContainText("around EM29");
  } finally {
    await request.put("/api/openings", { headers, data: before });
  }
});
