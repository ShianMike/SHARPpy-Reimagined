// Helpers over the app's User Timing marks and the fixture-only test hooks
// (window.__SHARPPY_E2E__, DESIGN-frontend F4).
import type { Page } from "@playwright/test";
interface ProjectedPoint {
  x: number;
  y: number;
}

interface E2eHooks {
  basemapFeatureCounts: () => Record<string, number>;
  deckLayers: () => string[];
  projectPoint: (longitude: number, latitude: number) => ProjectedPoint | null;
}

declare global {
  interface Window {
    __SHARPPY_E2E__?: E2eHooks;
  }
}

/** Waits for a User Timing mark; the map marks come from the lazy map chunk. */
export async function waitForMark(page: Page, name: string, timeout = 30_000): Promise<void> {
  await page.waitForFunction((mark) => performance.getEntriesByName(mark, "mark").length > 0, name, { timeout });
}

/** Waits until the fixture build has installed its hooks. */
async function waitForHooks(page: Page): Promise<void> {
  await page.waitForFunction(() => window.__SHARPPY_E2E__ !== undefined);
}

export async function projectPoint(page: Page, longitude: number, latitude: number): Promise<ProjectedPoint | null> {
  await waitForHooks(page);
  return page.evaluate(([lon, lat]) => window.__SHARPPY_E2E__?.projectPoint(lon, lat) ?? null, [longitude, latitude] as const);
}
/** The app with getContext("webgl2") returning null, as on a device without WebGL2. */
export async function stubNoWebgl2(page: Page): Promise<void> {
  await page.addInitScript(() => {
    type GetContext = (this: HTMLCanvasElement, id: string, options?: unknown) => RenderingContext | null;
    // eslint-disable-next-line @typescript-eslint/unbound-method -- called below with .call(this)
    const original = HTMLCanvasElement.prototype.getContext as GetContext;
    const patched: GetContext = function getContext(id, options) {
      return id === "webgl2" ? null : original.call(this, id, options);
    };
    HTMLCanvasElement.prototype.getContext = patched as typeof HTMLCanvasElement.prototype.getContext;
  });
}

/** Stations and all four basemap sources drawn: the state a map screenshot should show. */
export async function waitForMapDrawn(page: Page): Promise<void> {
  // Playwright's clock returns no User Timing entries; inspect the rendered map instead.
  await page.waitForFunction(() => {
    const hooks = window.__SHARPPY_E2E__;
    const counts = Object.values(hooks?.basemapFeatureCounts() ?? {});
    return hooks?.deckLayers().includes("stations") && counts.length === 4 && counts.every((count) => count > 0);
  });
  await nextFrames(page);
}

/** Resolves after two animation frames, so a store change has been drawn. */
export async function nextFrames(page: Page): Promise<void> {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        requestAnimationFrame(() => {
          requestAnimationFrame(() => {
            resolve();
          });
        });
      }),
  );
}
