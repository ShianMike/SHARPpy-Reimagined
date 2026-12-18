<div align="center">

# SHARPpy Reimagined

**Forecast maps, live weather and sounding analysis in one desktop workspace.**

[![Tests](https://github.com/ShianMike/SHARPpy-Reimagined/actions/workflows/tests.yml/badge.svg)](https://github.com/ShianMike/SHARPpy-Reimagined/actions/workflows/tests.yml)
[![GitHub release asset downloads](https://img.shields.io/github/downloads/ShianMike/SHARPpy-Reimagined/total?color=F59E0B)](https://github.com/ShianMike/SHARPpy-Reimagined/releases "Downloads of all release assets, including updater metadata")
![Tauri 2 + React 19](https://img.shields.io/badge/Desktop-Tauri_2_+_React_19-F59E0B)
![Python 3.11–3.13 + Rust](https://img.shields.io/badge/Analysis-Python_+_Rust-3776AB)
[![BSD-3-Clause](https://img.shields.io/badge/License-BSD--3--Clause-blue)](LICENSE)

[Screenshots](#screenshots) · [Latest published downloads](https://github.com/ShianMike/SHARPpy-Reimagined/releases/latest) · [User guide](docs/USAGE.md) · [Changelog](CHANGELOG.md#v3115---2026-12-18)

If SHARPpy Reimagined helps your weather analysis, select **Star** at the top of this GitHub page to support the project.

</div>

## What's new in 3.11.5

The [latest published release](https://github.com/ShianMike/SHARPpy-Reimagined/releases/latest)
shows the version available to download.

- **Weather maps, radar and satellite.** GOES satellite images, radar scans,
  contours, reprojected forecast grids, outlooks and live reports load with less
  copying and fewer repeated passes. Large GOES files open reliably while
  keeping missing pixels transparent and blocking broken quality masks, and map
  panning, hover readouts, popup dragging and glass panels stay smoother.
- **Soundings and exports.** Forecast profile loading across GRIB, Zarr, MPAS,
  ICON and box soundings is faster, and parcel, ECAPE, SARS, hodograph, Winter
  and GIF/CSV export work reuses existing data. Simultaneous GRIB reads,
  RRFS North America rotated-grid winds, NOMADS rate-limit retries and canceled
  sounding requests are now handled cleanly.
- **Map controls and reliability.** WPC rainfall and winter layers stay in sync
  during playback and export, radar source credits stay in the Layers legend
  instead of overlapping map panels, clearing the cache resets all live
  overlays, `Escape` closes open popups without wiping map selections, and map
  labels and glass panels recover cleanly on load and after graphics resets.

**Highlights from the published 3.11.4 release**

- **HRRR soundings.** When a near-surface pressure level overlaps the ground,
  the decoder keeps the model surface and skips the overlapping level.
  The rest of the sounding still has to pass physical quality checks.

**Highlights from the published 3.11.3 release**

- **Radar.** NEXRAD Level II scans decode in parallel on multicore systems.
  Matching radar frames share the work of projecting measurements onto the map.
- **Weather maps.** GOES imagery, model fields, contours and outlook labels
  use fewer intermediate copies and repeated calculations.
- **Soundings and exports.** Parcel and wind calculations reuse profile data.
  Opening a sounding file and exporting an animation require fewer data copies.

**Highlights from the published 3.11.2 release**

- **Parcel table columns.** Compare ECAPE, 3CAPE, and 6CAPE across the surface,
  mixed-layer, forecast, and most-unstable parcels. Choose **LFC / EL / MPL**
  in Soundings Controls to see the parcel heights.
- **Winter soundings.** Read larger precipitation estimates and a clearer
  thermal-layer table. Cloud, icing, and warm layers share the DGZ bracket
  style, with one label per diagnostic across separated segments.

**Highlights from the published 3.11.1 release**

- **Hodograph controls.** Plot winds to 200, 150, or 100 mb, with 150 mb as the
  default. Choose which storm movers appear and automatically fit the trace
  around a center you select.
- **Forecast run comparison.** Compare two or four runs at the same valid time
  in Model Viewer, with each panel labeled by run and lead time.
- **Forecast image export.** Save a separate PNG for each selected forecast
  hour, with individual download links and a save-all button.

**Highlights from the published 3.11.0 release**

- **Liquid Glass interface and shared motion.** Floating toolbars, timelines,
  panels, and popovers use the WebGL2 QuartzCore Liquid Glass pipeline with
  calibrated dark and light theme legibility while keeping Low graphics and
  reduced-transparency modes opaque, alongside background Overview outlook
  preloading and shared workspace transitions.
- **Global height anomalies, NSSL MPAS archives, and organized parameters.**
  Adds global `500 mb Height Anomaly` maps against 1990–2019 ERA5 climatology,
  archive-backed NSSL MPAS-HTPO and MPAS-RN CONUS maps, precipitation-type
  composites with automated `H`/`L` pressure centers and 1000–500 mb thickness,
  unified category ordering across models, and retirement of NOAA HiResW
  selectors.
- **Smoother fields, contours, and expanded Rust backend (`sharpmod-rs`, M15–M44).**
  Upgrades map reprojection and Smooth WebGL shading to monotone cubic
  interpolation, smooths pressure, thickness, and height contours with bolder
  labels, and moves map overlay geometry, geography decluttering, locator
  tiles, Skew-T layout and buoyancy fills, provider rules, cache pruning, and
  bridge protocol validation into tested native Rust modules.

## Sounding and forecast tools

- **Winter soundings:** switch between Severe and Winter in the same sounding
  viewer. Winter adds precipitation type guidance, snow growth, icing and
  lower atmosphere profiles alongside the Skew-T and hodograph.
- **Forecast exports:** choose forecast hours and export the active panel or
  complete map layout. Save PNGs, looping GIFs or lossless animated WebPs.
  The color scale stays visible while hours load.
- **Sounding images for other apps:** the headless renderer exports Severe and
  Winter PNGs, with an optional JSON result for scripts and services. See the
  [integration guide](docs/SOUNDING_IMAGE_INTEGRATION.md).
- **More Rust calculations:** sounding height charts use native kernels through
  the existing interfaces.
- **Temporary-file recovery:** desktop shutdown retries locked session files,
  and a later launch recovers owned session files left by a process crash.

## Weather analysis

- **Model Viewer:** compare forecast fields in one, two or four synchronized
  maps. Models are grouped into CONUS, Global, Regional, and Ensemble.
  Parameter choices follow the selected run's published fields.
- **More model coverage:** explore supported GFS, ECMWF, ECMWF 9km, RRFS and REFS
  parameters. GDPS provides point soundings; AIGFS provides map analysis only.
- **Live Tracking:** follow radar, satellite imagery, surface observations,
  warnings and watches. Compare available radar products and tilts, inspect
  measured values and replay cached observations with their source times.
- **Soundings:** open observed, model or ERA5 profiles, or import local files.
  Inspect linked Skew-T and hodograph levels, edit a profile with undo/redo,
  and copy or export HD/UHD PNGs with edited-level annotations.

## Clearer controls

Find parameters by category or search, preview descriptions in a separate glass
card, and switch between navigation and point inspection beside playback.
Readable glass readouts follow saved temperature and wind units. Graphics
settings compare Automatic, Low, Balanced and High in one view.

Logs can copy a diagnostic summary with the operation, provider, time, error
category and recovery action, excluding credentials and raw request details.
Before an update installs, review open sounding work. Completed recovery copies
can restore profiles, edits and history after reopening the app.

## Screenshots

Select any screenshot to view it at full resolution.

[![Overview showing the SPC convective risk and forecast discussion over a REFS precipitation map](docs/images/v3.10.0/overview.png)](docs/images/v3.10.0/overview.png)

*Overview with the SPC convective outlook, forecast discussion, and workspace shortcuts.*

| Model Viewer · REFS Mean parameters | Model Viewer · REFS Mean precipitation (F043) |
| --- | --- |
| [![Searchable parameter picker over a 500 mb wind map with labeled height contours](docs/images/v3.10.0/refs-mean-parameter-picker.png)](docs/images/v3.10.0/refs-mean-parameter-picker.png) | [![REFS Mean F043 one-hour precipitation map with separate scales for rain, snow, freezing rain, and mix](docs/images/v3.10.0/refs-mean-precipitation-f043.png)](docs/images/v3.10.0/refs-mean-precipitation-f043.png) |

| Live Tracking · KBYX radar | Soundings · HRRR Severe profile |
| --- | --- |
| [![KBYX base reflectivity over the Florida Keys at a 0.5-degree radar tilt](docs/images/v3.10.0/live-tracking-radar.png)](docs/images/v3.10.0/live-tracking-radar.png) | [![Severe sounding with Skew-T, hodograph, and parcel and export controls for an HRRR profile near Deerfield Beach](docs/images/v3.10.0/severe-sounding-controls.png)](docs/images/v3.10.0/severe-sounding-controls.png) |

See also the [Winter sounding from an observed profile at Barrow, Alaska](docs/images/v3.8.0/winter-sounding.png).

## Get started

GitHub lists the version and available packages on the
[latest release page](https://github.com/ShianMike/SHARPpy-Reimagined/releases/latest).
Windows x64 installers, portable ZIPs, and Linux x64 DEBs include the analysis
backend and Python. Extract the complete portable folder before launching it.
Existing Windows installations can check **Settings → Updates**. Downloads
include checksums and build provenance. Windows SmartScreen may warn when you
run the installer.

See [Linux and macOS desktop builds](docs/DESKTOP_BUILDS.md) for platform
requirements, source setup, and installer availability.

To run from source, use Python **3.11–3.13**, Node.js **24.12 or newer**, stable
Rust and your platform's Tauri prerequisites. From the repository root in
PowerShell:

```powershell
py -3.11 -m venv .venv
.\.venv\Scripts\Activate.ps1
python scripts/install_sharppy_compat.py --extras era5,wrf,rust-build
sharpmod-rust-sync
Set-Location frontend
npm ci
npm run tauri -- dev
```

For a live browser preview, run `npm run dev:browser` in `frontend/` and open
`http://127.0.0.1:5174/`. Use `npm run dev:fixture` for sample data.

## Documentation

- [Using the app and command-line tools](docs/USAGE.md)
- [Sounding parameter guide](docs/sounding_parameter_guide.md)
- [Installation and optional dependencies](installation.txt)
- [Frontend development](docs/frontend/ARCHITECTURE.md)
- [Optional Cloudflare edge for the hosted web app](docs/CLOUDFLARE_EDGE.md)
- [Rust backend and Python fallback](docs/RUST_BACKEND.md)
- [Contributing and release checks](CONTRIBUTING.md)

SHARPpy Reimagined is a fork of [SHARPpy](https://github.com/sharppy/SHARPpy),
distributed under the [BSD 3-Clause License](LICENSE). Weather layers retain
their provider and valid-time information.
