// @vitest-environment jsdom
import summaryExample from "@contracts/public/soundings/summary.example.json";
import viewExample from "@contracts/public/soundings/view.example.json";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { useSoundingStore } from "../../stores/soundingStore";
import { renderWithBackend } from "../../test/backendHarness";
import { SoundingImage } from "./SoundingImage";
import { useObjectUrl } from "./soundingQueries";

const response = () => ({
  ...structuredClone(viewExample),
  width: 3260,
  height: 2198,
  image: btoa(String.fromCharCode(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13)),
});

beforeEach(() => {
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: vi.fn(() => "blob:fixture-url") });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: vi.fn() });
});

afterEach(() => {
  cleanup();
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

async function beginPointDrag() {
  const base = createTransport();
  const requests: unknown[] = [];
  const next = response();
  renderWithBackend(<SoundingImage soundingId="fixture" choice="MU" title="Drag test" />, {
    ...base,
    call: (command, args) => {
      if (command === "render_sounding_view") {
        requests.push(args?.view);
        return Promise.resolve(next);
      }
      return base.call(command, args);
    },
  });
  const image = await screen.findByTestId("sounding-image");
  const frame = image.parentElement as HTMLElement;
  const bounds = { left: 0, top: 0, width: 1000, height: 600 };
  vi.spyOn(frame, "getBoundingClientRect").mockReturnValue(bounds as DOMRect);
  frame.setPointerCapture = vi.fn();
  frame.hasPointerCapture = () => false;

  await userEvent.click(screen.getByRole("button", { name: "Edit profile" }));
  const targetPoint = next.points[0];
  if (targetPoint === undefined) throw new Error("Fixture needs editable point");
  fireEvent.pointerDown(frame, { button: 0, clientX: targetPoint.x * bounds.width, clientY: targetPoint.y * bounds.height });
  fireEvent.pointerMove(frame, { buttons: 1, clientX: targetPoint.x * bounds.width + 40, clientY: targetPoint.y * bounds.height + 20 });
  return { frame, targetPoint, bounds, requests };
}

it("commits the release coordinates even when the preview stops short", async () => {
  const { frame, targetPoint, requests } = await beginPointDrag();
  fireEvent.pointerUp(frame, { clientX: 800, clientY: 300 });
  await waitFor(() => {
    expect(requests.at(-1)).toMatchObject({ drag: { target: targetPoint.id, x: 0.8, y: 0.5 } });
  });
});

it("keeps the drag with the original pointer through another pointer's release or cancellation", async () => {
  const { frame, targetPoint, requests } = await beginPointDrag();
  fireEvent.pointerDown(frame, { pointerId: 9, button: 0, clientX: targetPoint.x * 1000, clientY: targetPoint.y * 600 });
  fireEvent.pointerUp(frame, { pointerId: 9, clientX: 450, clientY: 420 });
  fireEvent.pointerCancel(frame, { pointerId: 9 });
  fireEvent.lostPointerCapture(frame, { pointerId: 9 });
  fireEvent.pointerUp(frame, { clientX: 800, clientY: 300 });
  await waitFor(() => {
    expect(requests.at(-1)).toMatchObject({ drag: { target: targetPoint.id, x: 0.8, y: 0.5 } });
  });
  expect(requests).toHaveLength(2);
});

it("cancels an in-flight point drag on Escape so releasing pointer does not commit an edit", async () => {
  const { frame, targetPoint, bounds, requests } = await beginPointDrag();
  fireEvent.keyDown(frame, { key: "Escape" });
  fireEvent.pointerUp(frame, { clientX: targetPoint.x * bounds.width + 40, clientY: targetPoint.y * bounds.height + 20 });
  await Promise.resolve();
  expect(requests).toHaveLength(1);
});

it("does not revoke an active ObjectURL when remounted before the pending release timer runs", () => {
  vi.useFakeTimers();
  const create = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:shared");
  const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
  const blob = new Blob(["png"]);
  function Viewer({ file }: { file: Blob | undefined }) {
    const url = useObjectUrl(file);
    return <span data-url={url ?? "none"} />;
  }
  const first = render(<Viewer file={blob} />);
  expect(first.container.firstElementChild?.getAttribute("data-url")).toBe("blob:shared");
  first.rerender(<Viewer file={undefined} />);
  first.rerender(<Viewer file={blob} />);
  act(() => { vi.runAllTimers(); });
  expect(revoke).not.toHaveBeenCalled();
  expect(create).toHaveBeenCalledOnce();
  first.unmount();
  act(() => { vi.runAllTimers(); });
  expect(revoke).toHaveBeenCalledExactlyOnceWith("blob:shared");
});

it("prevents Ctrl+Z inside a portalled dialog from mutating sounding edit history", async () => {
  useSoundingStore.getState().add(parseSoundingSummary({ ...summaryExample, soundingId: "fixture" }));
  useSoundingStore.getState().setView("fixture", { history: [[], [{ index: 0, values: { tmpc: 20 } }]], cursor: 1, options: {} });
  const base = createTransport();
  renderWithBackend(<SoundingImage soundingId="fixture" choice="MU" title="Portal undo guard" />, {
    ...base,
    call: (command, args) => command === "render_sounding_view" ? Promise.resolve(response()) : base.call(command, args),
  });
  await screen.findByTestId("sounding-image");
  const popover = document.createElement("div");
  popover.setAttribute("data-popover", "true");
  const button = document.createElement("button");
  popover.append(button);
  screen.getByTestId("sounding-stage").append(popover);
  await waitFor(() => { expect(useSoundingStore.getState().views.fixture?.cursor).toBe(1); });
  fireEvent.keyDown(button, { key: "z", ctrlKey: true });
  expect(useSoundingStore.getState().views.fixture?.cursor).toBe(1);
});
