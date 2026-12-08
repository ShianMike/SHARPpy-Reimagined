// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { parseBackendError } from "../../lib/contracts/errors";
import type { AnyBackendError } from "../../types/contracts";
import { BackendErrorNotice } from "./BackendErrorNotice";
import { errorSourceLine, errorTitle } from "./errorPresentation";

const fixtures = import.meta.glob<unknown>("@contracts/public/errors/*.json", { eager: true, import: "default" });
const LOG = "C:\\logs\\sharppy-reimagined.log";

function publicErrors(): AnyBackendError[] {
  return Object.values(fixtures).map((raw) => {
    const parsed = parseBackendError(raw);
    if (parsed === null) {
      throw new Error("a public error fixture did not parse");
    }
    return parsed;
  });
}

afterEach(() => {
  cleanup();
});

describe("BackendErrorNotice", () => {
  const errors = publicErrors();
  const actionCases = [
    ["PYTHON_NOT_FOUND", null, false],
    ["BRIDGE_TIMEOUT", /^Reload/, false],
    ["BRIDGE_UNAVAILABLE", "Restart service", false],
    ["BRIDGE_PROTOCOL", "Restart service", true],
    ["INVALID_ARGUMENT", null, false],
    ["INTERNAL", null, true],
    ["RENDER_FAILED", /^Redraw/, true],
  ] as const;

  it.each(actionCases)("offers the recovery actions for %s", (code, action, showsLog) => {
    const error = errors.find((item) => item.code === code);
    if (error === undefined) throw new Error("Missing public error fixture: " + code);
    render(<BackendErrorNotice error={error} onRetry={vi.fn()} onRestart={vi.fn()} logFile={LOG} />);
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain(error.message);
    if (action === null) expect(screen.queryByRole("button")).toBeNull();
    else expect(screen.getByRole("button", { name: action })).toBeTruthy();
    expect(screen.queryByTestId("error-log-path") !== null).toBe(showsLog);
    if (code === "PYTHON_NOT_FOUND") expect(alert.textContent).toContain("SHARPPY_PYTHON");
    expect(alert.querySelector("details")?.open).toBe(false);
  });

  it("keeps provider diagnostics in a closed disclosure", async () => {
    const [catalogue] = publicErrors().filter((error) => error.code === "CATALOG_UNAVAILABLE");
    expect(catalogue).toBeDefined();
    if (catalogue === undefined) {
      return;
    }
    render(<BackendErrorNotice error={catalogue} onRetry={vi.fn()} onRestart={vi.fn()} logFile={null} />);
    const text = screen.getByRole("alert").textContent;
    expect(text).toContain("Stations unavailable");
    expect(text).toContain("Python backend, bundled UWyo station catalogue");
    expect(errorSourceLine(undefined)).toBeNull();
    const details = screen.getByRole("alert").querySelector("details");
    expect(details?.open).toBe(false);
    await userEvent.click(screen.getByText("Details", { exact: true }));
    expect(details?.open).toBe(true);
    expect(errorTitle({ operation: "something_new" })).toBe("Weather request failed");
  });

  it.each([undefined, "something_new", "__proto__"])("uses the generic title for unknown operation %s", (operation) => {
    expect(errorTitle(operation === undefined ? undefined : { operation })).toBe("Weather request failed");
  });

  it("calls onRetry and onRestart, and shows the log path when it is known", async () => {
    const onRetry = vi.fn();
    const onRestart = vi.fn();
    const crashed: AnyBackendError = { code: "BRIDGE_CRASHED", message: "stopped", retryable: true };
    const { rerender } = render(<BackendErrorNotice error={crashed} onRetry={onRetry} onRestart={onRestart} logFile={LOG} />);
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalledTimes(1);
    rerender(<BackendErrorNotice error={crashed} onRetry={onRetry} onRestart={onRestart} logFile={LOG} busy />);
    const retrying = screen.getByRole<HTMLButtonElement>("button", { name: "Retrying…" });
    expect(retrying.disabled).toBe(true);
    expect(retrying.getAttribute("aria-busy")).toBe("true");
    await userEvent.click(retrying);
    expect(onRetry).toHaveBeenCalledTimes(1);
    const unavailable: AnyBackendError = { code: "BRIDGE_UNAVAILABLE", message: "paused", retryable: false };
    rerender(<BackendErrorNotice error={unavailable} onRetry={onRetry} onRestart={onRestart} logFile={LOG} />);
    await userEvent.click(screen.getByRole("button", { name: "Restart service" }));
    expect(onRestart).toHaveBeenCalledTimes(1);
    rerender(<BackendErrorNotice error={unavailable} onRetry={onRetry} onRestart={onRestart} logFile={LOG} busy />);
    const restarting = screen.getByRole<HTMLButtonElement>("button", { name: "Restarting…" });
    expect(restarting.disabled).toBe(true);
    expect(restarting.getAttribute("aria-busy")).toBe("true");
    const internal: AnyBackendError = { code: "INTERNAL", message: "went wrong", retryable: false };
    rerender(<BackendErrorNotice error={internal} onRetry={onRetry} onRestart={onRestart} logFile={LOG} />);
    expect(screen.getByTestId("error-log-path").textContent).toBe(`Log: ${LOG}`);
    rerender(<BackendErrorNotice error={internal} onRetry={onRetry} onRestart={onRestart} logFile={null} />);
    expect(screen.getByTestId("error-log-path").textContent).toBe("Recorded in Logs.");
  });

  it("uses the caller's operation when a producer supplies the wrong context", async () => {
    const failure: AnyBackendError = { code: "FIELD_FETCH_FAILED", retryable: true, message: "Connection timed out.",
      context: { operation: "get_backend_health", provider: "python-bridge", resource: "HRRR F006" } };
    const retry = vi.fn();
    render(<BackendErrorNotice error={failure} operation="get_field_contours" onRetry={retry} onRestart={vi.fn()} logFile={null} />);
    expect(screen.getByRole("alert").textContent).toContain("Map contours unavailable");
    expect(screen.getByRole("alert").querySelector("details")?.open).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Retry contours" }));
    expect(retry).toHaveBeenCalledOnce();
    await userEvent.click(screen.getByText("Details", { exact: true }));
    expect(screen.getByRole("alert").textContent).toContain("HRRR F006");
  });

  it.each([
    ["Composite reflectivity request failed: HTTP 503.", "The data provider is unavailable (HTTP 503). Try again shortly."],
    ["Could not download scan: HTTP 404.", "The provider has no data at this address (HTTP 404). Choose another time or run."],
    ["Connection timed out after 45 seconds.", "The data request timed out. Try again."],
    ["The scan has an unsupported projection.", "The scan has an unsupported projection."],
  ])("keeps the provider's original reason in Details: %s", async (original, summary) => {
    const failure: AnyBackendError = { code: "OVERLAY_FETCH_FAILED", retryable: true, message: original, context: { operation: "get_radar_frame" } };
    render(<BackendErrorNotice error={failure} onRetry={vi.fn()} onRestart={vi.fn()} logFile={null} />);
    expect(screen.getByText(summary)).toBeTruthy();
    const details = screen.getByRole("alert").querySelector("details");
    expect(details?.open).toBe(false);
    await userEvent.click(screen.getByText("Details", { exact: true }));
    expect(details?.open).toBe(true);
    expect(screen.getByRole("alert").textContent).toContain(original);
    expect(screen.getByRole("button", { name: "Retry radar" })).toBeTruthy();
  });
});
