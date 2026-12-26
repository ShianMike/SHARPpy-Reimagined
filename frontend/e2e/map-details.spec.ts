import { nextFrames, projectPoint } from "./support/app";
import { expect, test } from "./support/test";

test("opens NWS bulletins and local marker details on click only", async ({ page }) => {
  // Software WebGL can take several seconds to redraw each of the five overlays.
  test.setTimeout(120_000);
  await page.clock.setFixedTime(new Date("2026-10-04T21:00:00Z"));
  await page.goto("/");
  await page.getByRole("navigation", { name: "Workspaces" }).getByRole("button", { name: "Live Tracking", exact: true }).click();
  const layers = page.getByRole("group", { name: "Map detail views" }).getByRole("button", { name: "Layers", exact: true });
  await layers.click();
  const category = page.getByRole("group", { name: "Layer categories" });
  await category.getByRole("button", { name: "Map details" }).click();
  for (const id of ["stations", "radar-site-labels"]) {
    const toggle = page.getByTestId(`layer-row-${id}`).getByRole("switch");
    if (await toggle.getAttribute("aria-checked") === "true") await toggle.click();
  }
  await category.getByRole("button", { name: "Weather" }).click();
  for (const id of ["watches", "warnings", "surface-plots", "storm-reports", "spotter-network"]) {
    const toggle = page.getByTestId(`layer-row-${id}`).getByRole("switch");
    if (await toggle.getAttribute("aria-checked") === "false") await toggle.click();
  }
  await page.getByRole("button", { name: "Close layers", exact: true }).click();
  await page.waitForFunction(() => {
    const ids = window.__SHARPPY_E2E__?.deckLayers();
    return ["warnings", "watches", "surface-plots-markers", "storm-reports", "spotter-network"].every((id) => ids?.includes(id));
  });
  const dialog = page.getByRole("dialog");
  for (const [longitude, latitude, content] of [
    [-96.45, 34.65, "NWS instructions"],
    [-98, 35.5, "NW 320°"],
    [-97.1, 35.2, "Issuing office"],
    [-98.5, 33.9, "Dewpoint"],
  ] as const) {
    const point = await projectPoint(page, longitude, latitude);
    if (point === null) throw new Error("Missing map projection");
    await page.mouse.move(point.x, point.y);
    await nextFrames(page);
    await expect(page.getByTestId("outlook-tooltip")).toHaveCount(0);
    await expect(page.getByTestId("report-tooltip")).toHaveCount(0);
    await expect(dialog).toHaveCount(0);
    await page.mouse.click(point.x, point.y);
    await page.mouse.move(12, 12);
    await expect(dialog).toContainText(content);
    if (content === "Dewpoint") await expect(dialog).toContainText("METAR KSPS 042100Z");
    const header = await dialog.locator("header").boundingBox();
    if (header === null) throw new Error("Missing drag handle");
    await page.mouse.move(header.x + 40, header.y + 20);
    await page.mouse.down();
    await page.mouse.move(header.x + 155, header.y + 70, { steps: 5 });
    await page.mouse.up();
    await expect.poll(async () => (await dialog.boundingBox())?.x).toBeGreaterThan(header.x + 85);
    await page.mouse.click(325, 278);
    if (content === "NWS instructions") {
      await dialog.getByRole("button", { name: "Next alert, Tornado Watch" }).click();
      await expect(dialog).toContainText("The watch includes Cleveland and McClain counties.");
      await page.mouse.click(325, 278);
      await expect(dialog).toContainText("The watch includes Cleveland and McClain counties.");
    }
    if (content === "Dewpoint") {
      const moved = await dialog.boundingBox();
      await page.mouse.down();
      await page.mouse.move(382, 301, { steps: 2 });
      await page.mouse.up();
      await nextFrames(page);
      expect(await dialog.boundingBox()).toEqual(moved);
    }
    if (content !== "NW 320°") {
      await expect(dialog).toBeVisible();
      await page.keyboard.press("Escape");
    }
    await expect(dialog).toHaveCount(0);
    // The fixture places a spotter and a storm report at the same coordinates.
    if (content === "NW 320°") {
      await layers.click();
      await page.getByTestId("layer-row-spotter-network").getByRole("switch").click();
      await page.getByRole("button", { name: "Close layers", exact: true }).click();
      await page.waitForFunction(() => !window.__SHARPPY_E2E__?.deckLayers().includes("spotter-network"));
    }
  }
});
