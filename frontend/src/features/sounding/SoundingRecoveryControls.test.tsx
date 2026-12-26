// @vitest-environment jsdom
import summaryFixture from "@contracts/public/soundings/summary.example.json";
import multiTimeFixture from "@contracts/public/soundings/summary.multi-time.json";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { useSoundingRecoveryStore } from "../../stores/soundingRecoveryStore";
import { useUiStore } from "../../stores/uiStore";
import { SoundingRecoveryPrompt, SoundingRecoveryStatus } from "./SoundingRecoveryControls";

afterEach(() => { cleanup(); useSoundingRecoveryStore.setState(useSoundingRecoveryStore.getInitialState(), true); useUiStore.setState({ whatsNewOpen: false }); });
it("previews a single station and valid time without the session metadata", () => {
  const observed = parseSoundingSummary({
    ...summaryFixture, kind: "observed", stationId: "72202", stationName: "Miami, Fl, Usa",
    title: "72202 Miami, Fl, Usa", providerName: "University of Wyoming Upper Air Archive",
    validTime: "2026-12-26T00:00:00Z", fileName: null, model: null, runTime: null,
  });
  const discard = vi.fn(() => Promise.resolve());
  useSoundingRecoveryStore.setState({ status: "idle", prompt: true, discard, previous: {
    version: 1, savedAt: 1, open: [observed], activeId: observed.soundingId,
    mode: "severe", choice: "MU", views: {}, timeIndices: {},
  } });
  render(<SoundingRecoveryPrompt />);
  const dialog = screen.getByRole("dialog", { name: "Restore sounding?" });
  expect(within(dialog).getByText("Miami, FL, USA").title).toBe(observed.title);
  expect(within(dialog).getByText("2026-12-26 00Z")).toBeTruthy();
  expect(dialog.textContent).not.toMatch(/Wyoming|Severe view|Last viewed|Saved|Valid time/);
  expect(dialog.querySelector("details")).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Not now" }));
  fireEvent.click(screen.getByRole("button", { name: "Discard copy" }));
  expect(discard).toHaveBeenCalledOnce();
});

it("offers restoration, preserves a deferred session, and reopens the prompt from sounding controls", () => {
  const restore = vi.fn(() => {
    useSoundingRecoveryStore.setState({ status: "restoring", message: "Reopening saved profiles…" });
    return Promise.resolve();
  });
  const discard = vi.fn(() => Promise.resolve());
  const multiTime = parseSoundingSummary(multiTimeFixture);
  const undated = parseSoundingSummary({ ...summaryFixture, validTime: null });
  useSoundingRecoveryStore.setState({ status: "idle", prompt: true, restore, discard, previous: {
    version: 1, savedAt: 1, open: [undated, multiTime], activeId: multiTime.soundingId,
    mode: "winter", choice: "MU", views: {}, timeIndices: { [multiTime.soundingId]: 2 },
  } });
  useUiStore.setState({ whatsNewOpen: true });
  const { container } = render(<><SoundingRecoveryPrompt /><SoundingRecoveryStatus /></>);
  const footer = within(container);
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => { useUiStore.setState({ whatsNewOpen: false }); });
  const dialog = screen.getByRole("dialog", { name: "Restore 2 soundings?" });
  const preview = within(dialog).getByText("2026-06-25 08Z");
  expect(preview.closest("summary")).toBeTruthy();
  expect(preview.closest("details")?.open).toBe(false);
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Not now" }));
  fireEvent.click(preview);
  expect(within(dialog).getByText("Undated").closest("details")?.open).toBe(true);
  expect(within(dialog).getByText(undated.title)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Not now" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(useSoundingRecoveryStore.getState().previous).not.toBeNull();
  expect(footer.getByRole("button", { name: "Restore previous session" })).toBeTruthy();
  expect(footer.queryByRole("status")).toBeNull();
  act(() => { useSoundingRecoveryStore.setState({ status: "saved" }); });
  expect(footer.getByRole("status").textContent).toBe("Current session saved");
  fireEvent.click(footer.getByRole("button", { name: "Restore previous session" }));
  fireEvent.click(screen.getByRole("button", { name: "Restore" }));
  expect(restore).toHaveBeenCalledOnce();
  expect(discard).not.toHaveBeenCalled();
  expect(footer.getByRole("status").textContent).toBe("Restoring session…");
});
it("shows only one live status line as autosave starts and saves the session", () => {
  const { container } = render(<SoundingRecoveryStatus />);
  const transitions = [
    ["starting", "Starting autosave…"],
    ["idle", "Autosave on"],
    ["saving", "Saving session…"],
    ["saved", "Session saved locally"],
  ] as const;

  for (const [status, label] of transitions) {
    act(() => { useSoundingRecoveryStore.setState({ status }); });
    expect(screen.getByRole("status").textContent).toBe(label);
    expect(container.textContent).toBe(label);
  }
});
it("reports failed saves without claiming the current session is protected", () => {
  const retrySave = vi.fn();
  useSoundingRecoveryStore.setState({ status: "error", message: "Storage full", retrySave });
  render(<SoundingRecoveryStatus />);
  expect(screen.getByText("Storage full")).toBeTruthy();
  expect(screen.queryByText("Session saved locally")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Retry recovery save" }));
  expect(retrySave).toHaveBeenCalledOnce();
});
