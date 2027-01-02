import type { Locator, Page } from "@playwright/test";
import { nextFrames, waitForMapDrawn } from "./support/app";
import { expect, test } from "./support/test";

function workspace(page: Page, name: string): Locator {
  return page.getByRole("navigation", { name: "Workspaces" }).getByRole("button", { name, exact: true });
}

async function bounds(locator: Locator) {
  await expect(locator).toBeInViewport({ ratio: 1 });
  const box = await locator.boundingBox();
  if (!box) throw new Error(`Missing bounds for ${locator.toString()}`);
  return { ...box, right: box.x + box.width, bottom: box.y + box.height };
}

async function fitsWidth(locator: Locator): Promise<void> {
  await expect(locator).toBeVisible();
  await expect.poll(() => locator.evaluate((node) => node.scrollWidth - node.clientWidth),
    { message: `Horizontal overflow in ${locator.toString()}` }).toBeLessThanOrEqual(1);
}

async function separateControls(controls: Locator): Promise<void> {
  expect(await controls.count(), controls.toString()).toBeGreaterThan(1);
  const overlaps = await controls.evaluateAll((nodes) => {
    const boxes = nodes.map((node) => node.getBoundingClientRect());
    const names = nodes.map((node) => node.getAttribute("aria-label") ?? node.textContent.trim());
    return boxes.flatMap((a, i) => boxes.flatMap((b, j) =>
      i < j && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1
        && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1 ? [[names[i], names[j]]] : []));
  });
  expect(overlaps, "Overlapping controls").toEqual([]);
}

async function checkAppearance(appearance: Locator): Promise<void> {
  await fitsWidth(appearance);
  await separateControls(appearance.getByRole("radio"));
  const captions = appearance.locator("label > strong");
  await expect(captions).toHaveCount(6);
  const unreadable = await captions.evaluateAll((nodes) => nodes.filter((node) => {
    const text = node.getBoundingClientRect();
    const label = node.closest("label")?.getBoundingClientRect();
    return !label || !text.height || parseFloat(getComputedStyle(node).fontSize) < 10
      || text.left < label.left - 1 || text.right > label.right + 1 || node.scrollWidth > node.clientWidth + 1;
  }).map((node) => node.textContent.trim()));
  expect(unreadable, "Clipped or undersized appearance labels").toEqual([]);
}

async function openMap(page: Page): Promise<void> {
  await workspace(page, "Model Viewer").tap();
  await waitForMapDrawn(page);
  await expect(page.getByRole("button", { name: "Choose parameter" })).toBeEnabled();
  await expect(page.getByTestId("parameter-scale")).toBeVisible();
  await nextFrames(page);
}

async function checkMap(page: Page, portrait: boolean): Promise<void> {
  const nav = page.getByRole("navigation", { name: "Workspaces" });
  const toolbar = page.getByTestId("toolbar");
  const timeline = page.getByTestId("timeline");
  const [map, top, left, right, bottom, rail] = await Promise.all([
    bounds(page.getByTestId("map")), bounds(toolbar), bounds(page.getByRole("toolbar", { name: "Map", exact: true })),
    bounds(page.getByTestId("parameter-scale")), bounds(timeline), bounds(nav),
  ]);
  const inset = map.right - right.right;
  expect(inset).toBeGreaterThan(0);
  expect(Math.abs(rail.x - map.x - inset)).toBeLessThanOrEqual(1);
  expect(Math.abs(left.x - top.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(bottom.x - top.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(top.right - right.right)).toBeLessThanOrEqual(1);
  expect(Math.abs(bottom.right - right.right)).toBeLessThanOrEqual(1);
  expect(top.bottom).toBeLessThan(Math.min(left.y, right.y));
  expect(Math.max(left.bottom, right.bottom)).toBeLessThan(bottom.y);
  expect(left.right).toBeLessThan(right.x);
  if (portrait) {
    expect(bottom.bottom).toBeLessThan(rail.y);
    await expect(nav.locator("button > svg:visible")).toHaveCount(6);
    await expect(nav.getByRole("button")).toHaveText(Array<string>(6).fill(""), { useInnerText: true });
  } else {
    expect(rail.right).toBeLessThan(top.x);
  }
  await separateControls(nav.getByRole("button"));
  await separateControls(toolbar.getByRole("button"));
  await separateControls(timeline.getByRole("button").or(timeline.getByRole("slider")));
  await fitsWidth(timeline);
  const valid = timeline.getByRole("status", { name: "Valid time" });
  await expect(valid).toHaveAttribute("aria-busy", "false");
  const stamp = await bounds(valid.locator("strong"));
  const slider = await bounds(timeline.getByRole("slider", { name: "Forecast hour" }));
  expect(stamp.bottom).toBeLessThanOrEqual(slider.y + 1);
  expect(stamp.x).toBeGreaterThanOrEqual(slider.x - 1);
  expect(stamp.right).toBeLessThanOrEqual(slider.right + 1);
}

async function checkPopup(page: Page, triggerName: string, title: string, closeName: string,
  exercise: (dialog: Locator) => Promise<void>): Promise<void> {
  await test.step(title, async () => {
    const trigger = page.getByRole("button", { name: triggerName, exact: true });
    await expect(trigger).toBeInViewport({ ratio: 1 });
    await trigger.tap();
    const dialog = page.getByRole("dialog", { name: title, exact: true });
    const close = dialog.getByRole("button", { name: closeName, exact: true });
    await expect(dialog).toBeInViewport({ ratio: 1 });
    await expect(close).toBeInViewport({ ratio: 1 });
    await fitsWidth(dialog);
    await exercise(dialog);
    await nextFrames(page);
    await fitsWidth(dialog);
    // Check before tap() can scroll the close button back into view.
    const heading = await bounds(dialog.getByRole("heading", { name: title, exact: true }).first());
    const dismiss = await bounds(close);
    expect(heading.right).toBeLessThanOrEqual(dismiss.x + 1);
    await close.tap();
    await expect(dialog).toBeHidden();
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
  });
}

async function checkPickers(page: Page): Promise<void> {
  await checkPopup(page, "Layers", "Layers", "Close layers", async (dialog) => {
    const categories = dialog.getByRole("group", { name: "Layer categories" });
    await categories.getByRole("button", { name: "Map details" }).tap();
    await expect(dialog.getByTestId("layer-row-stations")).toBeVisible();
    await fitsWidth(dialog.getByTestId("layer-panel"));
    await separateControls(categories.getByRole("button"));
  });
  await checkPopup(page, "Choose model", "Forecast Model", "Close forecast setup", async (dialog) => {
    await dialog.getByRole("searchbox", { name: "Search models" }).fill("HRRR");
    await expect(dialog.getByRole("button", { name: /^Choose HRRR/u }).first()).toBeInViewport();
  });
  await checkPopup(page, "Choose run", "Model Run", "Close forecast setup", async (dialog) => {
    await dialog.getByRole("button", { name: "Run date · UTC" }).tap();
    await expect(dialog.getByRole("grid")).toBeVisible();
    await fitsWidth(dialog.getByRole("grid"));
  });
  await checkPopup(page, "Choose forecast hour", "Forecast Hour", "Close forecast setup", async (dialog) => {
    const last = dialog.getByRole("button", { name: /^Select forecast hour /u }).last();
    await last.scrollIntoViewIfNeeded();
    await expect(last).toBeInViewport({ ratio: 1 });
  });
  await checkPopup(page, "Choose parameter", "Parameters", "Close parameter selector", async (dialog) => {
    const results = dialog.getByRole("region", { name: "Parameter results" });
    await results.getByRole("button").last().scrollIntoViewIfNeeded();
    await expect(results.getByRole("button").last()).toBeInViewport();
    await fitsWidth(results);
  });
  const layer = page.getByRole("button", { name: "Model layer", exact: true });
  if (await layer.getAttribute("aria-pressed") === "false") await layer.tap();
  await checkPopup(page, "Export Forecast", "Export Forecast", "Close export screen", async (dialog) => {
    await dialog.getByRole("button", { name: "Animation", exact: true }).tap();
    await dialog.getByRole("button", { name: "Clear", exact: true }).tap();
    const hours = dialog.getByRole("checkbox", { name: /^Export forecast hour /u });
    await hours.first().tap();
    await hours.last().tap();
    await expect(dialog.getByRole("checkbox", { checked: true })).toHaveCount(2);
    const create = dialog.getByRole("button", { name: "Create GIF" });
    await expect(create).toBeEnabled();
    await expect(create).toBeInViewport({ ratio: 1 });
    await fitsWidth(dialog.getByRole("group", { name: "Hours to export" }));
    await separateControls(dialog.getByRole("group", { name: "Export actions" }).getByRole("button"));
  });
}

for (const viewport of [{ width: 320, height: 568 }, { width: 568, height: 320 }]) {
  const portrait = viewport.width < viewport.height;
  test.describe(`mobile ${String(viewport.width)}×${String(viewport.height)}`, () => {
    test.use({ viewport, hasTouch: true, isMobile: true, reducedMotion: "reduce" });

    test("fits the map and advances the timeline on first launch without resizing", async ({ page }) => {
      await page.goto("/");
      await openMap(page);
      await checkMap(page, portrait);
      const slider = page.getByRole("slider", { name: "Forecast hour" });
      const initial = await slider.inputValue();
      await page.getByRole("button", { name: "Next frame", exact: true }).tap();
      await expect(slider).not.toHaveValue(initial);
    });

    for (const [key, limit] of [["Home", "min"], ["End", "max"]] as const) {
      test(`keeps Settings and map popups reachable at the ${limit}imum UI scale`, async ({ page }) => {
        await page.goto("/");
        await workspace(page, "Settings").tap();
        const settings = page.getByTestId("settings-view");
        const appearance = settings.getByRole("region", { name: "Appearance" });
        const scale = appearance.getByRole("slider", { name: "UI scale" });
        const edge = await scale.evaluate((input: HTMLInputElement, attr) => input[attr], limit);
        await scale.press(key);
        await expect(scale).toHaveValue(edge);
        await expect(page.locator("html")).toHaveCSS("--ui-scale", `${edge}%`);
        await nextFrames(page);
        await fitsWidth(settings);
        const sections = settings.getByRole("button", { name: "Sections" });
        expect((await bounds(sections)).bottom).toBeLessThanOrEqual((await bounds(appearance)).y);
        const palettes = appearance.getByRole("group", { name: "Sounding display" });
        const palette = palettes.getByRole("radio", { name: "Sounding Protanopia" });
        await palette.tap();
        await expect(palette).toBeChecked();
        await checkAppearance(appearance);
        await fitsWidth(palettes);
        await sections.tap();
        const menu = settings.getByRole("navigation", { name: "Settings sections" });
        await fitsWidth(menu);
        await separateControls(menu.getByRole("button"));
        await menu.getByRole("button", { name: "Updates", exact: true }).tap();
        await expect(sections).toHaveAttribute("aria-expanded", "false");
        const highlights = settings.getByRole("button", { name: "View highlights" });
        await highlights.tap({ trial: true });
        await expect(highlights).toBeInViewport({ ratio: 1 });
        await openMap(page);
        await checkMap(page, portrait);
        await checkPickers(page);
      });
    }
  });
}
