import { useEffect, useState, type ReactNode } from "react";
import { panelLayers, panelWeather, useMapStore } from "../../stores/mapStore";
import type { RadarSiteFrame } from "../../types/map";
import { usePanelRadar, useRadarSiteFrame } from "../mapQueries";
import { radarSiteCode } from "../panelRadar";
import { radarValues } from "../pngImages";
import { radarCodeAt, type RadarValues } from "../radarValues";
import { formatValue } from "../field/colourize";
import { convertUnit, displayUnit } from "../../lib/displayUnits";
import { useUiStore } from "../../stores/uiStore";
import { useWeatherTime } from "../../features/tracking/useWeatherTime";
import { PointerValue } from "./FieldTooltip";
import { useHoverStore } from "./hoverStore";

export function RadarTooltip({ panel }: { panel: number }): ReactNode {
  const visible = useMapStore((state) => panelLayers(state, panel).radar.visible);
  const { radarScope } = useMapStore((state) => panelWeather(state, panel));
  const { site, product: radarProduct, tilt: radarTilt } = usePanelRadar(panel);
  const time = useWeatherTime();
  const query = useRadarSiteFrame(radarProduct, site, visible && radarScope === "site", time, radarTilt);
  return visible && radarScope === "site" && query.data !== undefined ? <RadarReadout panel={panel} frame={query.data} /> : null;
}

function RadarReadout({ panel, frame }: { panel: number; frame: RadarSiteFrame }): ReactNode {
  const units = useUiStore((state) => state.units);
  const pointer = useHoverStore((state) => state.pointer?.panel === panel ? state.pointer : null);
  const hovering = pointer !== null;
  const [decoded, setDecoded] = useState<{ png: Blob; samples: RadarValues | null } | null>(null);
  useEffect(() => {
    if (!hovering) return;
    let current = true;
    radarValues(frame.png).then((samples) => {
      if (current) setDecoded({ png: frame.png, samples });
    }, (error: unknown) => { console.warn("[map] radar values could not be decoded", error); });
    return () => { current = false; };
  }, [frame, hovering]);
  const samples = decoded?.png === frame.png ? decoded.samples : null;
  if (pointer === null || samples == null) return null;
  const code = radarCodeAt(samples, frame.bounds, pointer.longitude, pointer.latitude);
  const value = samples.values[code];
  const unit = displayUnit(frame.units, units, frame.palette?.display);
  const text = code === samples.folded ? "Range folded" : value == null ? "No data"
    : `${samples.lowerBounds.has(code) ? "≥ " : ""}${frame.product === "correlation-coefficient" ? value.toFixed(3) : formatValue(convertUnit(value, frame.units, unit, frame.palette?.display))}${unit === "" ? "" : ` ${unit}`}`;
  const site = radarSiteCode(frame.siteId);
  const label = frame.elevationAngle == null ? site : `${site} · ${frame.elevationAngle.toFixed(1)}°`;
  return <PointerValue pointer={pointer} label={label} text={text} radarProduct={frame.label} />;
}
