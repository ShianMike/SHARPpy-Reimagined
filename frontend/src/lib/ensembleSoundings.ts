import type { ForecastModel } from "../types/soundings";

const MEMBER = /-member-(\d{2})$/u;

/** Keep model and product variants aligned when the displayed field changes. */
export function ensembleMemberKey(base: string, selected: string | null | undefined): string {
  const member = selected?.match(MEMBER);
  const suffix = member?.[0];
  // HGEFS has a published mean. Each component has its own control
  // (GEFS 00 or AIGEFS 00) and its own point-profile provider.
  if (base === "hgefs" && member !== undefined && member !== null) {
    const id = Number(member[1]);
    if (id <= 30) return `gefs${member[0]}`;
    if (id <= 61) return `aigefs-member-${String(id - 31).padStart(2, "0")}`;
  }
  // A bare GEFS source means control for CLI and saved profiles. Unqualified
  // map products show the mean and need their own sounding source.
  return base === "gefs" && suffix === undefined ? "gefs-mean" : base + (suffix ?? "");
}
export const withoutEnsembleMember = (key: string): string => key === "gefs-mean" ? "gefs" : key.replace(MEMBER, "");

// GEFS keeps the native identifiers used by the ensemble analysis catalog.
export function hasPointMembers(model: ForecastModel): boolean {
  const member = model.key === "gefs" ? /^(?:c00|p(?:0[1-9]|[12]\d|30))$/u : /^\d{2}$/u;
  return model.soundingsAvailable && model.members.length > 0 && model.members.every((id) => member.test(id));
}

export function memberOptions(model: ForecastModel): { value: string; label: string }[] {
  if (!hasPointMembers(model)) return [];
  if (model.key === "naefs") {
    return [
      { value: model.key, label: "Raw mean" },
      ...model.members.map((id) => ({
        value: `naefs-member-${id}`,
        label: Number(id) <= 30 ? `GEFS ${id}` : `GEPS ${String(Number(id) - 30).padStart(2, "0")}`,
      })),
    ];
  }
  const options = model.members.map((native) => {
    const id = model.key === "gefs" ? native.slice(1) : native;
    return {
      value: `${model.key}-member-${id}`,
      label: id === "00" ? "Control" : model.key.startsWith("mogreps-") ? `Run member ${String(Number(id))}` : `Member ${id}`,
    };
  });
  if (model.key === "gefs" || model.key === "reps" || model.key === "aigefs") {
    options.unshift({ value: ensembleMemberKey(model.key, null), label: "Mean" });
  }
  return options;
}

/** Explain the data behind a point profile before any download. */
export function ensembleProfileNote(key: string, cycle: number, hour: number): string | null {
  switch (key) {
    case "gefs":
      return "Control and members use 31 pressure levels to 1 hPa. The mean uses 10 levels to 10 hPa and excludes the control.";
    case "pearp":
      return "Météo-France GLOB025 to 200 hPa. Each member sounding downloads about 100–160 MB.";
    case "naefs":
      return "Raw forecasts from 30 GEFS and 20 GEPS members. Maps show bias-corrected fields where available.";
    case "aigefs":
      return "AIGEFS aloft with the corresponding GEFS member or mean at the surface." +
        (hour > 240 ? " Both use shared 0.5° grid points after F240." : "");
    case "hgefs":
      return "HGEFS mean aloft with the GEFS mean at the surface. Select GEFS or AIGEFS for individual profiles.";
    case "icon-eps":
      return "Only the surface varies by member. All upper levels use deterministic ICON via Open-Meteo or DWD.";
    case "icon-eu-eps":
      if (cycle % 12 === 0) {
        return "Member temperature, height and wind at 850, 500 and 300 hPa. ICON-EU via Open-Meteo or DWD supplies humidity and other levels.";
      }
      return hour > 0 && hour % 6 === 0
        ? "Member temperature and wind at 850 and 500 hPa. ICON-EU via Open-Meteo or DWD supplies humidity, heights and other levels."
        : "Only surface pressure, temperature and wind vary by member. ICON-EU via Open-Meteo or DWD supplies humidity and all upper levels.";
    case "icon-d2-eps":
      return "Profile ends at 500 hPa. Deep-layer diagnostics are limited.";
    default:
      return null;
  }
}

/** A member is a separate source for cached soundings and animation frames. */
export function pointSource(model: ForecastModel, product: string | null): string {
  const source = ensembleMemberKey(model.key, product);
  if (model.key === "hgefs" && /^(?:gefs|aigefs)-member-/u.test(source)) return source;
  return memberOptions(model).some(({ value }) => value === source) ? source : model.key;
}

export const hasSoundingHour = (key: string, hour: number): boolean => key !== "mogreps-uk" || hour > 0;
