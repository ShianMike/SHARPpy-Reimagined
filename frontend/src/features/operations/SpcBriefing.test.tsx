// @vitest-environment jsdom
import sample from "@contracts/public/map/outlook.cat.json";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { mapKeys } from "../../lib/backend/queryOptions";
import type { Transport } from "../../lib/backend/transport";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { renderWithBackend } from "../../test/backendHarness";
import { SpcBriefing } from "./SpcBriefing";

const savedApp = useAppStore.getState(), savedForecast = useForecastStore.getState(), savedLive = useLiveTrackingStore.getState();
const now = new Date("2026-10-04T23:58:00Z");
const area = { ...sample.outlook.areas[0], label: "SLGT", description: "Slight Risk", rank: 2, rings: [[[-104, 30], [-88, 30], [-88, 42], [-104, 42]]] };
const current = { ...sample, outlook: { ...sample.outlook, affectedStates: ["Kansas", "Oklahoma", "Texas"], areas: [area, { ...area, hatch: true, rank: 10000, label: "SIGN", description: "Significant severe" }] } };

beforeEach(() => {
  vi.spyOn(Date, "now").mockReturnValue(now.getTime());
  useAppStore.setState({ selectedPoint: null, selectedStationId: null });
});
afterEach(() => {
  cleanup(); useAppStore.setState(savedApp); useForecastStore.setState(savedForecast); useLiveTrackingStore.setState(savedLive);
  vi.useRealTimers(); vi.restoreAllMocks();
});

function transportWith(reply: unknown = current) {
  const base = createTransport();
  const call = vi.fn<Transport["call"]>((command, args) => command === "get_spc_outlook" ? Promise.resolve(reply) : base.call(command, args));
  return { ...base, call };
}

it("shows issue and valid times without an embedded map and ignores hatch rank in the headline", async () => {
  const { queryClient } = renderWithBackend(<SpcBriefing />, transportWith());
  await screen.findByRole("heading", { name: "Slight Risk" });
  expect(screen.getByRole("heading", { name: "Convective Outlook" })).toBeTruthy();
  expect(screen.queryByRole("img")).toBeNull();
  expect(screen.getByText("04 Oct, 12:50 UTC")).toBeTruthy();
  expect(screen.getByText("05 Oct, 12:00 UTC")).toBeTruthy();
  expect(screen.queryByRole("heading", { name: "Significant severe" })).toBeNull();
  queryClient.clear();
});

it("preloads all outlook days and hazards using the current clock before they are selected", async () => {
  useForecastStore.setState({ runTime: "2024-02-29T12:00:00Z", forecastHour: 6 });
  useLiveTrackingStore.setState({ selectedTime: Date.parse("2024-02-29T18:00:00Z") });
  const transport = transportWith();
  const { queryClient } = renderWithBackend(<SpcBriefing />, transport);
  await screen.findByRole("heading", { name: "Slight Risk" });
  const requests = () => transport.call.mock.calls.filter(([command]) => command === "get_spc_outlook" || command === "get_wpc_outlook");
  await waitFor(() => {
    expect(queryClient.getQueriesData({ queryKey: ["spc-latest"] }).filter(([, reply]) => reply !== undefined)).toHaveLength(10);
    expect(queryClient.getQueriesData({ queryKey: ["wpc-latest"] }).filter(([, reply]) => reply !== undefined)).toHaveLength(18);
  });
  expect(requests().map(([command, args]) => [
    command,
    args?.day,
    args?.product ?? "ero",
  ].join("/")).toSorted())
    .toEqual([
      "get_spc_outlook/1/cat", "get_spc_outlook/1/torn", "get_spc_outlook/1/wind", "get_spc_outlook/1/hail",
      "get_spc_outlook/2/cat", "get_spc_outlook/2/torn", "get_spc_outlook/2/wind", "get_spc_outlook/2/hail",
      "get_spc_outlook/3/cat", "get_spc_outlook/3/prob",
      ...[1, 2, 3].flatMap((day) => ["ero", "winter-overall", "winter-snow", "winter-ice", "winter-snow-load", "winter-blowing-snow"]
        .map((product) => `get_wpc_outlook/${String(day)}/${product}`)),
    ].toSorted());
  expect(requests().every(([, args]) => args?.validTime === "2026-10-04T23:58:00Z")).toBe(true);

  await userEvent.click(screen.getByRole("button", { name: "Tornado" }));
  expect(screen.getByRole("button", { name: "Tornado" }).getAttribute("aria-pressed")).toBe("true");
  await userEvent.click(screen.getByRole("button", { name: "Excessive Rainfall" }));
  expect(screen.getByRole("heading", { name: "Slight (At Least 15%)" })).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Winter Weather" }));
  expect(screen.getByRole("heading", { name: "Winter Weather Outlook" })).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Day 3" }));
  await userEvent.click(screen.getByRole("button", { name: "Ice accumulation" }));
  expect(queryClient.getQueryData(mapKeys.wpcLatest(3, "winter-ice"))).toMatchObject({ product: "winter-ice" });
  expect(screen.getByText("Illinois, Missouri")).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Convective" }));
  expect(screen.getByRole("button", { name: "Categorical", pressed: true })).toBeTruthy();
  expect(requests()).toHaveLength(28);
  expect(useForecastStore.getState()).toMatchObject({ runTime: "2024-02-29T12:00:00Z", forecastHour: 6 });
  expect(useLiveTrackingStore.getState().selectedTime).toBe(Date.parse("2024-02-29T18:00:00Z"));
  queryClient.clear();
});

it("lists the states in the headline risk independently of the selected map point", async () => {
  const { queryClient } = renderWithBackend(<SpcBriefing />, transportWith());
  await screen.findByRole("heading", { name: "Slight Risk" });
  expect(screen.getByText("Affected Areas")).toBeTruthy();
  expect(screen.getByText("Kansas, Oklahoma, Texas")).toBeTruthy();
  act(() => { useAppStore.setState({ selectedPoint: { longitude: -75, latitude: 30 }, selectedStationId: "72357" }); });
  expect(screen.getByText("Kansas, Oklahoma, Texas")).toBeTruthy();
  expect(screen.queryByText("Your location")).toBeNull();
  queryClient.clear();
});

it.each([
  { ...current, outlook: null },
  { ...current, outlook: { ...current.outlook, validTo: "2026-10-04T12:00:00Z" } },
  { ...current, outlook: { ...current.outlook, validFrom: "2026-10-05T12:00:00Z" } },
  { ...current, outlook: { ...current.outlook, issued: "2026-10-05T01:00:00Z" } },
  { ...current, outlook: { ...current.outlook, validTo: null } },
])("withholds missing, expired and invalid issuances", async (reply) => {
  const { queryClient } = renderWithBackend(<SpcBriefing />, transportWith(reply));
  await screen.findByRole("heading", { name: "Outlook Unavailable" });
  expect(screen.queryByText("Current", { exact: true })).toBeNull();
  expect(screen.queryByText("Affected Areas")).toBeNull();
  expect(screen.queryByRole("img")).toBeNull();
  queryClient.clear();
});

it("handles empty valid guidance without inventing a risk category", async () => {
  const { queryClient } = renderWithBackend(<SpcBriefing />, transportWith({ ...current, outlook: { ...current.outlook, areas: [] } }));
  await screen.findByRole("heading", { name: "No Areas Outlined" });
  expect(screen.getByText("Current", { exact: true })).toBeTruthy();
  expect(screen.getByText("None", { exact: true })).toBeTruthy();
  queryClient.clear();
});

it("switches days and products together and shows upcoming guidance for the selected day", async () => {
  const base = createTransport();
  const transport = transportWith();
  transport.call.mockImplementation((command, args) => {
    if (command !== "get_spc_outlook") return base.call(command, args);
    if (args?.day === 1) return Promise.resolve(current);
    const day = args?.day === 2 ? 2 : 3;
    const description = args?.product === "prob" ? "15% combined severe" : `Day ${String(day)} risk area`;
    return Promise.resolve({
      ...current,
      product: args?.product,
      outlook: {
        ...current.outlook,
        covers: false,
        validFrom: day === 2 ? "2026-10-05T12:00:00Z" : "2026-10-06T12:00:00Z",
        validTo: day === 2 ? "2026-10-06T12:00:00Z" : "2026-10-07T12:00:00Z",
        areas: [{ ...area, description }],
        affectedStates: day === 2 ? ["Florida"] : args?.product === "prob" ? ["Nebraska", "South Dakota"] : ["Iowa"],
      },
    });
  });
  const { queryClient } = renderWithBackend(<SpcBriefing />, transport);
  await screen.findByRole("heading", { name: "Slight Risk" });
  await userEvent.click(screen.getByRole("button", { name: "Wind" }));
  await userEvent.click(screen.getByRole("button", { name: "Day 2" }));
  await screen.findByRole("heading", { name: "Day 2 risk area" });
  expect(screen.getByText("Florida", { exact: true })).toBeTruthy();
  expect(screen.getByText("Upcoming", { exact: true })).toBeTruthy();
  expect(screen.getByText("05 Oct, 12:00 UTC")).toBeTruthy();
  expect(screen.queryByText("Current", { exact: true })).toBeNull();
  expect(screen.getByRole("button", { name: "Wind" }).getAttribute("aria-pressed")).toBe("true");
  expect(transport.call).toHaveBeenCalledWith("get_spc_outlook", expect.objectContaining({ day: 2, product: "wind", validTime: "2026-10-04T23:58:00Z" }));

  await userEvent.click(screen.getByRole("button", { name: "Day 3" }));
  await screen.findByRole("heading", { name: "Day 3 risk area" });
  expect(screen.getByText("Iowa", { exact: true })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Wind" })).toBeNull();
  expect(screen.getByRole("button", { name: "Categorical" }).getAttribute("aria-pressed")).toBe("true");
  await userEvent.click(screen.getByRole("button", { name: "Severe Probability" }));
  await screen.findByRole("heading", { name: "15% combined severe" });
  expect(screen.getByText("Nebraska, South Dakota")).toBeTruthy();
  expect(transport.call).toHaveBeenCalledWith("get_spc_outlook", expect.objectContaining({ day: 3, product: "prob", validTime: "2026-10-04T23:58:00Z" }));
  expect(screen.getByRole("link", { name: "NOAA / NWS SPC" }).getAttribute("href")).toContain("day3otlk.html");
  expect(screen.queryByRole("heading", { name: "Day 2 risk area" })).toBeNull();
  queryClient.clear();
});

it("retries unavailable guidance and identifies failed refreshes", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const transport = transportWith();
  const base = createTransport();
  let fail = true;
  transport.call.mockImplementation((command, args) => command === "get_spc_outlook" && fail
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- backend errors cross IPC as objects
    ? Promise.reject({ code: "OVERLAY_FETCH_FAILED", message: "SPC unavailable", retryable: false }) : command === "get_spc_outlook" ? Promise.resolve(current) : base.call(command, args));
  const { queryClient } = renderWithBackend(<SpcBriefing />, transport);
  await screen.findByRole("heading", { name: "Outlook Unavailable" });
  fail = false;
  await userEvent.click(screen.getByRole("button", { name: "Refresh Day 1 outlook" }));
  await screen.findByRole("heading", { name: "Slight Risk" });
  fail = true;
  await userEvent.click(screen.getByRole("button", { name: "Refresh Day 1 outlook" }));
  await screen.findByText("Refresh failed. Showing the last valid outlook.");
  expect(screen.getByRole("heading", { name: "Slight Risk" })).toBeTruthy();
  queryClient.clear();
});

it("rechecks the current UTC clock at midnight and hides guidance once its valid period ends", async () => {
  vi.restoreAllMocks(); vi.useFakeTimers(); vi.setSystemTime(now);
  const transport = transportWith();
  const { queryClient } = renderWithBackend(<SpcBriefing />, transport);
  await act(async () => { await vi.advanceTimersByTimeAsync(1); });
  expect(screen.getByRole("heading", { name: "Slight Risk" })).toBeTruthy();
  await act(async () => { await vi.advanceTimersByTimeAsync(5 * 60_000); });
  const requests = transport.call.mock.calls.filter(([command, args]) => command === "get_spc_outlook" && args?.day === 1 && args.product === "cat");
  expect(requests).toHaveLength(2);
  expect(requests[1]?.[1]?.validTime).toBe("2026-10-05T00:03:00Z");
  vi.setSystemTime(new Date("2026-10-05T12:00:00Z"));
  await act(async () => { window.dispatchEvent(new Event("focus")); await vi.advanceTimersByTimeAsync(1); });
  expect(screen.getByRole("heading", { name: "Outlook Unavailable" })).toBeTruthy();
  expect(within(screen.getByRole("group", { name: "SPC outlook product" })).getAllByRole("button")).toHaveLength(4);
  queryClient.clear();
});

it("renders the SPC discussion summary and expandable sections per day while staying clean when omitted", async () => {
  const base = createTransport();
  const transport = transportWith();
  transport.call.mockImplementation((command, args) => {
    if (command !== "get_spc_outlook") return base.call(command, args);
    const day = args?.day === 2 ? 2 : args?.day === 3 ? 3 : 1;
    return Promise.resolve({
      ...current,
      outlook: {
        ...current.outlook,
        ...(day === 3 ? {} : {
          discussion: {
            headline: `THERE IS A SLIGHT RISK ON DAY ${String(day)}`,
            summary: `Day ${String(day)} summary highlighting organized severe thunderstorms.`,
            sections: [
              { heading: day === 1 ? "Synopsis" : "Day 2 Overview", body: `Detailed Day ${String(day)} discussion paragraph.` },
              ...(day === 1 ? [{ heading: "Carolina Coast", body: "A separate area of thunderstorms is possible." }] : []),
            ],
            issued: "2026-10-04T12:50:00Z",
            sourceUrl: `https://www.spc.noaa.gov/products/outlook/day${String(day)}otlk.html`,
          },
        }),
      },
    });
  });
  const { queryClient } = renderWithBackend(<SpcBriefing />, transport);
  await screen.findByRole("heading", { name: "Forecast Discussion" });
  expect(screen.getByText(/there is a slight risk on day 1/i)).toBeTruthy();
  expect(screen.getByText("Day 1 summary highlighting organized severe thunderstorms.")).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Read Full Discussion", expanded: false }));
  expect(screen.getByRole("heading", { name: "Synopsis" })).toBeTruthy();
  expect(screen.getByRole("heading", { name: "Carolina Coast" })).toBeTruthy();
  expect(screen.queryByRole("group", { name: "Discussion sections" })).toBeNull();
  expect(screen.getByText("Detailed Day 1 discussion paragraph.")).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Day 2" }));
  await screen.findByText("Day 2 summary highlighting organized severe thunderstorms.");
  expect(screen.getByRole("heading", { name: "Day 2 Overview" })).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Day 3" }));
  await waitFor(() => { expect(screen.queryByRole("heading", { name: "Forecast Discussion" })).toBeNull(); });
  queryClient.clear();
});
