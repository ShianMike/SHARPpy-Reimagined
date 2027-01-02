import fixture from "@contracts/public/map/alerts.json";
import { describe, expect, it } from "vitest";
import { parseWeatherAlerts } from "./weatherAlerts";

it("accepts the shared warning/watch contract without aliasing its geometry", () => {
  const result = parseWeatherAlerts(fixture);
  expect(result.alerts.map((alert) => alert.kind)).toEqual(["warning", "watch"]);
  expect(result.alerts[0]?.polygons).toEqual(fixture.alerts[0]?.polygons);
  expect(result.alerts[0]?.polygons).not.toBe(fixture.alerts[0]?.polygons);
});

it("accepts nationwide zone geometry and enforces the combined warning and watch budget", () => {
  const input = structuredClone(fixture);
  const warning = input.alerts[0];
  const watch = input.alerts[1];
  if (!warning || !watch) throw new Error("missing alert fixtures");
  const point = [-97.123456, 35.123456];
  watch.polygons = [[new Array<number[]>(556_178).fill(point)]];
  expect(parseWeatherAlerts(input).alerts[1]?.polygons[0]?.[0]).toHaveLength(556_178);
  warning.polygons = [[new Array<number[]>(443_823).fill(point)]];
  expect(() => parseWeatherAlerts(input)).toThrow("alerts[1].polygons[0][0]: invalid or excessive alert boundary");
});

it("copies alert coordinates and preserves error paths for invalid components and bounds", () => {
  const input = structuredClone(fixture);
  const point = input.alerts[0]?.polygons[0]?.[0]?.[1];
  if (point === undefined) throw new Error("missing alert vertex");
  point[0] = 180;
  point[1] = -90;
  const parsed = parseWeatherAlerts(input);
  point[0] = 181;
  expect(parsed.alerts[0]?.polygons[0]?.[0]?.[1]).toEqual([180, -90]);
  expect(() => parseWeatherAlerts(input)).toThrow("alerts[0].polygons[0][0][1]: invalid alert coordinate");
  point[1] = Infinity;
  expect(() => parseWeatherAlerts(input)).toThrow("alerts[0].polygons[0][0][1][1]: expected a finite number");
});

describe("rejects incomplete, unsafe or misleading alert records", () => {
  for (const change of ["kind", "colour", "url", "coordinate", "open-ring", "empty", "expired", "duplicate", "extra"] as const) {
    it(change, () => {
      const input = structuredClone(fixture);
      const alert = input.alerts[0];
      if (alert === undefined) throw new Error("missing fixture");
      if (change === "kind") alert.kind = "advisory";
      if (change === "colour") alert.colour = "red";
      if (change === "url") alert.sourceUrl = "https://api.weather.gov.evil.example";
      if (change === "coordinate") alert.polygons = [[[[181, 0], [0, 1], [1, 1], [181, 0]]]];
      if (change === "open-ring") alert.polygons = [[[[0, 0], [0, 1], [1, 1], [1, 0]]]];
      if (change === "empty") alert.polygons = [];
      if (change === "expired") alert.expires = input.fetchedAt;
      if (change === "duplicate") input.alerts.push(structuredClone(alert));
      if (change === "extra") Object.assign(alert, { unknown: true });
      expect(() => parseWeatherAlerts(input)).toThrow();
    });
  }
});
