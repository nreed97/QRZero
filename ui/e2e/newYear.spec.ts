import { expect, test } from "@playwright/test";

test("New Year greeting shows only around New Year and stays hidden once closed", async ({ page }) => {
  const greeting = page.locator(".new-year");
  const bar = page.locator(".topbar .clock");
  const at = async (utc: string) => {
    await page.clock.setFixedTime(new Date(utc));
    await page.reload();
    await expect(bar).toBeVisible();
  };
  await page.clock.setFixedTime(new Date("2027-12-31T23:59:00Z"));
  await page.goto("/?token=e2e");
  await expect(bar).toBeVisible();
  await expect(greeting).toHaveCount(0);

  await at("2028-01-06T00:00:00Z");
  await expect(greeting).toHaveCount(0);
  await at("2028-01-05T23:59:00Z");
  await expect(greeting).toContainText("Happy New Year 2028");
  await at("2028-01-01T00:00:00Z");
  await expect(greeting).toContainText("Happy New Year 2028");
  await greeting.getByRole("button", { name: "Hide the New Year greeting" }).click();
  await expect(greeting).toHaveCount(0);
  await page.reload();
  await expect(bar).toBeVisible();
  await expect(greeting).toHaveCount(0);
});
