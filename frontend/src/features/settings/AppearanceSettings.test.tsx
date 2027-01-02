// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { useUiStore } from "../../stores/uiStore";
import { SettingsView } from "./SettingsView";

afterEach(() => { cleanup(); useUiStore.setState(useUiStore.getInitialState(), true); });

it("returns focus to the compact section picker on dismissal and selection", async () => {
  const user = userEvent.setup();
  render(<SettingsView />);
  const picker = screen.getByRole("button", { name: "Sections" });
  await user.click(picker);
  expect(picker.getAttribute("aria-expanded")).toBe("true");
  await user.tab();
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(picker);
  expect(picker.getAttribute("aria-expanded")).toBe("false");
  expect(screen.getByRole("region", { name: "Appearance" })).toBeTruthy();
  await user.click(picker);
  await user.click(screen.getByRole("button", { name: "Units" }));
  expect(document.activeElement).toBe(picker);
  expect(picker.getAttribute("aria-expanded")).toBe("false");
  expect(screen.getByRole("region", { name: "Units" })).toBeTruthy();
});

it("applies native range input immediately and restores the UI scale alongside the theme", async () => {
  const user = userEvent.setup();
  render(<SettingsView />);
  const slider = screen.getByRole<HTMLInputElement>("slider", { name: "UI scale" });
  const reset = screen.getByRole<HTMLButtonElement>("button", { name: "Reset to 80%" });
  expect(slider).toMatchObject({ type: "range", min: "70", max: "125", step: "5", value: "80" });
  expect(reset.disabled).toBe(true);
  await user.click(screen.getByRole("radio", { name: "Dark A dimmed workspace" }));
  slider.focus();
  // jsdom does not perform the native range step for an arrow key.
  fireEvent.keyDown(slider, { key: "ArrowRight" });
  fireEvent.input(slider, { target: { value: "85" } });
  expect(useUiStore.getState().uiScale).toBe(85);
  expect(slider.getAttribute("aria-valuetext")).toBe("85%");
  fireEvent.keyUp(slider, { key: "ArrowRight" });
  const saved = localStorage.getItem("sharppy-workspace-ui") ?? "{}";
  expect(JSON.parse(saved)).toMatchObject({ state: { theme: "dark", uiScale: 85 } });
  await user.click(reset);
  expect(slider.value).toBe("80");
  expect(JSON.parse(localStorage.getItem("sharppy-workspace-ui") ?? "{}")).toMatchObject({ state: { theme: "dark", uiScale: 80 } });
  localStorage.setItem("sharppy-workspace-ui", saved);
  await act(async () => { await useUiStore.persist.rehydrate(); });
  expect(slider.value).toBe("85");
  expect(screen.getByText("85%")).toBeTruthy();
});

it("previews UI scale while dragging and saves only on captured release outside the track", () => {
  render(<SettingsView />);
  const slider = screen.getByRole<HTMLInputElement>("slider", { name: "UI scale" });
  const capture = vi.fn();
  slider.setPointerCapture = capture;
  const before = localStorage.getItem("sharppy-workspace-ui");
  fireEvent.pointerDown(slider, { pointerId: 7, button: 0 });
  expect(capture).toHaveBeenCalledWith(7);
  fireEvent.input(slider, { target: { value: "95" } });
  expect(screen.getByText("95%")).toBeTruthy();
  fireEvent.input(slider, { target: { value: "125" } });
  fireEvent.pointerUp(slider, { pointerId: 8 });
  expect(slider.getAttribute("aria-valuetext")).toBe("125%");
  expect(useUiStore.getState().uiScale).toBe(80);
  expect(localStorage.getItem("sharppy-workspace-ui")).toBe(before);
  fireEvent.pointerUp(slider, { pointerId: 7, clientX: 2000, clientY: -10 });
  expect(useUiStore.getState().uiScale).toBe(125);
  expect(JSON.parse(localStorage.getItem("sharppy-workspace-ui") ?? "{}")).toMatchObject({ state: { uiScale: 125 } });
});

it("discards a cancelled drag and resumes immediate UI scale changes", () => {
  render(<SettingsView />);
  const slider = screen.getByRole<HTMLInputElement>("slider", { name: "UI scale" });
  slider.setPointerCapture = vi.fn();
  fireEvent.pointerDown(slider, { pointerId: 2, button: 0 });
  fireEvent.input(slider, { target: { value: "110" } });
  fireEvent.pointerCancel(slider, { pointerId: 2 });
  expect(slider.value).toBe("80");
  expect(useUiStore.getState().uiScale).toBe(80);
  fireEvent.input(slider, { target: { value: "70" } });
  expect(useUiStore.getState().uiScale).toBe(70);
});

it("defaults missing or invalid saved scales and ignores invalid updates", () => {
  const { merge } = useUiStore.persist.getOptions();
  useUiStore.getState().setUiScale(100);
  for (const uiScale of [undefined, null, "90", 65, 130, 80.5, 83, NaN, Infinity]) {
    expect(merge?.({ theme: "light", uiScale }, useUiStore.getState())).toMatchObject({ theme: "light", uiScale: 80 });
    if (typeof uiScale === "number") useUiStore.getState().setUiScale(uiScale);
  }
  expect(useUiStore.getState().uiScale).toBe(100);
});

it("saves and restores the sounding display independently of the workspace theme", async () => {
  const user = userEvent.setup();
  render(<SettingsView />);
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "Sounding Dark" }).checked).toBe(true);
  await user.click(screen.getByRole("radio", { name: "Sounding Light" }));
  expect(useUiStore.getState()).toMatchObject({ theme: "system", soundingColorStyle: "inverted" });
  await user.click(screen.getByRole("radio", { name: "Sounding Protanopia" }));
  const saved = localStorage.getItem("sharppy-workspace-ui") ?? "{}";
  expect(JSON.parse(saved)).toMatchObject({ state: { soundingColorStyle: "protanopia" } });
  act(() => { useUiStore.setState({ soundingColorStyle: "standard" }); });
  // Restore the user's saved setting through the same hydration path used at startup.
  localStorage.setItem("sharppy-workspace-ui", saved);
  await act(async () => { await useUiStore.persist.rehydrate(); });
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "Sounding Protanopia" }).checked).toBe(true);
  const merge = useUiStore.persist.getOptions().merge;
  expect(merge?.({ soundingColorStyle: "broken" }, useUiStore.getState())).toMatchObject({ soundingColorStyle: "standard" });
});

it("shares the new playback speeds across Settings and navigation", async () => {
  const user = userEvent.setup();
  render(<SettingsView />);
  await user.click(screen.getByRole("button", { name: "Playback" }));
  await user.click(screen.getByRole("radio", { name: "3×" }));
  expect(useUiStore.getState().speed).toBe(3);
  await user.click(screen.getByRole("radio", { name: "4×" }));
  expect(useUiStore.getState().speed).toBe(4);
  await user.click(screen.getByRole("radio", { name: "5×" }));
  expect(useUiStore.getState().speed).toBe(5);
  await user.click(screen.getByRole("radio", { name: "6×" }));
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "6×" }).checked).toBe(true);
  expect(useUiStore.getState().speed).toBe(6);
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  await user.click(screen.getByRole("button", { name: "Playback" }));
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "6×" }).checked).toBe(true);
});
