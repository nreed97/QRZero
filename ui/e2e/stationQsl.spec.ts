import { expect, test, type Page } from "@playwright/test";
import { qslRoute } from "../src/qslRoute";

test("QSL route parts", () => {
  expect(qslRoute("3Y0J", "via LA7GIA", { QRZ_LOTW: "1", QRZ_MQSL: "1" })).toEqual(["via LA7GIA", "cards", "LoTW"]);
  expect(qslRoute("OK2CQR", "", { QRZ_BUREAU: "1", QRZ_DIRECT: "1", QRZ_EQSL: "1" })).toEqual(["bureau", "direct", "eQSL"]);
  // The note speaks for the routes it names; a note that isn't just a call is shown as written.
  expect(qslRoute("K1ABC", "LOTW, direct only", { QRZ_LOTW: "1", QRZ_DIRECT: "1" })).toEqual(["LOTW, direct only"]);
  expect(qslRoute("K1ABC", "", { QRZ_MQSL: "0" })).toEqual(["no cards"]);
  expect(qslRoute("K1ABC", "", { QRZ_BUREAU: "0", QRZ_DIRECT: "0" })).toEqual(["no cards"]);
  expect(qslRoute("K1ABC", "", {})).toEqual([]);
});

// Named to run after smoke.spec.ts, which needs the fresh data folder for its first-run steps.
// The entry panel needs a callsign, so finish the setup wizard when the data folder is still fresh.
async function setup(page: Page) {
  const wizard = page.getByRole("dialog", { name: "QRZero setup" });
  if (!(await wizard.waitFor({ timeout: 3000 }).then(() => true, () => false))) return;
  await wizard.getByLabel("Callsign", { exact: true }).fill("n0call");
  await wizard.getByRole("button", { name: "Next" }).click();
  await wizard.getByRole("button", { name: "Skip" }).click();
  await wizard.getByLabel("Grid").fill("EN34");
  await wizard.getByRole("button", { name: "Next" }).click();
  await wizard.getByRole("button", { name: "Next" }).click();
  await wizard.getByRole("button", { name: "Next" }).click();
  await wizard.getByRole("button", { name: "Skip" }).click();
  await wizard.getByRole("button", { name: "Skip" }).click();
  await wizard.getByRole("button", { name: "Start logging" }).click();
}

test("Station pane shows the QSL route on one line", async ({ page }) => {
  // A stand-in for the lookup, which needs a QRZ or HamQTH login.
  await page.route("**/api/logs/*/lookup/*", (r) => {
    const call = new URL(r.request().url()).pathname.split("/").pop()!.toUpperCase();
    const known = call === "3Y0J";
    return r.fulfill({
      json: {
        call,
        worked: { call_count: 0, call_slots: [], recent: [], dxcc_count: 0, dxcc_slots: [] },
        entity: null,
        station: known ? { CALL: call, NAME: "Bouvet DXpedition", COUNTRY: "Bouvet", QSL_VIA: "LA7GIA", QRZ_LOTW: "1", QRZ_MQSL: "1" } : { CALL: call, NAME: "Sam" },
        source: "QRZ",
        error: null,
        note: null,
      },
    });
  });
  await page.goto("/?token=e2e");
  await setup(page);
  const tab = page.getByRole("tab", { name: "Station", exact: true });
  if (await tab.count()) await tab.click();
  const call = page.getByTestId("call");
  await call.fill("3Y0J");
  await call.press("Tab");
  await expect(page.locator(".qsl-route")).toHaveText("QSL: via LA7GIA · cards · LoTW");
  // Nothing known: no line.
  await call.fill("K1ABC");
  await call.press("Tab");
  await expect(page.locator(".station-call")).toHaveText("K1ABC");
  await expect(page.locator(".qsl-route")).toHaveCount(0);
});
