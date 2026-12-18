// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Popover, type PopoverCloseReason } from "./Popover";
import { focusables } from "./popoverFocus";
import { useUiStore } from "../stores/uiStore";

afterEach(() => {
  cleanup();
  useUiStore.setState({ popupPositions: {} });
});

function BodyAnchored({ initialFocus = "container", disabledAutoFocus = false, movable = false, unframed = false, id, onClose }: {
  initialFocus?: "first" | "container" | "none";
  disabledAutoFocus?: boolean;
  movable?: boolean;
  unframed?: boolean;
  id?: string;
  onClose: (reason: PopoverCloseReason) => void;
}): ReactNode {
  const [open, setOpen] = useState(true);
  const [anchor] = useState<HTMLElement>(() => document.body);
  return (
    <Popover
      {...(id === undefined ? {} : { id })}
      open={open}
      anchor={anchor}
      role="dialog"
      label="Release highlights"
      initialFocus={initialFocus}
      movable={movable}
      unframed={unframed}
      backdrop
      onClose={(reason) => {
        onClose(reason);
        setOpen(false);
      }}
    >
      {movable ? <header data-popover-drag><button type="button" data-popover-move>Move popup</button></header> : null}
      <button type="button" data-autofocus disabled={disabledAutoFocus}>Busy action</button>
      <details>
        <summary>Details</summary>
        <p>Diagnostic detail</p>
      </details>
      <div hidden><button type="button">Hidden button</button></div>
      <div style={{ display: "none" }}><button type="button">Collapsed button</button></div>
      <button type="button">Done</button>
    </Popover>
  );
}

describe("Popover focus & dismissal edge cases", () => {
  it("closes on outside click and Escape even when anchored to document.body", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<BodyAnchored onClose={onClose} />);
    expect(screen.getByRole("dialog", { name: "Release highlights" })).toBeTruthy();

    await user.pointer({ keys: "[MouseLeft]", target: document.body });
    expect(onClose).toHaveBeenCalledWith("outside");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("closes on Escape when focus falls outside the portal onto document.body", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<BodyAnchored initialFocus="none" onClose={onClose} />);
    expect(screen.getByRole("dialog", { name: "Release highlights" })).toBeTruthy();
    expect(document.activeElement).toBe(document.body);

    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledWith("escape");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("skips disabled autofocus and hidden controls while allowing Tab onto details summary", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<BodyAnchored initialFocus="first" disabledAutoFocus onClose={onClose} />);
    const dialog = screen.getByRole("dialog", { name: "Release highlights" });
    const summary = screen.getByText("Details");
    const closedDetails = document.createElement("details");
    const hiddenInsideDetails = document.createElement("button");
    hiddenInsideDetails.type = "button";
    hiddenInsideDetails.textContent = "Inside closed details";
    closedDetails.append(hiddenInsideDetails);
    dialog.append(closedDetails);
    expect(focusables(dialog).map((el) => el.textContent)).toEqual(["Details", "Done"]);
    expect(document.activeElement).toBe(summary);
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Done" }));
    await user.tab();
    expect(onClose).toHaveBeenCalledWith("tab");
  });

  it("clears persisted popupPositions on Home even when movable and unframed", async () => {
    const user = userEvent.setup();
    useUiStore.getState().setPopupPosition("unframed-picker", { x: 120, y: 140 });
    render(<BodyAnchored id="unframed-picker" initialFocus="first" movable unframed onClose={vi.fn()} />);
    screen.getByRole("button", { name: "Move popup" }).focus();
    await user.keyboard("{Home}");
    expect(useUiStore.getState().popupPositions["unframed-picker"]).toBeNull();
  });
});
