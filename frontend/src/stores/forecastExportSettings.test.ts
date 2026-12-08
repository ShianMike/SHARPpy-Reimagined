import { describe, expect, it } from "vitest";
import {
  DEFAULT_FORECAST_EXPORT_SETTINGS,
  parseForecastExportSettings,
} from "./forecastExportSettings";

describe("forecast export settings", () => {
  it("defaults to animation mode", () => {
    expect(DEFAULT_FORECAST_EXPORT_SETTINGS.mode).toBe("animation");
  });

  it("restores a saved image mode", () => {
    expect(parseForecastExportSettings({ mode: "image" }).mode).toBe("image");
    expect(parseForecastExportSettings({ mode: "animation" }).mode).toBe("animation");
  });

  it("falls back to animation mode for missing or unknown values", () => {
    expect(parseForecastExportSettings({}).mode).toBe("animation");
    expect(parseForecastExportSettings({ mode: "presentation" }).mode).toBe("animation");
    expect(parseForecastExportSettings(null).mode).toBe("animation");
  });

  it("keeps scope, width and delay behavior unchanged", () => {
    const restored = parseForecastExportSettings({ scope: "layout", width: 2560, delay: 500 });
    expect(restored).toEqual({ scope: "layout", width: 2560, delay: 500, mode: "animation" });
    expect(parseForecastExportSettings({ width: 9999 }).width).toBe(1920);
    expect(parseForecastExportSettings({ delay: 123 }).delay).toBe(750);
  });
});
