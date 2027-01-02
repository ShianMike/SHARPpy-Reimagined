import { join } from "node:path";
import type { Locator } from "@playwright/test";
import { nextFrames, projectPoint, stubNoWebgl2, waitForMapDrawn, waitForMark } from "./support/app";
import { expect, test } from "./support/test";
import { turnOn } from "./support/ui";

async function expectRenderedImage(image: Locator): Promise<void> {
  await expect(image).toBeVisible();
  await expect.poll(() => image.evaluate((element: HTMLImageElement) => element.naturalWidth)).toBeGreaterThan(0);
}

test("keeps settings keyboard accessible across desktop and compact layouts", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  const settings = page.getByTestId("settings-view");
  const appearance = settings.getByRole("region", { name: "Appearance" });
  const theme = appearance.getByRole("group", { name: "Workspace theme" });
  const charts = appearance.getByRole("group", { name: "Sounding display" });
  await theme.getByRole("radio", { name: /^System/u }).press("ArrowRight");
  await expect(theme.getByRole("radio", { name: /^Light/u })).toBeChecked();
  await page.keyboard.press("Tab");
  const classic = charts.getByRole("button", { name: "Classic", exact: true });
  const beta = charts.getByRole("button", { name: "Beta", exact: true });
  await expect(classic).toBeFocused();
  await expect(classic).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Tab");
  await expect(beta).toBeFocused();
  await page.keyboard.press("Space");
  await expect(beta).toHaveAttribute("aria-pressed", "true");
  await expect(classic).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("Tab");
  await expect(charts.getByRole("radio", { name: "Sounding Dark" })).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(charts.getByRole("radio", { name: "Sounding Protanopia" })).toBeChecked();
  await expect(theme.getByRole("radio", { name: /^Light/u })).toBeChecked();
  expect(await appearance.evaluate((node) => node.scrollHeight <= node.clientHeight)).toBe(true);

  await page.setViewportSize({ width: 360, height: 640 });
  expect(await appearance.evaluate((node) => node.scrollWidth <= node.clientWidth && node.scrollHeight <= node.clientHeight)).toBe(true);
  const sections = settings.getByRole("button", { name: "Sections" });
  await sections.click();
  await settings.getByRole("button", { name: "Updates", exact: true }).click();
  await expect(sections).toBeFocused();
  const trigger = settings.getByRole("button", { name: "View highlights" });
  await trigger.click();
  const notes = page.getByRole("dialog", { name: /^What’s New in/u });
  const topics = notes.locator("summary");
  await topics.first().press("Enter");
  await expect(notes.locator("details[open] p")).toBeVisible();
  await topics.last().press("Space");
  await expect(notes.locator("details[open]")).toHaveCount(1);
  await expect(notes.locator("details").last().locator("p")).toBeInViewport({ ratio: 1 });
  expect(await notes.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();
});

test("keeps the forecast slider steady while dragging into a new day and loading its frame", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Open Model Viewer" }).click();
  await waitForMapDrawn(page);
  const layer = page.getByRole("button", { name: "Model layer", exact: true });
  if (await layer.getAttribute("aria-pressed") === "false") await layer.click();
  const slider = page.getByRole("slider", { name: "Forecast hour" });
  const time = page.getByRole("status", { name: "Valid time" });
  await expect(slider).toHaveAttribute("aria-valuetext", /F000.*Sun/u);
  await expect(time).toHaveAttribute("aria-busy", "false");
  const track = await slider.boundingBox();
  if (track === null) throw new Error("Missing forecast slider");
  const y = track.y + track.height / 2;
  await page.mouse.move(track.x + 2, y);
  await page.mouse.down();
  await page.mouse.move(track.x + track.width - 2, y);
  await expect(time).toHaveAttribute("aria-busy", "true");
  expect(await slider.boundingBox()).toEqual(track);
  await page.mouse.up();
  await expect(slider).toHaveAttribute("aria-valuetext", /F018.*Mon/u);
  await expect(time).toHaveAttribute("aria-busy", "false");
  expect(await slider.boundingBox()).toEqual(track);
});

test("opens the forecast map and renders a sounding at the selected point", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Workspaces" }).getByRole("button", { name: "Model Viewer" }).click();
  await waitForMapDrawn(page);
  await turnOn(page, "model-field");
  await page.getByRole("button", { name: "Close layers", exact: true }).click();

  const point = await projectPoint(page, -108, 36);
  if (point === null) throw new Error("Forecast point was outside the map");
  await page.mouse.click(point.x, point.y);
  const inspector = page.getByRole("complementary", { name: "Inspector" });
  await expect(inspector.getByTestId("point-forecast")).toContainText("F000");
  await expect(inspector.getByTestId("point-value-1")).toContainText("dBZ");
  await inspector.getByRole("button", { name: "Open HRRR sounding here" }).click();

  const latitude = page.getByRole("textbox", { name: "Latitude", exact: true });
  const longitude = page.getByRole("textbox", { name: "Longitude", exact: true });
  await expect.poll(async () => Math.abs(Number.parseFloat(await latitude.inputValue()) - 36)).toBeLessThan(0.05);
  await expect.poll(async () => Math.abs(Number.parseFloat(await longitude.inputValue()) + 108)).toBeLessThan(0.05);
  await page.getByRole("button", { name: "Open sounding", exact: true }).click();
  await expectRenderedImage(page.getByTestId("sounding-image"));
});

test("loads the last BUFKIT profile and fits it in a fractional viewport", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Workspaces" }).getByRole("button", { name: "Soundings" }).click();
  await page.getByRole("tab", { name: "File" }).click();
  await page.locator('input[type="file"]').setInputFiles(join(import.meta.dirname, "..", "..", "examples", "soundings", "hrrr_kbvo_20260625_06z.buf"));
  await page.getByTestId("open-file").click();
  const stage = page.getByTestId("sounding-stage");
  await expectRenderedImage(stage.getByTestId("sounding-image"));
  await page.getByRole("tab", { name: "Controls", exact: true }).click();

  const time = page.getByRole("combobox", { name: "Sounding time (UTC)" });
  await time.click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect(time).toHaveAttribute("value", "48");
  await expect(page.getByTestId("sounding-viewer")).toHaveAttribute("aria-description", /2026-06-27 06Z.*time 49 of 49/u);
  await expectRenderedImage(stage.getByTestId("sounding-image"));

  await page.getByRole("button", { name: "Fit sounding to view", exact: true }).click();
  await stage.evaluate((element) => {
    const image = element.querySelector("img");
    if (image === null) throw new Error("Sounding image missing");
    const height = 500.5;
    element.style.flex = "none";
    element.style.height = String(height) + "px";
    element.style.width = String((height - 24) * image.naturalWidth / image.naturalHeight + 24.25) + "px";
  });
  for (let frame = 0; frame < 10; frame++) await nextFrames(page);
  const fit = await stage.evaluate((element) => {
    const viewport = element.firstElementChild;
    const image = element.querySelector("img");
    if (viewport === null || image === null) throw new Error("Sounding viewport missing");
    const box = viewport.getBoundingClientRect();
    const drawn = image.getBoundingClientRect();
    return { width: box.width - drawn.width, height: box.height - drawn.height };
  });
  expect(fit.width).toBeGreaterThanOrEqual(24);
  expect(fit.height).toBeGreaterThanOrEqual(24);
});

test("selects a station by keyboard when WebGL2 is unavailable", async ({ page }) => {
  await stubNoWebgl2(page);
  await page.goto("/");
  await page.getByRole("navigation", { name: "Workspaces" }).getByRole("button", { name: "Model Viewer" }).click();
  await waitForMark(page, "sharppy:catalog-received");
  await expect(page.getByTestId("reduced-notice")).toBeVisible();
  const list = page.getByRole("listbox", { name: "Stations" });
  await list.focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  const selected = list.getByRole("option", { selected: true });
  await expect(selected).toHaveCount(1);
  const station = (await selected.innerText()).trim().split(/\s/u)[0];
  if (!station) throw new Error("Selected station ID missing");
  await expect(page.getByRole("complementary", { name: "Inspector" })).toContainText(station);
});
