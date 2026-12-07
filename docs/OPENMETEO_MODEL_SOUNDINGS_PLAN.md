# Open-Meteo model soundings

The CLI and desktop share the [model extraction entry point](../sharpmod/tools/model_extract.py).
The [provider manifest](../sharpmod/providers/openmeteo.py) owns model IDs,
verified pressure levels, and forecast-hour availability. The native ECMWF
IFS 9 km GRIB route uses a separate provider.

## Provider decisions

- Keep Open-Meteo requests direct from the user's installation. Free mode uses
  the user's network allowance. For customer mode, the user supplies their
  own key. This keeps shared billing and proxy infrastructure out of the
  desktop flow. Check the [provider terms](https://open-meteo.com/en/pricing)
  before documenting usage limits.
- Match the requested model run and hour using the
  [Single Runs API](https://open-meteo.com/en/docs/single-runs-api). Retain model,
  initialization time, valid time, grid point, and interpolation metadata so
  a sounding remains traceable to its source. Cache by exact identity.
- Before adding a model, verify pressure fields, surface inputs, availability,
  and profile quality for actual runs. Publish the resulting cadence and
  domain limits, because pressure levels and time steps can be interpolated
  by the provider.

## Historical capability audit

The original 2026 pilot enabled ICON Global. The identifier `ecmwf_ifs` lacked
pressure fields in that audit. The later `ecmwf_ifs025` route uses a distinct
identifier and is defined separately in the provider manifest. Keep the pilot
result scoped to the model and dates it tested.
