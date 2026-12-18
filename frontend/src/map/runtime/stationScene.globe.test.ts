import { ScatterplotLayer } from "@deck.gl/layers";
import type { Map as MapLibreMap } from "maplibre-gl";
import { expect, it } from "vitest";
import { projectMapPoint } from "../labels/surfacePlotLayout";
import { withGlobeHorizon } from "../layers/SurfacePlotLayer";

it("rejects far-side points that round-trip to another location on a globe projection", () => {
  const map = {
    project: ([lon]: [number, number]) => lon > 0 ? { x: 250, y: 200 } : { x: 100, y: 120 },
    unproject: ({ x }: { x: number; y: number }) => x === 250 ? { lng: -95, lat: 35 } : { lng: -97, lat: 35 },
  } as unknown as MapLibreMap;

  expect(projectMapPoint(map, -97, 35, true)).toEqual({ x: 100, y: 120 });
  expect(projectMapPoint(map, 85, -35, true)).toBeNull();
  expect(projectMapPoint(map, 85, -35, false)).toEqual({ x: 250, y: 200 });
});

it("adds the globe horizon extension and depth overrides once per layer", () => {
  const base = new ScatterplotLayer({ id: "stations", data: [] });
  const wrapped = withGlobeHorizon(base);
  const rewrapped = withGlobeHorizon(wrapped);

  expect(wrapped.props.extensions).toHaveLength(1);
  expect(wrapped.props.parameters).toEqual({ cullMode: "none", depthCompare: "always", depthWriteEnabled: false });
  expect(rewrapped.props.extensions).toHaveLength(1);
});
