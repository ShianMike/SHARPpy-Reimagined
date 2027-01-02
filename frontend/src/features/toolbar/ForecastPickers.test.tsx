// @vitest-environment jsdom
import mapCatalog from "@contracts/public/map/catalog.json";
import modelCatalogs from "@contracts/public/map/catalog.models.json";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseMapCatalog } from "../../lib/contracts/map";
import { nameMapParameter } from "../../map/mapParameters";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { panelProduct, useMapStore } from "../../stores/mapStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { renderWithBackend } from "../../test/backendHarness";
import { Inspector } from "../inspector/Inspector";
import { ModelForm } from "../sounding/ModelForm";
import { TimelineRegion } from "../timeline/TimelineRegion";
import { ForecastControls } from "./ForecastControls";

const forecastInitial = useForecastStore.getState();
const appInitial = useAppStore.getState();
const mapInitial = useMapStore.getState();
const soundingInitial = useSoundingStore.getState();
beforeEach(() => {
  useForecastStore.setState(forecastInitial, true);
  useAppStore.setState(appInitial, true);
  useMapStore.setState(mapInitial, true);
  useSoundingStore.setState(soundingInitial, true);
});
afterEach(cleanup);

it.each([
  ["ecmwf-ifs-9km", "prate-ptype", 3],
  ["refs-m2", "qpf-1h-ptype", 1],
] as const)("starts the %s precipitation-type product at its first supported hour", async (model, key, firstHour) => {
  useForecastStore.setState({ modelKey: model, forecastHour: 0 });
  useMapStore.getState().setProduct("tmp-2m");
  useMapStore.getState().setLayerVisible("model-field", true);
  const base = createTransport("field-error");
  const requests: unknown[] = [];
  const raw = modelCatalogs[model];
  const parsed = parseMapCatalog(raw);
  const product = parsed.products.find((item) => item.key === key);
  if (product === undefined) throw new Error(`Missing ${model} ${key} fixture`);
  const name = nameMapParameter(product, model).label;
  const { queryClient } = renderWithBackend(<><ForecastControls /><TimelineRegion /></>, {
    ...base, call: (command, args) => {
      if (command === "get_weather_field") requests.push(args);
      return base.call(command, args);
    },
  });
  const chooseHour = await screen.findByRole("button", { name: "Choose forecast hour" });
  await waitFor(() => { expect(chooseHour.textContent).toContain("F000"); });
  const pick = await screen.findByRole<HTMLButtonElement>("button", { name: "Choose parameter" });
  await waitFor(() => { expect(pick.disabled).toBe(false); });
  await userEvent.click(pick);
  await userEvent.click(await screen.findByRole("button", { name: `${name}, ${product.palette.units}` }));
  await waitFor(() => {
    expect(requests).toContainEqual(expect.objectContaining({ model, product: key, forecastHour: firstHour }));
  });
  expect(requests).not.toContainEqual(expect.objectContaining({ product: key, forecastHour: 0 }));
  expect(chooseHour.textContent).toContain(`F${String(firstHour).padStart(3, "0")}`);
  expect((await screen.findByRole("slider", { name: "Forecast hour" })).getAttribute("aria-valuetext"))
    .toContain(`F${String(firstHour).padStart(3, "0")}`);
  await userEvent.click(chooseHour);
  expect(screen.queryByRole("button", { name: "Select forecast hour 0" })).toBeNull();
  expect(screen.getByRole("button", { name: `Select forecast hour ${String(firstHour)}`, pressed: true })).toBeTruthy();
  queryClient.clear();
});

it("finishes outgoing picker motion without disturbing a new or reopened picker", async () => {
  const { queryClient } = renderWithBackend(<ForecastControls />, createTransport("field-error"));
  const user = userEvent.setup();
  const model = screen.getByRole<HTMLButtonElement>("button", { name: "Choose model" });
  const parameter = screen.getByRole<HTMLButtonElement>("button", { name: "Choose parameter" });
  await waitFor(() => { expect(parameter.disabled).toBe(false); });
  await user.click(model);
  const outgoing = screen.getByRole("dialog", { name: "Forecast Model" });
  let finish = (): void => undefined;
  const finished = new Promise<void>((resolve) => { finish = resolve; });
  Object.defineProperty(outgoing, "getAnimations", { value: () => [{ finished }] });

  await user.click(parameter);
  expect(screen.queryByRole("dialog", { name: "Forecast Model" })).toBeNull();
  expect(outgoing.isConnected).toBe(true);
  expect(outgoing.hasAttribute("inert")).toBe(true);
  expect(outgoing.getAttribute("data-open")).toBe("false");
  expect(document.activeElement).toBe(screen.getByRole("searchbox", { name: "Search parameters" }));
  await user.click(model);
  await act(async () => { finish(); await finished; });
  expect(screen.getByRole("dialog", { name: "Forecast Model" })).toBe(outgoing);
  expect(outgoing.hasAttribute("inert")).toBe(false);
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(model);
  queryClient.clear();
});

it("groups All Parameters in category order with a single glass surface for results and preview", async () => {
  useForecastStore.getState().setHour(3);
  renderWithBackend(<ForecastControls />, createTransport("field-error"));
  const trigger = screen.getByRole<HTMLButtonElement>("button", { name: "Choose parameter" });
  await waitFor(() => { expect(trigger.disabled).toBe(false); });
  await userEvent.click(trigger);
  const dialog = screen.getByRole("dialog", { name: "Parameters" });
  const browser = within(dialog).getByRole("region", { name: "Parameter browser" });
  const description = within(dialog).getByRole("region", { name: "Parameter description" });
  const categories = within(browser).getByRole("navigation", { name: "Parameter categories" });
  const buttons = within(categories).getAllByRole("button");
  expect(buttons).toHaveLength(10);
  expect(buttons.at(-1)?.textContent).toBe("Winter Weather4");
  const results = within(browser).getByRole("region", { name: "Parameter results" });
  expect(within(categories).getByText("All Categories")).toBeTruthy();
  expect(within(results).queryByText("All Parameters")).toBeNull();
  expect(within(results).getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent)).toEqual([
    ...mapCatalog.categories.filter((category) => category !== "Winter Weather"),
    "Winter Weather",
  ]);
  expect(within(results).getAllByRole("button").slice(0, 3).map((button) => button.getAttribute("aria-label"))).toEqual([
    "200 mb Height, Wind, kt", "300 mb Height, Wind, kt", "500 mb Height, Wind, kt",
  ]);
  expect(browser.contains(description)).toBe(true);
  expect(results.contains(description)).toBe(false);
  expect(browser.getAttribute("data-surface")).toBe("glass");
  expect(dialog.querySelectorAll('[data-surface="glass"]')).toHaveLength(1);
  await userEvent.click(within(categories).getByRole("button", { name: /^Winter Weather/u }));
  expect(within(browser).getByRole("region", { name: "Parameter results" }).querySelectorAll("button")).toHaveLength(4);
  await userEvent.click(description);
  expect(screen.getByRole("dialog", { name: "Parameters" })).toBe(dialog);
  await userEvent.keyboard("{Escape}");
  await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Parameters" })).toBeNull(); });
  expect(document.activeElement).toBe(trigger);
});

it("reports an incompatible map catalogue and recovers after the backend is updated", async () => {
  const incompatible = structuredClone(mapCatalog);
  for (const product of incompatible.products) Reflect.deleteProperty(product.palette, "display");
  const base = createTransport("field-error");
  let staleBackend = true;
  renderWithBackend(<ForecastControls />, {
    ...base, call: (command, args) => command === "get_map_catalog" && staleBackend
      ? Promise.resolve(incompatible) : base.call(command, args),
  });
  const dialog = await screen.findByRole("dialog", { name: "Parameters unavailable" });
  expect(dialog.parentElement).toBe(document.body);
  expect(within(screen.getByRole("group", { name: "Forecast" })).queryByRole("button", { name: "Reload parameters" })).toBeNull();
  const parameter = screen.getByRole<HTMLButtonElement>("button", { name: "Choose parameter" });
  expect(parameter.textContent).toContain("Unavailable");
  expect(parameter.getAttribute("aria-description")).toContain("versions may not match");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Choose model" }).disabled).toBe(false);
  await userEvent.click(within(dialog).getByRole("button", { name: "Dismiss" }));
  await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Parameters unavailable" })).toBeNull(); });
  expect(document.activeElement).toBe(parameter);
  await userEvent.click(parameter);
  const reopened = screen.getByRole("dialog", { name: "Parameters unavailable" });
  staleBackend = false;
  await userEvent.click(within(reopened).getByRole("button", { name: "Reload parameters" }));
  await waitFor(() => { expect(parameter.disabled).toBe(false); });
  expect(parameter.textContent).toContain("Composite Reflectivity");
  await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Parameters unavailable" })).toBeNull(); });
});

async function chooseDate(date: string): Promise<void> {
  await userEvent.click(screen.getByRole("button", { name: "Run date · UTC" }));
  await userEvent.click(screen.getByRole("button", { name: "Choose month and year" }));
  fireEvent.change(screen.getByRole("spinbutton", { name: "Calendar year" }), { target: { value: date.slice(0, 4) } });
  const moment = new Date(`${date}T00:00:00Z`);
  await userEvent.click(screen.getByRole("button", { name: new Intl.DateTimeFormat("en", { month: "short", timeZone: "UTC" }).format(moment) }));
  await userEvent.click(screen.getByRole("button", { name: new Intl.DateTimeFormat("en", { weekday: "long", month: "long", day: "numeric", year: "numeric", timeZone: "UTC" }).format(moment) }));
}

it("sends an archived UTC run from the date picker through the map, timeline, and point sounding", async () => {
  useMapStore.getState().setLayerVisible("model-field", true);
  useAppStore.getState().selectPoint({ latitude: 35, longitude: -97 });
  const base = createTransport("field-error");
  const fields: unknown[] = [];
  let sounding: unknown;
  renderWithBackend(<><ForecastControls /><TimelineRegion /><Inspector /><ModelForm /></>, {
    ...base, call: (command, args) => {
      if (command === "get_weather_field") fields.push(args);
      if (command === "open_sounding") sounding = args;
      return base.call(command, args);
    },
  });
  await waitFor(() => { expect(screen.getByRole<HTMLButtonElement>("button", { name: "Choose run" }).disabled).toBe(false); });
  await userEvent.click(screen.getByRole("button", { name: "Choose run" }));
  const date = screen.getByLabelText("Run date · UTC");
  expect(document.activeElement).toBe(date);
  await chooseDate("2024-02-29");
  await userEvent.click(screen.getByRole("button", { name: "Run 02-29 12Z" }));
  expect(useForecastStore.getState().runTime).toBe("2024-02-29T12:00:00Z");
  expect(screen.getByRole("button", { name: "Choose run" }).textContent).toContain("2024");
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Choose run" }));
  await userEvent.click(screen.getByRole("button", { name: "Choose forecast hour" }));
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Select forecast hour 0" }));
  const validDay = within(screen.getByRole("region", { name: "Valid 2024-03-02" }));
  expect(validDay.getByRole("heading").textContent).toContain("2 Mar 2024");
  const afterMidnight = validDay.getByRole("button", { name: "Select forecast hour 40" });
  expect(afterMidnight.getAttribute("aria-description")).toContain("2024-03-02 04Z");
  expect(afterMidnight.textContent).toContain("04Z");
  await userEvent.click(afterMidnight);
  expect(screen.getByRole("button", { name: "Choose forecast hour" }).getAttribute("aria-description")).toBe("F040 · Valid 2024-03-02 04Z");
  expect(screen.getByLabelText("Valid time").textContent).toContain("03-02 04Z");
  await waitFor(() => { expect(fields).toContainEqual(expect.objectContaining({ runTime: "2024-02-29T12:00:00Z", forecastHour: 40 })); });
  await userEvent.click(screen.getByRole("button", { name: "Open HRRR sounding here" }));
  expect(screen.getByRole("button", { name: "Run date (UTC)" }).textContent).toContain("29 Feb 2024");
  expect(screen.getByRole<HTMLButtonElement>("combobox", { name: "Cycle (UTC)" }).value).toBe("2024-02-29T12:00:00Z");
  await userEvent.click(screen.getByRole("button", { name: "Open sounding" }));
  await waitFor(() => { expect(sounding).toMatchObject({ request: { model: "hrrr", runTime: "2024-02-29T12:00:00Z", forecastHour: 40 } }); });
});

it("keeps run edits when the sounding form starts with the default model", async () => {
  renderWithBackend(<ModelForm />, createTransport());
  const run = await screen.findByRole<HTMLButtonElement>("combobox", { name: "Cycle (UTC)" });
  await userEvent.click(run);
  await userEvent.click(screen.getByRole("option", { name: "12Z" }));
  expect(run.value).toBe("2026-10-04T12:00:00Z");
});

it("disables future dates and cycles, crosses day boundaries, and returns to the latest run", async () => {
  renderWithBackend(<ForecastControls />, createTransport());
  await waitFor(() => { expect(screen.getByRole<HTMLButtonElement>("button", { name: "Choose run" }).disabled).toBe(false); });
  await userEvent.click(screen.getByRole("button", { name: "Choose run" }));
  const date = screen.getByRole("button", { name: "Run date · UTC" });
  const selected = screen.getByRole("button", { name: "Run 10-04 16Z", pressed: true });
  expect(selected.textContent).toContain("F018");
  const pending = screen.getByRole<HTMLButtonElement>("button", { name: "Run 10-04 18Z" });
  expect(pending.disabled).toBe(false);
  expect(pending.textContent).toContain("Pending");
  const future = screen.getByRole<HTMLButtonElement>("button", { name: "Run 10-04 23Z" });
  expect(future.disabled).toBe(true);
  expect(future.textContent).toBe("23Z");
  await userEvent.click(date);
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Monday, October 5, 2026" }).disabled).toBe(true);
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Next month" }).disabled).toBe(true);
  await userEvent.keyboard("{Escape}");
  expect(document.activeElement).toBe(date);
  expect(screen.getByRole("dialog", { name: "Model Run" })).toBeTruthy();
  await chooseDate("2024-03-01");
  expect(screen.queryByText("Pending")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Previous run date" }));
  expect(date.textContent).toContain("29 Feb 2024");
  await userEvent.click(screen.getByRole("button", { name: "Next run date" }));
  expect(date.textContent).toContain("1 Mar 2024");
  await userEvent.click(screen.getByRole("button", { name: "Use latest suggested run" }));
  expect(useForecastStore.getState().runTime).toBe("2026-10-04T16:00:00Z");
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("filters products, previews keyboard-focused descriptions, and changes only the active panel", async () => {
  const source = parseMapCatalog(mapCatalog).products.find((item) => item.key === "uh-0-3km");
  if (source === undefined) throw new Error("Missing parameter fixture");
  const product = nameMapParameter(source, mapCatalog.fieldModel);
  useForecastStore.getState().setHour(3);
  useMapStore.setState({ panelLayout: 2, activePanel: 1 });
  const firstPanel = panelProduct(useMapStore.getState(), 0);
  renderWithBackend(<ForecastControls />, createTransport("field-error"));
  await waitFor(() => { expect(screen.getByRole<HTMLButtonElement>("button", { name: "Choose parameter" }).disabled).toBe(false); });
  await userEvent.click(screen.getByRole("button", { name: "Choose parameter" }));
  const search = screen.getByRole("searchbox", { name: "Search parameters" });
  expect(document.activeElement).toBe(search);
  await userEvent.type(search, "no-such-parameter");
  await userEvent.click(screen.getByRole("button", { name: "Reset Filters" }));
  await userEvent.click(within(screen.getByRole("navigation", { name: "Parameter categories" })).getByText(product.category, { exact: true }));
  const unit = product.palette.units === "m^2/s^2" ? "m²/s²" : product.palette.units;
  const choice = screen.getByRole("button", { name: `${product.label}, ${unit}` });
  expect(choice.textContent).toContain(unit);
  act(() => { choice.focus(); });
  expect(document.getElementById("parameter-description")?.textContent).toContain(product.description);
  expect(document.getElementById("parameter-description")?.textContent).toContain(unit);
  await userEvent.keyboard("{Enter}");
  expect(panelProduct(useMapStore.getState(), 1)).toBe(product.key);
  expect(panelProduct(useMapStore.getState(), 0)).toBe(firstPanel);
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Choose parameter" }));
});

it("offers the minimum, mean, and maximum in the REFS Field switcher", async () => {
  const field = parseMapCatalog(modelCatalogs.refs).products.find((product) => product.variants !== undefined);
  const maximum = field?.variants?.find((variant) => variant.label === "Ensemble Maximum");
  if (field === undefined || maximum === undefined) throw new Error("Missing REFS field variants");
  useForecastStore.getState().setModel("refs");
  useForecastStore.getState().setHour(1);
  useMapStore.getState().setProduct(field.key);
  renderWithBackend(<ForecastControls />, createTransport("field-error"));
  const fieldTrigger = await screen.findByRole<HTMLButtonElement>("combobox", { name: "Field" });
  expect(fieldTrigger.textContent).toContain("Ensemble Mean");
  expect(within(fieldTrigger).getByText("Mean")).toBeTruthy();
  await userEvent.click(fieldTrigger);
  const listbox = screen.getByRole("listbox", { name: "Field" });
  expect(within(listbox).getAllByRole("option").map((option) => option.textContent))
    .toEqual(["Ensemble Minimum", "Ensemble Mean", "Ensemble Maximum"]);
  await userEvent.click(within(listbox).getByRole("option", { name: "Ensemble Maximum" }));
  expect(panelProduct(useMapStore.getState(), 0)).toBe(maximum.key);
  expect(fieldTrigger.textContent).toContain("Ensemble Maximum");
  expect(fieldTrigger.getAttribute("aria-description")).toBe("Ensemble Maximum");
  expect(within(fieldTrigger).getByText("Max")).toBeTruthy();
});
