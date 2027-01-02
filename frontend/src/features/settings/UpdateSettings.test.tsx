// @vitest-environment jsdom
import { Update, type DownloadEvent } from "@tauri-apps/plugin-updater";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { version } from "../../../package.json";
import releaseNotes from "../../../release-notes.json";
import { useAppStore } from "../../stores/appStore";
import { useLogStore } from "../../stores/logStore";
import { PREFERENCES_KEY } from "../../stores/preferences";
import { useUpdateStore } from "../../stores/updateStore";
import { useUiStore } from "../../stores/uiStore";
import { UpdateSettings } from "./UpdateSettings";
import { UpdateInstallReview } from "./UpdateInstallReview";
import { useSoundingStore } from "../../stores/soundingStore";
import { PointEditor } from "../sounding/PointEditor";

const { check, openReleases } = vi.hoisted(() => ({
  check: vi.fn<() => Promise<Update | null>>(),
  openReleases: vi.fn<() => Promise<void>>(),
}));
vi.mock("../../lib/backend/tauriTransport", () => ({ checkForUpdates: check, openUpdateReleases: openReleases }));

function SettingsWithReview() {
  const review = useUpdateStore((state) => state.installReview);
  return <><UpdateSettings />{review === null ? null : <UpdateInstallReview />}</>;
}

function availableUpdate() {
  const update = new Update({ rid: 1, currentVersion: version, version: "3.4.2", body: "New map tools", rawJson: {} });
  return { update,
    close: vi.spyOn(update, "close").mockResolvedValue(),
    download: vi.spyOn(update, "download").mockResolvedValue(),
    install: vi.spyOn(update, "install").mockResolvedValue(),
  };
}

beforeEach(() => {
  useUpdateStore.setState(useUpdateStore.getInitialState(), true);
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  useLogStore.getState().clear();
  useUiStore.setState({ whatsNewOpen: false });
  localStorage.removeItem(PREFERENCES_KEY);
  check.mockReset();
  openReleases.mockReset();
  useAppStore.setState({ platform: "windows" });
});
afterEach(() => { cleanup(); useAppStore.setState({ platform: "browser" }); vi.restoreAllMocks(); });

it("shows a newer version and downloads only after an explicit install click, preserving preferences", async () => {
  const { update, download, install } = availableUpdate();
  let progress: ((event: DownloadEvent) => void) | undefined;
  let finish: (() => void) | undefined;
  download.mockImplementation((handler) => {
    progress = handler;
    return new Promise<void>((resolve) => { finish = resolve; });
  });
  check.mockResolvedValue(update);
  const view = render(<SettingsWithReview />);
  expect(screen.getByText(`Current version: ${version}`)).toBeTruthy();
  expect(screen.getByRole("status").textContent).toContain("Checks at 00:00 and 12:00 UTC, or when next opened online. You choose when to install.");
  expect(check).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  await screen.findByText("Version 3.4.2 is available");
  expect(download).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Install update" }));
  expect(screen.getByRole("dialog", { name: "Install app update?" })).toBeTruthy();
  expect(download).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Install update & restart" }));
  act(() => {
    progress?.({ event: "Started", data: { contentLength: 100 } });
    progress?.({ event: "Progress", data: { chunkLength: 25 } });
  });
  expect(screen.getByRole("progressbar").getAttribute("value")).toBe("25");
  expect(screen.getByText("25%")).toBeTruthy();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Check for updates" }).disabled).toBe(true);
  // Navigation must not cancel the download or allow a second installation.
  view.unmount();
  render(<SettingsWithReview />);
  expect(screen.getByText("25%")).toBeTruthy();
  await useUpdateStore.getState().check();
  useUpdateStore.getState().install();
  expect(check).toHaveBeenCalledTimes(1);
  expect(download).toHaveBeenCalledTimes(1);
  expect(install).not.toHaveBeenCalled();
  await act(async () => { finish?.(); await Promise.resolve(); });
  await waitFor(() => { expect(install).toHaveBeenCalledOnce(); });
  expect(localStorage.getItem(PREFERENCES_KEY)).not.toBeNull();
  expect(screen.getByText("Installing update…")).toBeTruthy();
});

it("reports up to date, closes an unused update on recheck, and allows retry after a failed check", async () => {
  const { update, close } = availableUpdate();
  check.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(update).mockResolvedValueOnce(null);
  render(<SettingsWithReview />);
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  await screen.findByRole("alert");
  expect(screen.queryByText("You’re up to date")).toBeNull();
  expect(useLogStore.getState().entries[0]?.detail).toContain("offline");
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  await screen.findByText("Version 3.4.2 is available");
  close.mockRejectedValueOnce(new Error("resource already closed"));
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  await screen.findByText("You’re up to date");
  expect(close).toHaveBeenCalledOnce();
  expect(screen.queryByRole("button", { name: "Install update" })).toBeNull();
});

it("does not install a failed or unverified download and can retry with an unknown download size", async () => {
  const { update, download, install } = availableUpdate();
  download.mockRejectedValueOnce(new Error("signature verification failed"));
  check.mockResolvedValue(update);
  render(<SettingsWithReview />);
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  await screen.findByText("Version 3.4.2 is available");
  fireEvent.click(screen.getByRole("button", { name: "Install update" }));
  fireEvent.click(screen.getByRole("button", { name: "Install update & restart" }));
  await screen.findByRole("alert");
  expect(install).not.toHaveBeenCalled();
  expect(localStorage.getItem(PREFERENCES_KEY)).toBeNull();
  let finish: (() => void) | undefined;
  download.mockImplementation((progress) => {
    progress?.({ event: "Started", data: {} });
    return new Promise<void>((resolve) => { finish = resolve; });
  });
  fireEvent.click(screen.getByRole("button", { name: "Retry update" }));
  fireEvent.click(screen.getByRole("button", { name: "Install update & restart" }));
  expect(screen.getByRole("progressbar").hasAttribute("value")).toBe(false);
  await act(async () => { finish?.(); await Promise.resolve(); });
  await waitFor(() => { expect(install).toHaveBeenCalledOnce(); });
});

it("reviews inputs typed during download before installation even when they have not been applied", async () => {
  const { update, download, install } = availableUpdate();
  useUpdateStore.setState({ status: "available", update });
  let finish: (() => void) | undefined;
  download.mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
  render(<><PointEditor point={{ id: "tmpc:0", label: "Temperature", x: 0.5, y: 0.5,
    values: [{ key: "tmpc", label: "Temperature", value: 20, original: 20, unit: "°C", min: -100, max: 60 }] }}
    busy={false} onApply={() => undefined} /><SettingsWithReview /></>);
  fireEvent.click(screen.getByRole("button", { name: "Install update" }));
  fireEvent.click(screen.getByRole("button", { name: "Install update & restart" }));
  const input = screen.getByRole<HTMLInputElement>("spinbutton", { name: "Temperature °C" });
  fireEvent.change(input, { target: { value: "27" } });
  await act(async () => { finish?.(); await Promise.resolve(); });
  expect(install).not.toHaveBeenCalled();
  expect(screen.getByRole("dialog", { name: "Discard sounding work and update?" })).toBeTruthy();
  expect(screen.getByText(/Local sounding work changed during the download/u)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(input.value).toBe("27");
  expect(useSoundingStore.getState().views).toEqual({});
});

it("explains the desktop requirement in the browser without contacting an update server", () => {
  useAppStore.setState({ platform: "browser" });
  render(<UpdateSettings />);
  expect(screen.getByRole("status").textContent).toContain("The Windows app checks at 00:00 and 12:00 UTC, or when next opened online. You choose when to install.");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Check for updates" }).disabled).toBe(true);
  expect(check).not.toHaveBeenCalled();
  expect(screen.getByRole("heading", { name: `What’s New in ${version}` })).toBeTruthy();
  expect(screen.getByText(releaseNotes[version as keyof typeof releaseNotes].summary)).toBeTruthy();
  for (const item of releaseNotes[version as keyof typeof releaseNotes].highlights) {
    expect(screen.queryByText(item.description)).toBeNull();
  }
  fireEvent.click(screen.getByRole("button", { name: "View highlights" }));
  expect(useUiStore.getState().whatsNewOpen).toBe(true);
});

it.each([
  { platform: "linux", instructions: ["Linux x64 .deb", "portable AppImage if available", "make it executable"] },
  { platform: "macos", instructions: ["macOS .dmg"] },
] as const)("explains manual updates and opens GitHub Releases on $platform", async ({ platform, instructions }) => {
  useAppStore.setState({ platform });
  openReleases.mockResolvedValue(undefined);
  render(<UpdateSettings />);
  const status = screen.getByRole("status").textContent;
  expect(status).toContain("Manual updates");
  for (const instruction of instructions) expect(status).toContain(instruction);
  expect(screen.queryByRole("button", { name: "Check for updates" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Install update" })).toBeNull();
  expect(screen.getByRole("heading", { name: `What’s New in ${version}` })).toBeTruthy();
  const releases = screen.getByRole("link", { name: "GitHub Releases" });
  expect(releases.getAttribute("href")).toBe("https://github.com/ShianMike/SHARPpy-Reimagined/releases");
  fireEvent.click(releases);
  await waitFor(() => { expect(openReleases).toHaveBeenCalledOnce(); });
  expect(check).not.toHaveBeenCalled();
});

it("shows a copyable release address when the browser cannot open", async () => {
  useAppStore.setState({ platform: "linux" });
  openReleases.mockRejectedValue(new Error("no browser"));
  render(<UpdateSettings />);
  fireEvent.click(screen.getByRole("link", { name: "GitHub Releases" }));
  expect((await screen.findByRole("alert")).textContent).toContain("https://github.com/ShianMike/SHARPpy-Reimagined/releases");
});

it("distinguishes incoming release notes from installed highlights and renders them as text", async () => {
  const { update } = availableUpdate();
  const body = "A shorter summary.\n- New radar tools\n<img src=x onerror=alert(1)>";
  Object.defineProperty(update, "body", { value: body });
  check.mockResolvedValue(update);
  render(<UpdateSettings />);
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  const incoming = await screen.findByRole("region", { name: "Available update highlights" });
  expect(incoming.textContent).toContain(body);
  expect(incoming.querySelector("img")).toBeNull();
  expect(screen.getByRole("heading", { name: `What’s New in ${version}` })).toBeTruthy();
  expect(screen.queryByText(releaseNotes["3.1.0"].summary)).toBeNull();
});
