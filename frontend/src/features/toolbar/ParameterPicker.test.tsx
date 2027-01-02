// @vitest-environment jsdom
import modelCatalogs from "@contracts/public/map/catalog.models.json";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { parseMapCatalog } from "../../lib/contracts/map";
import { displayUnit } from "../../lib/displayUnits";
import { coreMapParameters, groupMapParameters, nameMapParameter } from "../../map/mapParameters";
import { panelProduct, useMapStore } from "../../stores/mapStore";
import { useUiStore } from "../../stores/uiStore";
import { ParameterPicker } from "./ParameterPicker";

const model = "mogreps-g";
const products = parseMapCatalog(modelCatalogs[model]).products.map((product) => nameMapParameter(product, model));
const core = coreMapParameters(model, products);
const heights = products.filter((product) => product.key.startsWith("hgt-wind-"));
const initialMap = useMapStore.getState();
const initialUnits = useUiStore.getState().units;
afterEach(() => {
  cleanup();
  useMapStore.setState(initialMap, true);
  useUiStore.setState({ units: initialUnits });
});

it.each([
  ["icon-d2-eps", 20, ["500", "700", "850"]],
  ["gefs", 22, ["200", "300", "500", "700", "850", "925"]],
  ["pearp", 30, null],
] as const)("opens %s with the original field count and pressure levels", (key, count, levels) => {
  const fields = parseMapCatalog(modelCatalogs[key]).products.map((product) => nameMapParameter(product, key));
  render(<ParameterPicker model={key} products={fields} panel={0} selected="hgt-wind-500" anchor={null} onClose={vi.fn()} />);
  const results = screen.getByRole("region", { name: "Parameter results" });
  expect(results.querySelectorAll("button")).toHaveLength(count);
  expect(screen.getByRole("button", { name: `All Categories, ${String(count)} parameters` })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Show All", expanded: false })).toBeTruthy();
  if (levels) {
    const wind = within(results).getAllByRole("button", { name: / mb Height, Wind, kt$/u });
    expect(wind.map((row) => row.querySelector("span")?.textContent)).toEqual(levels.map((level) => `${level} mb Height, Wind`));
    const active = within(results).getByRole("button", { name: "500 mb Height, Wind, kt", pressed: true });
    expect(within(active).getByText("500 mb Height, Wind")).toBeTruthy();
    expect(within(active).getByText("kt")).toBeTruthy();
  }
  if (key === "gefs") {
    expect(within(results).getByRole("button", { name: "2 m AGL Temperature, °F" })).toBeTruthy();
    expect(within(results).getByRole("button", { name: "2 m Temperature Spread, °F" })).toBeTruthy();
  }
});

it("starts with core counts, then lists every field with its full name and unit in catalogue order", () => {
  render(<ParameterPicker panel={0} model={model} products={products} selected="hgt-wind-500-member-01" anchor={null} onClose={vi.fn()} />);
  const results = screen.getByRole("region", { name: "Parameter results" });
  const categories = screen.getByRole("navigation", { name: "Parameter categories" });
  expect(results.querySelectorAll("button")).toHaveLength(core.length);
  expect(Array.from(categories.querySelectorAll("small"), (count) => Number(count.textContent)))
    .toEqual([core.length, ...groupMapParameters(core).map((group) => group.products.length)]);
  fireEvent.click(screen.getByRole("button", { name: "Show All" }));
  const choices = Array.from(results.querySelectorAll("button"), (button) => [
    button.getAttribute("aria-label"), ...Array.from(button.querySelectorAll("span"), (span) => span.textContent),
  ]);
  expect(choices).toHaveLength(products.length);
  expect(choices).toEqual(groupMapParameters(products).flatMap((group) => group.products.map(({ label, palette }) => {
    const unit = displayUnit(palette.units, initialUnits, palette.display) || "Index";
    return [`${label}, ${unit}`, label, unit];
  })));
  const search = screen.getByRole("searchbox");
  fireEvent.change(search, { target: { value: "500mb Temperature" } });
  expect(results.querySelectorAll("button")).toHaveLength(1);
  expect(within(results).getByRole("button").textContent).toContain("500 mb Temperature");
  expect(screen.getByRole("status").textContent).toBe("1 result");
  fireEvent.click(screen.getByRole("button", { name: "Clear search" }));
  expect(document.activeElement).toBe(search);
  expect(results.querySelectorAll("button")).toHaveLength(products.length);
  fireEvent.click(screen.getByRole("button", { name: "Show Fewer" }));
  expect(results.querySelectorAll("button")).toHaveLength(core.length);
});

it("searches beyond the current category and core list without losing either filter or an extended selection", () => {
  const extra = products.find((item) => item.category !== "Surface" && !core.some((field) => field.key === item.key));
  if (!extra) throw new Error("Expected an additional field outside Surface");
  const props = { panel: 0, model, products, selected: extra.key, anchor: null, onClose: vi.fn() };
  const view = render(<ParameterPicker {...props} />);
  const results = screen.getByRole("region", { name: "Parameter results" });
  expect(results.querySelector('[aria-pressed="true"]')).toBeNull();
  expect(screen.getByRole("region", { name: "Parameter description" }).textContent).toContain(extra.label);
  const surface = screen.getByRole("button", { name: /^Surface, \d+ parameters?$/u });
  fireEvent.click(surface);
  const search = screen.getByRole("searchbox");
  fireEvent.change(search, { target: { value: extra.label } });
  expect(within(results).getByRole("button", { pressed: true }).getAttribute("aria-label")).toContain(extra.label);
  fireEvent.change(search, { target: { value: "" } });
  expect(results.querySelectorAll("button")).toHaveLength(core.filter((item) => item.category === "Surface").length);
  expect(surface.getAttribute("aria-current")).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: "Show All" }));
  view.rerender(null);
  view.rerender(<ParameterPicker {...props} />);
  expect(screen.getByRole("button", { name: "Show All" }).getAttribute("aria-expanded")).toBe("false");
  expect(screen.getByRole("region", { name: "Parameter results" }).querySelectorAll("button")).toHaveLength(core.length);
  fireEvent.click(screen.getByRole("button", { name: "Show All" }));
  view.rerender(<ParameterPicker {...props} model="mogreps-uk" products={parseMapCatalog(modelCatalogs["mogreps-uk"]).products} />);
  expect(screen.getByRole("button", { name: "Show All" }).getAttribute("aria-expanded")).toBe("false");
  expect(screen.getByRole("button", { name: /^All Categories/u }).getAttribute("aria-current")).toBe("true");
  view.rerender(<ParameterPicker {...props} products={core} />);
  expect(screen.queryByRole("button", { name: "Show All" })).toBeNull();
});

it("resets a picker reopened from its trigger before the closing animation finishes", () => {
  const anchor = document.createElement("button");
  render(<ParameterPicker model={model} products={heights} panel={0} selected={null} anchor={anchor} onClose={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "Show All" }));
  const search = screen.getByRole<HTMLInputElement>("searchbox");
  fireEvent.change(search, { target: { value: "10 mb Height" } });
  fireEvent.focus(search, { relatedTarget: anchor });
  expect(search.value).toBe("");
  expect(screen.getByRole("button", { name: "Show All", expanded: false })).toBeTruthy();
});

it("previews the hovered field, tracks member and unit changes, and selects the previewed member by keyboard", () => {
  const onClose = vi.fn();
  const props = { model, products: heights.slice(0, 5), panel: 0, anchor: null, onClose };
  const view = render(<ParameterPicker {...props} selected="hgt-wind-10-member-01" />);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "Height, Wind" } });
  const preview = screen.getByRole("region", { name: "Parameter description" });
  const second = screen.getByRole("button", { name: "20 mb Height, Wind, kt" });
  preview.scrollTop = 30;
  fireEvent.mouseEnter(second);
  expect(preview.textContent).toContain("20 mb Height, Wind");
  expect(preview.textContent).toContain("Run member 1");
  expect(preview.scrollTop).toBe(0);
  expect(second.getAttribute("aria-pressed")).toBe("false");
  view.rerender(<ParameterPicker {...props} selected="hgt-wind-10-member-02" />);
  act(() => { useUiStore.getState().setUnits({ ...initialUnits, wind: "km/h" }); });
  expect(preview.textContent).toContain("Run member 2");
  expect(preview.textContent).toContain("km/h");
  expect(second.getAttribute("aria-description")).toContain("Run member 2");
  const search = screen.getByRole("searchbox");
  fireEvent.keyDown(search, { key: "ArrowDown" });
  const first = screen.getByRole("button", { name: "10 mb Height, Wind, km/h", pressed: true });
  expect(document.activeElement).toBe(first);
  fireEvent.keyDown(first, { key: "ArrowRight" });
  expect(document.activeElement).toBe(second);
  expect(preview.textContent).toContain("20 mb Height, Wind");
  fireEvent.keyDown(second, { key: "PageUp" });
  expect(document.activeElement).toBe(first);
  fireEvent.keyDown(first, { key: "PageDown" });
  expect(document.activeElement).toBe(second);
  fireEvent.keyDown(second, { key: "Home" });
  fireEvent.keyDown(first, { key: "ArrowUp" });
  expect(document.activeElement).toBe(search);
  fireEvent.change(search, { target: { value: "20 mb height" } });
  fireEvent.keyDown(search, { key: "Enter" });
  expect(panelProduct(useMapStore.getState(), 0)).toBe("hgt-wind-20-member-02");
  expect(onClose).toHaveBeenCalledOnce();
});

it("keeps threshold text and drops a missing category when the catalogue changes", () => {
  const guidance = parseMapCatalog(modelCatalogs.reps).products.filter((product) => product.label.startsWith("12 h Freezing Rain · "));
  const props = { model: "reps", anchor: null, panel: 0, selected: null, onClose: vi.fn() };
  const view = render(<ParameterPicker {...props} products={guidance} />);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "Freezing Rain" } });
  fireEvent.click(screen.getByRole("button", { name: /^Guidance/u }));
  const threshold = screen.getByRole("button", { name: "12 h Freezing Rain · > 1 mm, %" });
  expect(within(threshold).getByText("12 h Freezing Rain · > 1 mm")).toBeTruthy();
  view.rerender(<ParameterPicker {...props} products={heights} />);
  expect(screen.getByRole("button", { name: /^All Categories/u }).getAttribute("aria-current")).toBe("true");
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "Height, Wind" } });
  expect(screen.getByRole("region", { name: "Parameter results" }).querySelectorAll("button")).toHaveLength(heights.length);
});
