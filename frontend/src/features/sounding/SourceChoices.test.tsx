// @vitest-environment jsdom
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import modelCatalogs from "@contracts/public/map/catalog.models.json";
import { parseMapCatalog } from "../../lib/contracts/map";
import { CompactSounding, SourceDate, SourceSelect } from "./SourceFields";

afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it.each([
  { offsetTop: 40, triggerTop: 145, side: "top" },
  { offsetTop: 400, triggerTop: 415, side: "bottom" },
])("opens a compact list toward the $side of the visible keyboard viewport", async ({ offsetTop, triggerTop, side }) => {
  const user = userEvent.setup();
  vi.stubGlobal("visualViewport", Object.assign(new EventTarget(), { scale: 1, height: 160, offsetTop }));
  render(<CompactSounding value={true}>
    <SourceSelect label="Time per sounding" inlineLabel="Frame time" value={250}
      options={[{ value: 250, label: "0.25 seconds" }, { value: 500, label: "0.5 seconds" }]} onChange={vi.fn()} />
  </CompactSounding>);
  const trigger = screen.getByRole("combobox");
  vi.spyOn(trigger, "getBoundingClientRect").mockReturnValue(new DOMRect(10, triggerTop, 280, 34));
  await user.click(trigger);
  expect(screen.getByRole("listbox").dataset.side).toBe(side);
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(trigger);
});

it("reaches the last PEARP member by its number and restores focus to Field", async () => {
  const user = userEvent.setup(), change = vi.fn();
  const field = parseMapCatalog(modelCatalogs.pearp).products.find((p) => p.key === "tmp-2m");
  const variants = field?.variants?.map(({ key, label }) => ({ value: key, label })) ?? [];
  render(<SourceSelect label="Field" value="tmp-2m" options={variants} popup="members" onChange={change} />);
  const trigger = screen.getByRole("combobox", { name: "Field" });
  await user.click(trigger);
  expect(screen.getByRole("option", { name: "Mean" }).getAttribute("aria-selected")).toBe("true");
  expect(screen.getByRole("option", { name: "Control" }).textContent).toBe("Control");
  expect(within(screen.getByRole("group", { name: "Members" })).getAllByRole("option")).toHaveLength(34);
  await user.keyboard("34");
  expect(document.activeElement).toBe(screen.getByRole("option", { name: "Member 34" }));
  await user.keyboard("{Enter}");
  expect(change).toHaveBeenCalledWith("tmp-2m-member-34");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(trigger);
});

it("groups both HGEFS controls and preserves the actual provider member", async () => {
  const user = userEvent.setup(), change = vi.fn();
  const field = parseMapCatalog(modelCatalogs.hgefs).products.find((p) => p.key === "tmp-2m");
  const options = field?.variants?.map(({ key, label }) => ({ value: key, label })) ?? [];
  render(<SourceSelect label="Field" value="tmp-2m" options={options} popup="members" onChange={change} />);
  await user.click(screen.getByRole("combobox", { name: "Field" }));
  for (const family of ["GEFS", "AIGEFS"]) {
    const series = within(screen.getByRole("group", { name: family }));
    expect(series.getAllByRole("option")).toHaveLength(31);
    expect(series.getByRole("option", { name: family + " 00" }).textContent).toBe("00");
  }
  await user.click(screen.getByRole("option", { name: "AIGEFS 30" }));
  expect(change).toHaveBeenCalledWith("tmp-2m-member-61");
});

it("keeps equally numbered GEFS and GEPS choices distinct", async () => {
  const user = userEvent.setup(), change = vi.fn();
  const models = [{ label: "GEFS 01", value: "gefs-01" }, { label: "GEPS 01", value: "geps-01" }];
  render(<SourceSelect label="Ensemble member" value="" options={models} popup="members" onChange={change} />);
  await user.click(screen.getByRole("combobox"));
  const geps = within(screen.getByRole("group", { name: "GEPS" }));
  await user.click(geps.getByRole("option", { name: "GEPS 01" }));
  expect(change).toHaveBeenCalledWith("geps-01");
});

it("searches across groups after filtering and commits the matching model from the keyboard", async () => {
  const user = userEvent.setup(), change = vi.fn();
  const models = [
    { value: "hrrr", group: "CONUS", label: "HRRR", grid: "3 km" },
    { value: "pearp", group: "Ensemble", label: "ARPEGE/PEARP", region: "Global", grid: "0.25°" },
  ];
  render(<SourceSelect label="Model" value="hrrr" popup="models" options={models} searchLabel="Search models" onChange={change} />);
  await user.click(screen.getByRole("combobox"));
  await user.click(screen.getByRole("button", { name: "CONUS" }));
  expect(screen.queryByRole("option", { name: "ARPEGE/PEARP" })).toBeNull();
  const search = screen.getByRole("searchbox");
  await user.type(search, "0.25");
  expect(screen.getByText("1 model")).toBeTruthy();
  expect(screen.getByRole("option").textContent).toContain("Global");
  await user.keyboard("{ArrowDown}{Enter}");
  expect(change).toHaveBeenCalledWith("pearp");
});

it.each([8, 24])("offers all %i UTC hours and supports keyboard navigation", async (count) => {
  const user = userEvent.setup(), change = vi.fn();
  const hours = Array.from({ length: count }, (_, i) => i * 24 / count);
  const options = hours.map((value) => ({ value, label: String(value).padStart(2, "0") + "Z" }));
  render(<SourceSelect label="UTC" value={12} popup="clock" options={options} onChange={change} />);
  await user.click(screen.getByRole("combobox"));
  expect(screen.getAllByRole("option")).toHaveLength(count);
  expect(document.activeElement).toBe(screen.getByRole("option", { name: "12Z" }));
  await user.keyboard("{End}{Enter}");
  expect(change).toHaveBeenCalledWith(hours.at(-1));
});

it("shows the forecast limit and publication state on the correct cycle", async () => {
  const options = [
    { label: "00Z", value: 0, group: "UTC", detail: "F102", cycle: "Latest" },
    { label: "06Z", value: 6, group: "UTC", detail: "F048", cycle: "Pending" },
  ] as const;
  render(<SourceSelect label="Cycle" value={0} options={options} popup="cycles" onChange={vi.fn()} />);
  await userEvent.setup().click(screen.getByRole("combobox"));
  expect(screen.getByRole("option", { name: "06Z" }).getAttribute("aria-description")).toBe("Pending · F048");
  expect(screen.getByRole("option", { name: "00Z" }).getAttribute("aria-description")).toBe("Latest · F102");
});

it("keeps compact date navigation, year entry, latest and dismissal on the same trigger", async () => {
  const user = userEvent.setup(), change = vi.fn();
  render(<CompactSounding value={true}>
    <SourceDate value="2024-03-31" min="2020-01-01" max="2026-02-02" onChange={change} />
  </CompactSounding>);
  const trigger = screen.getByRole("button", { name: "Date (UTC)" });
  await user.click(trigger);
  const dialog = screen.getByRole("dialog", { name: "Date (UTC)" });
  expect(trigger.getAttribute("aria-controls")).toBe(dialog.id);
  expect(within(dialog).getAllByRole("columnheader")).toHaveLength(7);
  await user.keyboard("{PageUp}{Enter}");
  expect(change).toHaveBeenCalledWith("2024-02-29");
  expect(document.activeElement).toBe(trigger);
  await user.click(trigger);
  await user.click(screen.getByRole("button", { name: "Choose month and year" }));
  const year = screen.getByRole("spinbutton", { name: "Calendar year" });
  expect(document.activeElement).toBe(year);
  await user.clear(year);
  await user.type(year, "2025");
  await user.click(screen.getByRole("button", { name: "Apr" }));
  expect(screen.getByRole("grid", { name: "April 2025" })).toBeTruthy();
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(trigger);
  expect(change).toHaveBeenCalledOnce();
  await user.click(trigger);
  await user.click(screen.getByRole("button", { name: "Latest date" }));
  expect(change).toHaveBeenLastCalledWith("2026-02-02");
  expect(document.activeElement).toBe(trigger);
});

it("retains the selected hour and group when switching between compact and wider pickers", async () => {
  const user = userEvent.setup(), change = vi.fn();
  const options = Array.from({ length: 48 }, (_, hour) => ({
    label: "F" + String(hour).padStart(3, "0"), value: hour,
    group: hour < 24 ? "Today" : "Tomorrow", detail: String(hour % 24).padStart(2, "0") + "Z",
  }));
  const picker = (compact: boolean) => <CompactSounding value={compact}>
    <SourceSelect label="Forecast" popup="forecast" value={32} options={options} onChange={change} />
  </CompactSounding>;
  const { rerender } = render(picker(true));
  const trigger = screen.getByRole("combobox", { name: "Forecast" });
  await user.click(trigger);
  const selected = within(screen.getByRole("group", { name: "Tomorrow" })).getByRole("option", { name: "F032" });
  expect(document.activeElement).toBe(selected);
  expect(selected.getAttribute("aria-description")).toBe("08Z");
  rerender(picker(false));
  expect(document.activeElement).toBe(selected);
  rerender(picker(true));
  await user.keyboard("{ArrowRight}{Enter}");
  expect(change).toHaveBeenCalledWith(33);
  expect(document.activeElement).toBe(trigger);
});
