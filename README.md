<div align="center">

# SHARPpy Reimagined

**Forecast maps, live weather and sounding analysis in one desktop workspace.**

[![Tests](https://github.com/ShianMike/SHARPpy-Reimagined/actions/workflows/tests.yml/badge.svg)](https://github.com/ShianMike/SHARPpy-Reimagined/actions/workflows/tests.yml)
[![GitHub release asset downloads](https://img.shields.io/github/downloads/ShianMike/SHARPpy-Reimagined/total?color=F59E0B)](https://github.com/ShianMike/SHARPpy-Reimagined/releases "Downloads of all release assets, including updater metadata")
![Tauri 2 + React 19](https://img.shields.io/badge/Desktop-Tauri_2_+_React_19-F59E0B)
![Python 3.11–3.13 + Rust](https://img.shields.io/badge/Analysis-Python_+_Rust-3776AB)
[![BSD-3-Clause](https://img.shields.io/badge/License-BSD--3--Clause-blue)](LICENSE)

[Screenshots](#screenshots) · [Latest published downloads](https://github.com/ShianMike/SHARPpy-Reimagined/releases/latest) · [User guide](docs/USAGE.md) · [Changelog](CHANGELOG.md#v3130---2027-01-02)

If SHARPpy Reimagined helps your weather analysis, select **Star** at the top of this GitHub page to support the project.

</div>

## What's new in 3.13.0

See the [latest published release](https://github.com/ShianMike/SHARPpy-Reimagined/releases/latest)
for available downloads.

- **Soundings.** Try the Beta chart in Soundings → Controls or keep Classic.
  Your workspace remembers the layout, parcel, hodograph, zoom and export
  settings between sessions.
- **Forecasts.** Compare ensemble members on the map and open individual
  soundings where profiles are available. Check runs in Overview and
  choose between the ECMWF 0.1° and 0.25° grids.
- **Live Tracking.** Choose GOES-East or GOES-West imagery. The last
  scan stays visible during refreshes and shows its observation time.
- **Settings.** Adjust the interface scale from 70% to 125% in Appearance.
  The default is 80%. Choose a separate color palette for soundings.
- **Linux.** Run the portable x64 AppImage or install the DEB.
- **Exports and logs.** Preview the map, valid hours and loop duration before
  export. Search Logs by operation, source or UTC time.

See the [changelog](CHANGELOG.md) for earlier releases.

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
- **More model coverage** includes GFS, ECMWF 0.25°, ECMWF 0.1°, RRFS and
  REFS. GDPS provides point soundings. AIGFS provides map analysis only.
- **Live Tracking:** follow radar, satellite imagery, surface observations,
  warnings and watches. Compare available radar products and tilts, inspect
  measured values and replay cached observations with their source times.
- **Soundings:** open observed, model or ERA5 profiles, or import local files.
  Inspect linked Skew-T and hodograph levels, edit a profile with undo/redo,
  and copy or export HD/UHD PNGs with edited-level annotations.

### Ensemble point soundings

Open **Soundings → Model** and choose a member or an available mean.
Model Viewer also carries the selected member into point soundings.
Combined charts identify both models. The saved profile records which
fields came from the second source and where they were sampled.

| Model | Choices | Profile coverage |
| --- | --- | --- |
| ARPEGE/PEARP | Control and 34 members | [Météo-France GLOB025](https://www.data.gouv.fr/datasets/pe-arpege-glob025) through 200 hPa. No API key required. Each member sounding uses about 100–160 MB per forecast hour. |
| GEFS | Mean, control and 30 members | [NOAA GEFS](https://www.nco.ncep.noaa.gov/pmb/products/gens/) on a 0.5° grid through F384. Members and control have 31 pressure levels through 1 hPa. The mean has 10 through 10 hPa and excludes the control. |
| AIGEFS | Mean, control and 30 members | AIGEFS aloft with the GEFS mean or corresponding member number at the surface. Both use common 0.5° points after F240. |
| HGEFS | Mean | HGEFS aloft with the GEFS mean at the surface. |
| NAEFS | 30 GEFS and 20 GEPS members, or their weighted mean | Raw forecasts. The NAEFS map statistics have a separate bias correction. |
| ICON-EPS | 40 members | Only the surface varies by member. Deterministic ICON supplies all upper levels. |
| ICON-EU-EPS | 40 members | Member fields vary by cycle and lead. Deterministic ICON-EU supplies humidity and missing upper-air fields. |
| ICON-D2-EPS | 20 members | Profiles end at 500 hPa, which limits deep-layer diagnostics. |
| REPS | Mean, control and 20 members | North America. |
| MOGREPS-G | 18 members per run | Global. |
| MOGREPS-UK | 3 members per run | UK pressure levels start at F001. |

### Ensemble maps

In **Model Viewer → Ensemble**, open **Parameters** for a short list of
common fields. Search by name or pressure level to find additional fields,
or choose **Show All** to browse the full catalog. **Show Fewer** returns
to the short list without changing the map. The available fields depend
on the run and forecast hour.

Open **Field** to switch between available statistics and members. HGEFS
groups its 62 members by GEFS and AIGEFS. Opening a member sounding uses
the contributing model. NAEFS lists GEFS and GEPS members only when they
provide the chosen field. REPS probabilities and percentiles describe the
ensemble as a whole. For REFS, choose the mean or a member in the model
list.

#### PEARP maps

In **Model Viewer → Ensemble → ARPEGE/PEARP**, choose a parameter and
open **Field**. Select **Control** or one of the 34 numbered members.
The viewer keeps that member when you change parameters. Each member
offers 139 fields, including upper-air wind and height, instability,
precipitation, cloud, soil and radiation. The public 0.25° grid supplies
the same upper-air and surface fields for every member.

Compare the mean across all 35 members or choose **2 m Temperature Spread**.
For precipitation type, **Most likely** shows the most frequent class.
Ties and dry areas are unshaded. Terrain and sea ice use F000. The 1-hour
visibility and precipitation type products end at F048. Accumulations
start when a full interval is available. The first ensemble map can take
longer to load because the viewer reads all 35 members.

## Clearer controls

Hover over a parameter or focus it with the arrow keys to preview the unit,
color scale and description in the picker. Switch between navigation and
point inspection beside playback.
In Soundings, filter models by region, search by grid spacing or name, and
choose a member by number. Launch and analysis times use UTC.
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
Desktop packages include the analysis backend and Python. Downloads include
checksums and build provenance.

On Windows x64, run the installer or extract the entire portable ZIP before
launching the app. SmartScreen may warn when you run the installer.
Existing Windows installations can check **Settings → Updates**.

On Linux x64, install the DEB or, if the release includes a portable AppImage,
make it executable and run it. Updates are manual. See
[Linux and macOS desktop builds](docs/DESKTOP_BUILDS.md) for platform
requirements, commands and package availability.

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
