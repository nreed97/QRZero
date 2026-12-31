import { expect, test } from "@playwright/test";

test("New Year greeting shows only around New Year and stays hidden once closed", async ({ page }) => {
  const greeting = page.locator(".new-year");
  const bar = page.locator(".topbar .clock");
  await page.clock.setFixedTime(new Date("2027-03-15T12:00:00"));
  await page.goto("/?token=e2e");
  await expect(bar).toBeVisible();
  await expect(greeting).toHaveCount(0);

  await page.clock.setFixedTime(new Date("2027-12-31T20:00:00"));
  await page.reload();
  await expect(greeting).toContainText("Happy New Year 2028");

  await page.clock.setFixedTime(new Date("2028-01-01T09:00:00"));
  await page.reload();
  await expect(greeting).toContainText("Happy New Year 2028");
  await greeting.getByRole("button", { name: "Hide the New Year greeting" }).click();
  await expect(greeting).toHaveCount(0);
  await page.reload();
  await expect(bar).toBeVisible();
  await expect(greeting).toHaveCount(0);
});
