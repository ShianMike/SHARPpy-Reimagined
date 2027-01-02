import { describe, expect, it } from "vitest";
import tokensCss from "../styles/tokens.css?raw";
import { cssTokenReader, rootDeclarations } from "../test/cssTokens";
import {
  TokenError,
  parseColour,
  parseDurationMs,
  parseLength,
  readCameraDurationMs,
  readCanvasTokens,
  type TokenReader,
} from "./canvasTokens";

const shipped = cssTokenReader(tokensCss);

function withOverride(token: string, value: string): TokenReader {
  return (name) => (name === token ? value : shipped(name));
}

function expectTokenError(run: () => unknown, token: string): void {
  let caught: unknown;
  try {
    run();
  } catch (error) {
    caught = error;
  }
  expect(caught).toBeInstanceOf(TokenError);
  expect((caught as TokenError).token).toBe(token);
  expect((caught as TokenError).message).toContain(token);
}

describe("readCanvasTokens over the shipped tokens.css", () => {
  const tokens = readCanvasTokens(shipped);

  it("parses every shipped map canvas token", () => {
    // Box-handle borders are CSS controls, rather than numeric canvas inputs.
    const declared = [...rootDeclarations(tokensCss).keys()].filter((name) => name.startsWith("--map-") && name !== "--map-box-handle-border");
    expect(declared.length).toBe(
      Object.keys(tokens.colours).length + Object.keys(tokens.lengths).length,
    );
    expect(tokens.colours.radarLabelSelectedEdge).toEqual(parseColour(shipped("--success"), "--success"));
    expect(tokens.colours.radarLabelUnavailableEdge).toEqual(parseColour(shipped("--danger"), "--danger"));
    expect(tokens.colours.background).toEqual([10, 10, 9, 255]);
    expect(tokens.colours.stationUnknown).toEqual([156, 151, 141, 255]);
    expect(tokens.colours.selectedHalo).toEqual([255, 208, 0, 71]);
    expect(tokens.colours.labelHalo).toEqual([0, 0, 0, 255]);
    // --map-lakes is var(--map-coastline).
    expect(tokens.colours.lakes).toEqual(tokens.colours.coastline);
    expect(tokens.colours.coastline).toEqual([174, 168, 156, 255]);
    expect(tokens.lengths).toEqual({
      statesWidth: 1,
      countriesWidth: 1.2,
      lakesWidth: 1.1,
      coastlineWidth: 2.4,
      stationRadius: 3.5,
      stationEdge: 1,
      radarLabelHighlightWidth: 2,
      selectedRadius: 6,
      selectedHaloRadius: 12,
      labelSize: 15,
      labelHaloWidth: 2,
      labelOffset: 12,
      pickingRadius: 6,
      domainWidth: 1.5,
      outlookWidth: 1.5,
      hatchWidth: 1,
      outlookLabelSize: 14,
      placeLabelSize: 12,
    });
    expect(tokens.colours.domain).toEqual([111, 168, 220, 255]);
    expect(tokens.colours.placeText).toEqual([212, 216, 213, 255]);
    // MSLP overlays: subtle isobars, the dashed 1000-500 mb thickness split at 540 dam, and the H/L centers.
    expect(tokens.colours.isobar).toEqual([236, 240, 244, 179]);
    expect(tokens.colours.isobarHalo).toEqual([12, 17, 22, 184]);
    expect(tokens.colours.isobarLabel).toEqual([244, 246, 248, 255]);
    expect(tokens.colours.isobarLabelHalo).toEqual([12, 17, 22, 255]);
    expect(tokens.colours.thicknessCold).toEqual([56, 189, 248, 255]);
    expect(tokens.colours.thicknessWarm).toEqual([239, 68, 68, 255]);
    expect(tokens.colours.centerHigh).toEqual([56, 189, 248, 255]);
    expect(tokens.colours.centerLow).toEqual([248, 113, 113, 255]);
  });

  it("uses dark pressure strokes and numbers with pale halos in the light theme", () => {
    const light = cssTokenReader(tokensCss.replace(':root[data-theme="light"]', ":root"));
    expect(readCanvasTokens(light).colours).toMatchObject({
      isobar: [28, 34, 40, 179],
      isobarHalo: [250, 250, 250, 184],
      isobarLabel: [28, 34, 40, 255],
      isobarLabelHalo: [250, 250, 250, 255],
    });
  });

  it("scales the shell independently of map geometry", () => {
    const large = readCanvasTokens(cssTokenReader(tokensCss, 20));
    expect(large.layout).toMatchObject({ toolbarHeight: 70, chromeGap: 10, inspectorWidth: 425 });
    expect(large.lengths).toEqual(tokens.lengths);
  });

  it("parses the interface layout at 80% scale", () => {
    expect(tokens.layout.toolbarHeight).toBeCloseTo(44.8);
    expect(tokens.layout.railWidth).toBeCloseTo(185.6);
    expect(tokens.layout.timelineHeight).toBeCloseTo(46.4);
    expect(tokens.layout).toMatchObject({ inspectorWidth: 272, layerPanelWidth: 272, chromeGap: 6.4 });
  });

  it("uses the fast motion token for incremental basemap labels and respects reduced motion", () => {
    expect(tokens.labelFadeMs).toBe(120);
    expect(readCanvasTokens(withOverride("--motion-fast", "0ms")).labelFadeMs).toBe(0);
  });

  it("reads --motion-camera as 600 ms through both readers", () => {
    expect(tokens.cameraDurationMs).toBe(600);
    expect(readCameraDurationMs(shipped)).toBe(600);
    expect(readCameraDurationMs(withOverride("--motion-camera", "0ms"))).toBe(0);
  });

  it("does not read profile blocks or @media overrides as :root values", () => {
    const declarations = rootDeclarations(tokensCss);
    expect(declarations.has("--glass-fill")).toBe(false);
    expect(declarations.has("--glass-lens-fill")).toBe(false);
    expect(declarations.get("--map-radar-label-selected-edge")).toBe("var(--success)");
    expect(declarations.get("--map-radar-label-unavailable-edge")).toBe("var(--danger)");
    expect(declarations.get("--map-radar-label-highlight-width")).toBe("2px");
    expect(declarations.get("--motion-fast")).toBe("120ms");
    expect(declarations.get("--z-notice")).toBe("15");
  });
});

describe("canvas token parsers", () => {
  it("parses hex and functional colours", () => {
    expect(parseColour("#fff", "--t")).toEqual([255, 255, 255, 255]);
    expect(parseColour("#11223344", "--t")).toEqual([17, 34, 51, 68]);
    expect(parseColour("rgb(255 208 0 / 0.28)", "--t")).toEqual([255, 208, 0, 71]);
    expect(parseColour("rgb(1, 2, 3)", "--t")).toEqual([1, 2, 3, 255]);
    expect(parseColour("rgba(1, 2, 3, 0.5)", "--t")).toEqual([1, 2, 3, 128]);
    expect(parseColour("rgb(1 2 3 / 50%)", "--t")).toEqual([1, 2, 3, 128]);
    // The minified form of --map-selected-halo in the production CSS.
    expect(parseColour("#ffd00047", "--t")).toEqual([255, 208, 0, 71]);
  });

  it("rejects non-colour strings", () => {
    for (const value of ["red-ish", "12 px", "", "#12", "rgb(1 2)", "rgb(300 0 0)"]) {
      expectTokenError(() => parseColour(value, "--map-states"), "--map-states");
    }
  });

  it("parses and rejects lengths", () => {
    expect(parseLength("3.5px", "--t")).toBe(3.5);
    for (const value of ["12 px", "red-ish", "", "12", "-1px"]) {
      expectTokenError(() => parseLength(value, "--map-station-radius"), "--map-station-radius");
    }
  });

  it("parses and rejects durations", () => {
    expect(parseDurationMs("0ms", "--t")).toBe(0);
    expect(parseDurationMs("600ms", "--t")).toBe(600);
    // The minified forms the production CSS ships.
    expect(parseDurationMs(".6s", "--t")).toBe(600);
    expect(parseDurationMs("0s", "--t")).toBe(0);
    for (const value of ["fast", "600", "-5ms", "", "6 ms", "600px"]) {
      expectTokenError(() => parseDurationMs(value, "--motion-camera"), "--motion-camera");
    }
  });

  it("throws TokenError naming a missing or malformed token", () => {
    expectTokenError(() => readCanvasTokens(withOverride("--map-coastline", "")), "--map-coastline");
    expectTokenError(() => readCanvasTokens(withOverride("--map-states", "red-ish")), "--map-states");
    expectTokenError(() => readCanvasTokens(withOverride("--rail-w", "12 px")), "--rail-w");
    expectTokenError(() => readCameraDurationMs(withOverride("--motion-camera", "fast")), "--motion-camera");
    expectTokenError(() => readCameraDurationMs(withOverride("--motion-camera", "600")), "--motion-camera");
    expectTokenError(() => readCameraDurationMs(withOverride("--motion-camera", "-5ms")), "--motion-camera");
    expectTokenError(() => readCameraDurationMs(() => ""), "--motion-camera");
  });
});
