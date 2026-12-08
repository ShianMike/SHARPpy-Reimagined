import type { Page } from "@playwright/test";
import { expect } from "./test";

/** The layer panel's row for one layer id, with its settings exposed. */
async function layerRow(page: Page, id: string) {
  if (["radar", "satellite", "warnings", "watches"].includes(id)) {
    await page.clock.setFixedTime(new Date("2026-10-04T21:00:00Z"));
    await page.getByRole("navigation", { name: "Workspaces" }).getByRole("button", { name: "Live Tracking", exact: true }).click();
  }
  const layers = page.getByRole("group", { name: "Map detail views" }).getByRole("button", { name: "Layers", exact: true });
  if (await layers.getAttribute("aria-expanded") !== "true") await layers.click();
  const mapDetail = ["stations", "station-labels", "model-domain", "place-labels", "boundaries"].includes(id);
  await page.getByRole("group", { name: "Layer categories" }).getByRole("button", { name: mapDetail ? "Map details" : "Weather", exact: true }).click();
  const row = page.getByTestId(`layer-row-${id}`);
  await expect(row).toBeVisible();
  const settings = row.getByRole("button", { name: /settings$/u });
  if (await settings.count() > 0 && await settings.getAttribute("aria-expanded") === "false") {
    await settings.click();
  }
  return row;
}

/** Weather layers use a separate editor; map details keep their inline settings. */
export async function layerSettings(page: Page, id: string) {
  const row = await layerRow(page, id);
  const editor = page.getByTestId(`layer-settings-${id}`);
  return await editor.count() > 0 ? editor : row;
}

/** Turns a layer on through its switch. */
export async function turnOn(page: Page, id: string): Promise<void> {
  const row = await layerRow(page, id);
  const toggle = row.getByRole("switch").first();
  if (await toggle.getAttribute("aria-checked") !== "true") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-checked", "true");
  const settings = row.getByRole("button", { name: /settings$/u });
  if (await settings.count() > 0 && await settings.getAttribute("aria-expanded") === "false") await settings.click();
}
