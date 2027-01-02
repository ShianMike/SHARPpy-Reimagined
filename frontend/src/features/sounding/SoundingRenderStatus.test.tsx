// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { SoundingRenderStatus, type SoundingRenderPhase } from "./SoundingRenderStatus";

afterEach(cleanup);

it.each<[SoundingRenderPhase, boolean, string]>([
  ["initial", false, "Drawing Skew-T and hodograph"],
  ["recalculating", true, "Recalculating edited levels"],
  ["updating", true, "Redrawing sounding"],
  ["refining", true, "Adding map locator"],
])("keeps one %s status local to the chart", (phase, overImage, message) => {
  const { container } = render(<SoundingRenderStatus phase={phase} overImage={overImage} />);
  const status = screen.getByRole("status");
  expect(container.contains(status)).toBe(true);
  expect(status.getAttribute("data-feedback")).toBe("loading");
  expect(status.getAttribute("data-phase")).toBe(phase);
  expect(status.hasAttribute("data-chart-overlay")).toBe(overImage);
  expect(status.textContent).toBe(message);
  expect(status.querySelector("svg[aria-hidden='true']")).not.toBeNull();
});

it("identifies the requested sounding only while the chart is empty", () => {
  const { rerender } = render(<SoundingRenderStatus title="72202 Miami" phase="initial" overImage={false} />);
  expect(screen.getByRole("status").textContent).toContain("72202 Miami");
  rerender(<SoundingRenderStatus title="72202 Miami" phase="updating" overImage />);
  expect(screen.getByRole("status").textContent).toBe("Redrawing sounding");
});

it("updates in place and never overlays a replacement viewer from a hidden workspace", () => {
  const viewer = (hidden: boolean, phase: SoundingRenderPhase) => <section hidden={hidden}>
    <SoundingRenderStatus phase={phase} overImage={phase !== "initial"} />
  </section>;
  const { rerender } = render(viewer(false, "initial"));
  const initial = screen.getByRole("status");
  rerender(viewer(false, "refining"));
  expect(screen.getByRole("status")).toBe(initial);
  expect(initial.textContent).toBe("Adding map locator");
  rerender(<>{viewer(true, "refining")}{viewer(false, "recalculating")}</>);
  expect(screen.getByRole("status").textContent).toBe("Recalculating edited levels");
  rerender(viewer(true, "refining"));
  expect(screen.queryByRole("status")).toBeNull();
});
