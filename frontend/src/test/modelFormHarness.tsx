import modelCatalog from "@contracts/public/soundings/models.catalog.json";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";
import { ModelForm } from "../features/sounding/ModelForm";
import type { Transport } from "../lib/backend/transport";
import { renderWithBackend } from "./backendHarness";

export async function setupModelForm(base: Transport, catalog = modelCatalog) {
  const call = vi.fn<Transport["call"]>((command, args) => command === "get_model_catalog" ? Promise.resolve(catalog) : base.call(command, args));
  renderWithBackend(<ModelForm />, { ...base, call });
  const form = await screen.findByRole("form", { name: "Model sounding" });
  return { user: userEvent.setup(), call, form,
    latitude: screen.getByRole<HTMLInputElement>("textbox", { name: "Latitude" }),
    longitude: screen.getByRole<HTMLInputElement>("textbox", { name: "Longitude" }),
    submit: screen.getByRole<HTMLButtonElement>("button", { name: "Open sounding" }) };
}
