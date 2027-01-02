// @vitest-environment jsdom
import catalog from "@contracts/public/soundings/models.catalog.json";
import rawSummary from "@contracts/public/soundings/summary.example.json";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { renderWithBackend } from "../../test/backendHarness";
import { SoundingAnimationDialog } from "./SoundingAnimationDialog";
import { CompactSounding } from "./SourceFields";
import { forecastLabel } from "./soundingTime";

const anchors: HTMLButtonElement[] = [];
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  for (const anchor of anchors.splice(0)) anchor.remove();
});

function openAnimation(provider: string, name: string, forecastHour: number, compact = false) {
  const anchor = document.createElement("button");
  anchors.push(anchor);
  document.body.append(anchor);
  const summary = { ...parseSoundingSummary(rawSummary), kind: "model" as const, provider, model: name,
    latitude: 45, longitude: -75, runTime: "2026-10-04T00:00:00Z", forecastHour };
  return renderWithBackend(<CompactSounding value={compact}>
    <SoundingAnimationDialog anchor={anchor} summary={summary} choice="SFC" quality="hd"
      view={{ mode: "severe", edits: [] }} onClose={() => undefined} />
  </CompactSounding>, createTransport());
}

it.each(["gdps", "rdps", "ecmwf-ifs"])("lists the %s run and selects two frames when opened at the final hour", async (provider) => {
  const model = catalog.models.find((entry) => entry.key === provider);
  const finalHour = model?.maxForecastHours[0];
  const penultimate = model?.forecastHours.filter((hour) => hour < (finalHour ?? 0)).at(-1);
  if (model === undefined || finalHour === undefined || penultimate === undefined) throw new Error("Missing model run fixture");
  const { view, queryClient } = openAnimation(provider, model.label, finalHour);
  const last = await screen.findByRole<HTMLInputElement>("checkbox", { name: "Animate " + forecastLabel(finalHour) });
  expect(last.checked).toBe(true);
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Animate " + forecastLabel(penultimate) }).checked).toBe(true);
  expect(screen.getByText("2 / 12 selected")).toBeTruthy();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Prepare playback" }).disabled).toBe(false);
  const preview = screen.getByRole("region", { name: "Sounding animation preview" });
  expect(within(preview).getByText("2 frames · 1.5 s loop")).toBeTruthy();
  await userEvent.setup().click(last);
  expect(within(preview).queryByText(/s loop/)).toBeNull();
  view.unmount();
  queryClient.clear();
});

it("explains when an original model has no available frames", async () => {
  const { view, queryClient } = openAnimation("unknown-model", "Unknown model", 0);
  expect(await screen.findByText("The sounding’s model isn’t in the forecast catalog.")).toBeTruthy();
  expect(screen.queryByText("0 / 0 selected")).toBeNull();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Create GIF" }).disabled).toBe(true);
  view.unmount();
  queryClient.clear();
});

it("opens the compact frame list at the initial selection without moving keyboard focus", async () => {
  const model = catalog.models.find((entry) => entry.key === "gdps");
  const last = model?.maxForecastHours[0];
  if (!model || last === undefined) throw new Error("Missing model run fixture");
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
    return this.matches("label:has(input:checked)") ? 240 : 0;
  });
  const { view, queryClient } = openAnimation("gdps", model.label, last, true);
  const group = await screen.findByRole("group", { name: "Sounding frames to animate" });
  expect(group.scrollTop).toBe(240);
  expect(document.activeElement).toBe(screen.getByRole("dialog", { name: "Animate Sounding" }));
  expect(within(group).getAllByRole("checkbox", { checked: true })).toHaveLength(2);
  expect(screen.getByText("HD · Fixed axes · 1.5 s loop")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  expect(screen.getByRole("button", { name: "Close sounding animation" })).toBeTruthy();
  expect(screen.queryByRole("img")).toBeNull();
  view.unmount();
  queryClient.clear();
});

it("updates the compact loop duration and enables export only with enough frames", async () => {
  const user = userEvent.setup();
  const { view, queryClient } = openAnimation("gdps", "GDPS", 0, true);
  const group = await screen.findByRole("group", { name: "Sounding frames to animate" });
  const preview = screen.getByRole<HTMLButtonElement>("button", { name: "Preview" });
  const gif = screen.getByRole<HTMLButtonElement>("button", { name: "Create GIF" });
  const webp = screen.getByRole<HTMLButtonElement>("button", { name: "Create WebP" });
  await user.click(screen.getByRole("button", { name: "Clear selected frames" }));
  expect([preview, gif, webp].every((button) => button.disabled)).toBe(true);
  const [first, second] = within(group).getAllByRole("checkbox");
  if (!first || !second) throw new Error("Missing animation choices");
  await user.click(first);
  expect(gif.disabled).toBe(true);
  await user.click(second);
  expect([preview, gif, webp].every((button) => !button.disabled)).toBe(true);
  const timing = screen.getByRole("combobox", { name: "Time per sounding" });
  await user.click(timing);
  await user.keyboard("{Escape}");
  await waitFor(() => { expect(document.activeElement).toBe(timing); });
  await user.click(timing);
  await user.click(screen.getByRole("option", { name: "0.25 seconds" }));
  expect(screen.getByText("HD · Fixed axes · 0.5 s loop")).toBeTruthy();
  expect(document.activeElement).toBe(timing);
  view.unmount();
  queryClient.clear();
});
