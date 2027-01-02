// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { PanelIssue } from "../panelScene";
import { PanelFeedback } from "./PanelFeedback";

afterEach(cleanup);

it("offers separate layer retries, preserves scan age, and removes the notice after recovery", () => {
  const radar: PanelIssue = { layer: "radar", title: "KENX radar", detail: "Image request failed.", busy: false, retry: vi.fn() };
  const satellite: PanelIssue = { layer: "satellite", title: "Satellite", detail: "Image request failed. Showing 2026-12-29 02Z.", busy: false, retry: vi.fn() };
  const panel = (issues: PanelIssue[]) => <PanelFeedback panel={0} layout={1} stopped={false} issues={issues} />;
  const { rerender } = render(panel([radar, satellite]));
  expect(screen.getByRole("alert").textContent).not.toContain("Panel 1");
  expect(screen.getByText(/Showing 2026-12-29 02Z/u)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Retry KENX radar" }));
  expect(radar.retry).toHaveBeenCalledTimes(1);
  expect(satellite.retry).not.toHaveBeenCalled();
  rerender(panel([{ ...radar, busy: true }]));
  const inFlight = screen.getByRole<HTMLButtonElement>("button", { name: "Retry KENX radar" });
  expect(inFlight.disabled).toBe(true);
  expect(inFlight.getAttribute("aria-busy")).toBe("true");
  rerender(panel([]));
  expect(screen.queryByRole("alert")).toBeNull();
});

it("labels split panels and gives a stopped renderer priority over layer failures", () => {
  const issues: PanelIssue[] = [{ layer: "alerts", title: "NWS update failed", busy: false, retry: vi.fn() }];
  const { rerender } = render(<PanelFeedback panel={1} layout={2} stopped={false} issues={issues} />);
  expect(screen.getByText("Panel 2")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Retry NWS alerts" })).toBeTruthy();
  rerender(<PanelFeedback panel={1} layout={2} stopped issues={issues} />);
  expect(screen.getByRole("button", { name: "Reload maps" })).toBeTruthy();
  expect(screen.queryByText("NWS update failed")).toBeNull();
});
