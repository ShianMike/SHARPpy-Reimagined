import type { WeatherAlertDetail, WeatherAlerts } from "../../types/weatherAlerts";
import { at, ContractError, expectArray, expectExactKeys, expectFiniteNumber, expectLonLatRing, expectObject, expectOneOf, expectString, expectTimestamp } from "./guards";

// Matches sharpmod_weather::alerts::MAX_ALERT_POINTS across both layers.
const MAX_ALERT_POINTS = 1_000_000;

export function parseWeatherAlertDetail(value: unknown, alertId: string): WeatherAlertDetail {
  const obj = expectObject(value, "");
  expectExactKeys(obj, "", ["id", "senderName", "areaDesc", "description", "instruction"]);
  if (obj.id !== alertId) throw new ContractError("id", "unexpected NWS bulletin");
  const text = (key: string): string => {
    const field = expectString(obj[key], key, { maxLength: 512 * 1024 }).trim();
    if (!field) throw new ContractError(key, "empty NWS bulletin text");
    return field;
  };
  return {
    id: alertId,
    senderName: obj.senderName === null ? null : text("senderName"),
    areaDesc: obj.areaDesc === null ? null : text("areaDesc"),
    description: text("description"),
    instruction: obj.instruction === null ? null : text("instruction"),
  };
}

function diagnoseAlertCoordinate(value: unknown, path: string): readonly [number, number] {
  const point = expectArray(value, path, expectFiniteNumber);
  const [lon, lat] = point;
  if (point.length !== 2 || lon === undefined || lat === undefined || Math.abs(lon) > 180 || Math.abs(lat) > 90) {
    throw new ContractError(path, "invalid alert coordinate");
  }
  return [lon, lat];
}

/** Matches dto/weather_alerts.rs; never accept an incomplete alert collection. */
export function parseWeatherAlerts(value: unknown, path = "", requestedTime?: string): WeatherAlerts {
  const obj = expectObject(value, path);
  expectExactKeys(obj, path, ["validTime", "fetchedAt", "alerts"]);
  const validTime = expectTimestamp(obj.validTime, at(path, "validTime"));
  if (requestedTime !== undefined && Date.parse(requestedTime) !== Date.parse(validTime)) {
    throw new ContractError(at(path, "validTime"), "unexpected NWS snapshot time");
  }
  const fetchedAt = expectTimestamp(obj.fetchedAt, at(path, "fetchedAt"));
  const fetchedMs = Date.parse(fetchedAt);
  let points = 0;
  const seen = new Set<string>();
  const alerts = expectArray(obj.alerts, at(path, "alerts"), (value, p) => {
    const item = expectObject(value, p);
    expectExactKeys(item, p, ["id", "event", "kind", "office", "issued", "expires", "colour", "sourceUrl", "polygons"]);
    const text = (key: string, maxLength: number): string => expectString(item[key], at(p, key), { minLength: 1, maxLength });
    const id = text("id", 500);
    if (seen.has(id) || seen.size >= 4000) throw new ContractError(p, "duplicate or excessive weather alerts");
    seen.add(id);
    const colour = text("colour", 7);
    if (!/^#[\da-f]{6}$/iu.test(colour)) throw new ContractError(at(p, "colour"), "expected a hex colour");
    const sourceUrl = text("sourceUrl", 1000);
    let url: URL;
    try { url = new URL(sourceUrl); } catch { throw new ContractError(at(p, "sourceUrl"), "invalid alert URL"); }
    if (url.protocol !== "https:" || url.hostname !== "api.weather.gov" || url.username !== "" || url.password !== "" || url.port !== "") throw new ContractError(at(p, "sourceUrl"), "unsupported alert URL");
    const issued = expectTimestamp(item.issued, at(p, "issued"));
    const expires = expectTimestamp(item.expires, at(p, "expires"));
    if (!(Date.parse(issued) <= fetchedMs && fetchedMs < Date.parse(expires))) throw new ContractError(p, "alert must be active when fetched");
    const polygonsPath = at(p, "polygons");
    const polygonsRaw = item.polygons;
    if (!Array.isArray(polygonsRaw)) {
      expectArray(polygonsRaw, polygonsPath, () => null);
      throw new ContractError(polygonsPath, "an alert needs polygons");
    }
    const polygons = new Array<(readonly [number, number])[][]>(polygonsRaw.length);
    for (let pi = 0; pi < polygonsRaw.length; pi += 1) {
      const polyRaw: unknown = polygonsRaw[pi];
      if (!Array.isArray(polyRaw)) {
        expectArray(polyRaw, at(polygonsPath, pi), () => null);
        throw new ContractError(at(polygonsPath, pi), "empty alert polygon");
      }
      if (polyRaw.length === 0) throw new ContractError(at(polygonsPath, pi), "empty alert polygon");
      const polygon = new Array<(readonly [number, number])[]>(polyRaw.length);
      for (let ri = 0; ri < polyRaw.length; ri += 1) {
        const ringRaw: unknown = polyRaw[ri];
        if (!Array.isArray(ringRaw)) {
          expectLonLatRing(ringRaw, at(at(polygonsPath, pi), ri), diagnoseAlertCoordinate);
          throw new ContractError(at(at(polygonsPath, pi), ri), "expected an array");
        }
        const ringLen = ringRaw.length;
        if (ringLen > MAX_ALERT_POINTS - points) {
          throw new ContractError(at(at(polygonsPath, pi), ri), "invalid or excessive alert boundary");
        }
        const ring = new Array<readonly [number, number]>(ringLen);
        for (let vi = 0; vi < ringLen; vi += 1) {
          const point: unknown = ringRaw[vi];
          if (Array.isArray(point) && point.length === 2) {
            const lon: unknown = point[0];
            const lat: unknown = point[1];
            if (typeof lon === "number" && lon >= -180 && lon <= 180 &&
                typeof lat === "number" && lat >= -90 && lat <= 90) {
              ring[vi] = [lon, lat];
              continue;
            }
          }
          ring[vi] = diagnoseAlertCoordinate(point, at(at(at(polygonsPath, pi), ri), vi));
        }
        points += ringLen;
        const first = ring[0];
        const last = ring[ringLen - 1];
        if (ringLen < 4 || first?.[0] !== last?.[0] || first?.[1] !== last?.[1]) {
          throw new ContractError(at(at(polygonsPath, pi), ri), "invalid or excessive alert boundary");
        }
        polygon[ri] = ring;
      }
      polygons[pi] = polygon;
    }
    if (polygons.length === 0) throw new ContractError(p, "an alert needs polygons");
    return { id, event: text("event", 120), kind: expectOneOf(item.kind, at(p, "kind"), ["warning", "watch"]), office: text("office", 20), issued, expires, colour, sourceUrl, polygons };
  });
  return { validTime, fetchedAt, alerts };
}
