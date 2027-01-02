// @vitest-environment jsdom
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { useSoundingStore } from "../../stores/soundingStore";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { setupModelForm } from "../../test/modelFormHarness";

beforeEach(() => { useSoundingStore.setState(useSoundingStore.getInitialState(), true); });
afterEach(cleanup);

it("requires an explicit run member and submits the correct time and source", async () => {
  useSoundingStore.getState().setModel({ modelKey: "mogreps-uk", latitude: "51.5", longitude: "-0.13", forecastHour: 6 });
  const { user, submit, call } = await setupModelForm(createTransport());
  const member = screen.getByRole("combobox", { name: "Ensemble member" });
  expect(member.textContent).toContain("Choose member");
  expect(submit.disabled).toBe(true);
  await user.click(member);
  expect(screen.getAllByRole("option")).toHaveLength(3);
  await user.click(screen.getByRole("option", { name: "Run member 3" }));
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "mogreps-uk-member-03", forecastHour: 6 }); });
});

it("blocks UK F000 until pressure levels are available, keeping the selected member", async () => {
  useSoundingStore.getState().setModel({ modelKey: "mogreps-uk-member-01", latitude: "51.5", longitude: "-0.13", forecastHour: 0 });
  const { user, form, submit, call } = await setupModelForm(createTransport());
  expect(screen.getByText(/Pressure levels start at F001/)).toBeTruthy();
  expect(submit.disabled).toBe(true);
  fireEvent.submit(form);
  expect(call.mock.calls.some(([method]) => method === "open_sounding")).toBe(false);
  await user.click(screen.getByRole("combobox", { name: "Forecast" }));
  await user.click(screen.getByRole("option", { name: "F001" }));
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "mogreps-uk-member-01", forecastHour: 1 }); });
});

it("keeps the REPS control distinct from the mean and the last member", async () => {
  useSoundingStore.getState().setModel({ modelKey: "reps-member-00", latitude: "45", longitude: "-75" });
  const { user, submit, call } = await setupModelForm(createTransport());
  const member = screen.getByRole("combobox", { name: "Ensemble member" });
  expect(member.textContent).toContain("Control");
  await user.click(member);
  expect(screen.getAllByRole("option")).toHaveLength(22);
  expect(screen.getByRole("option", { name: "Mean" })).toBeTruthy();
  await user.click(screen.getByRole("option", { name: "Member 20" }));
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "reps-member-20" }); });
});

it("explains the limited ICON-D2 profile and submits its last member", async () => {
  useSoundingStore.getState().setModel({ modelKey: "icon-d2-eps-member-20", latitude: "50.1", longitude: "8.6", forecastHour: 6 });
  const { user, submit, call } = await setupModelForm(createTransport());
  expect(screen.getByText(/Profile ends at 500 hPa/)).toBeTruthy();
  expect(screen.getByRole("combobox", { name: "Ensemble member" }).textContent).toContain("Member 20");
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "icon-d2-eps-member-20", forecastHour: 6 }); });
});

it("offers a mean for the combined REPS file", async () => {
  useSoundingStore.getState().setModel({ modelKey: "reps", latitude: "45", longitude: "-75" });
  const { user, submit, call } = await setupModelForm(createTransport());
  expect(screen.getByRole("combobox", { name: "Ensemble member" }).textContent).toContain("Mean");
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "reps" }); });
});

it.each([["Mean", "gefs-mean"], ["Member 30", "gefs-member-30"]])("opens GEFS %s without changing the default control", async (name, key) => {
  useSoundingStore.getState().setModel({ modelKey: "gefs", latitude: "35", longitude: "-97", forecastHour: 384 });
  const { user, submit, call } = await setupModelForm(createTransport());
  const member = screen.getByRole("combobox", { name: "Ensemble member" });
  expect(member.textContent).toContain("Control");
  expect(screen.getByText(/31 pressure levels/).textContent).toContain("excludes the control");
  await user.click(member);
  expect(screen.getAllByRole("option")).toHaveLength(32);
  await user.click(screen.getByRole("option", { name }));
  expect(member.textContent).toContain(name);
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: key, forecastHour: 384 }); });
});

it("distinguishes AIGEFS mean, control and members and explains the late GEFS grid", async () => {
  useSoundingStore.getState().setModel({ modelKey: "aigefs", latitude: "35", longitude: "-97", forecastHour: 246 });
  const { user, submit, call } = await setupModelForm(createTransport());
  const member = screen.getByRole("combobox", { name: "Ensemble member" });
  expect(member.textContent).toContain("Mean");
  expect(screen.getByText(/AIGEFS aloft/).textContent).toContain("0.5°");
  await user.click(member);
  expect(screen.getAllByRole("option")).toHaveLength(32);
  expect(screen.getByRole("option", { name: "Member 30" })).toBeTruthy();
  await user.click(screen.getByRole("option", { name: "Control" }));
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "aigefs-member-00", forecastHour: 246 }); });
});

it("offers only the HGEFS mean and identifies its surface source", async () => {
  useSoundingStore.getState().setModel({ modelKey: "hgefs", latitude: "35", longitude: "-97", forecastHour: 6 });
  const { user, submit, call } = await setupModelForm(createTransport());
  expect(screen.queryByRole("combobox", { name: "Ensemble member" })).toBeNull();
  expect(screen.getByText(/HGEFS mean aloft with the GEFS mean/)).toBeTruthy();
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "hgefs", forecastHour: 6 }); });
});

it.each([
  ["icon-eps", "06", 6, /Only the surface varies/],
  ["icon-eu-eps", "12", 1, /850, 500 and 300 hPa/],
  ["icon-eu-eps", "18", 6, /850 and 500 hPa/],
  ["icon-eu-eps", "06", 1, /Only surface pressure/],
] as const)("shows the member contribution for %s at %sZ F%s", async (modelKey, cycle, forecastHour, note) => {
  const runTime = `2026-10-03T${cycle}:00:00Z`;
  useSoundingStore.getState().setModel({ modelKey, latitude: "50.1", longitude: "8.6", runTime, forecastHour });
  const { user, submit, call } = await setupModelForm(createTransport());
  expect(screen.getByText(note).textContent).toContain("Open-Meteo");
  expect(submit.disabled).toBe(true);
  await user.click(screen.getByRole("combobox", { name: "Ensemble member" }));
  expect(screen.getAllByRole("option")).toHaveLength(40);
  await user.click(screen.getByRole("option", { name: "Member 40" }));
  if (modelKey === "icon-eps") {
    await user.click(screen.getByRole("combobox", { name: "Forecast" }));
    expect(screen.queryByRole("option", { name: "F001" })).toBeNull();
    await user.click(screen.getByRole("option", { name: "F006" }));
  }
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: `${modelKey}-member-40`, forecastHour, runTime }); });
});

it("opens the last public PEARP member and keeps control separate", async () => {
  useSoundingStore.getState().setModel({ modelKey: "pearp", latitude: "48.86", longitude: "2.35", forecastHour: 6 });
  const { user, submit, call } = await setupModelForm(createTransport());
  expect(screen.getByText(/Météo-France GLOB025/).textContent).toContain("200 hPa");
  expect(submit.disabled).toBe(true);
  await user.click(screen.getByRole("combobox", { name: "Ensemble member" }));
  expect(screen.getAllByRole("option")).toHaveLength(35);
  expect(screen.getByRole("option", { name: "Control" })).toBeTruthy();
  expect(screen.queryByRole("option", { name: "Mean" })).toBeNull();
  await user.click(screen.getByRole("option", { name: "Member 34" }));
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "pearp-member-34", forecastHour: 6 }); });
});

it("keeps NAEFS contributions distinct and explains the raw profile", async () => {
  useSoundingStore.getState().setModel({ modelKey: "naefs", latitude: "45", longitude: "-75", forecastHour: 6 });
  const { user, submit, call } = await setupModelForm(createTransport());
  const member = screen.getByRole("combobox", { name: "Ensemble member" });
  expect(member.textContent).toContain("Raw mean");
  expect(screen.getByText(/Maps show bias-corrected/)).toBeTruthy();
  await user.click(member);
  expect(screen.getAllByRole("option")).toHaveLength(51);
  expect(screen.getByRole("option", { name: "GEFS 30" })).toBeTruthy();
  expect(screen.getByRole("option", { name: "GEPS 20" })).toBeTruthy();
  await user.click(screen.getByRole("option", { name: "GEPS 01" }));
  await user.click(submit);
  await waitFor(() => { expect(call.mock.calls.find(([command]) => command === "open_sounding")?.[1]?.request)
    .toMatchObject({ model: "naefs-member-31", forecastHour: 6 }); });
});
