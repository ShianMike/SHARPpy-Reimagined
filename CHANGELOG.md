# Changelog

All notable changes to SHARPpy Reimagined are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [v3.13.0] - 2027-01-02

### Security

- Require Pillow 13.1.0 or newer to include the fix for
  [CVE-2026-137940](https://github.com/python-pillow/Pillow/security/advisories/GHSA-rr9w-vmjp-9cg9).
- Update Vite, ESLint and their development dependencies to address
  development server, process and parser advisories.

### Added

- Choose Beta in Soundings → Controls to follow rising and descending parcels,
  inspect wet-bulb and virtual temperatures and match wind barbs to the
  hodograph by height. The chart marks the effective inflow layer, storm
  motion, growth zones and parcel levels. Inspect cloud, icing and warm
  layers in Winter, compare snow growth and boundary-layer winds, and
  export the matching Model Viewer field in the PNG. Choose °C or °F for
  temperature and dewpoint readings on Beta charts, images and animations.
  Severe adds HGZ CAPE on the Skew-T, a SHIP comparison and a compact
  table of 18 indices including NSTP, DCP, SigSvr and TEI. The four
  height profiles beside the table keep their scales during playback.
  The Light palette uses off-white plots and darker trace colors.
  The Skew-T axis stays in °C and lapse rates in °C/km.
  Classic remains the default.
- Keep your sounding controls on this device across restarts. New profiles
  use your last mode, parcel, tool, chart panels, hodograph, zoom and export
  resolution. Profile edits and undo history stay with their sounding.
- Choose GOES-East or GOES-West imagery by area in Live Tracking. Fit the
  map to any of 13 areas and select up to 16 bands per panel.
- Run the Linux x64 desktop app from a portable AppImage or install the DEB.
  Both include Python, the Rust science backend and the sounding renderer.
- Choose GEFS in Model Viewer and Soundings. View the 0.5° mean, temperature
  spread, control or any of 30 perturbed members through F384. Open a point
  sounding for the mean, control or selected member. Member profiles extend
  to 1 hPa and include vertical velocity at all available pressure levels.
- Show AIGEFS, ICON-EPS, MOGREPS-G, ARPEGE/PEARP, REPS, ICON-EU-EPS,
  ICON-D2-EPS, MOGREPS-UK, HGEFS and NAEFS in Model Viewer's Ensemble tab.
  Compare means and members using the same parameter names and color scales
  as the forecast models. Available fields include surface weather, upper-air
  winds, precipitation, instability and near-surface temperature spread.
- Map 139 PEARP parameters for the control and each of 34 perturbed
  members from Météo-France GLOB025 without an API key. Compare means,
  2 m temperature spread and the most likely precipitation type. Open a
  member sounding from the surface to 200 hPa.
- Browse additional pressure levels, surface fields, cloud, precipitation
  and radiation maps by ensemble member. Keep the selected member when
  changing fields. Show only the cycles, hours and contributors that supply
  each product. HGEFS links all 62 forecasts to their GEFS or AIGEFS runs.
- Open Parameters on a short list for each ensemble. Search the full
  catalog or choose Show All. Preview the units, color scale and member
  details in the same window before selecting a field.
- Explore Canadian REPS probabilities, percentiles and other published
  statistics separately from member forecasts. Select 14 pressure levels
  on individual REFS maps and additional fields on the REFS mean.
- Switch ensemble members by number. Search sounding models by name,
  region or grid spacing and choose a launch, cycle or analysis hour in UTC.
- Open a point sounding for a REPS, MOGREPS-G, MOGREPS-UK or ICON-D2-EPS
  member. REPS also offers the 21-member mean. Keep the selected member
  when moving from a forecast panel to Soundings or animating a profile.
- Open raw NAEFS profiles from 30 GEFS and 20 Canadian GEPS members, or
  compare their weighted mean. NAEFS maps retain NOAA's bias correction.
- Open combined AIGEFS and HGEFS profiles with a GEFS surface. Select
  ICON-EPS and ICON-EU-EPS members with missing fields supplied by the
  matching deterministic ICON run via Open-Meteo or DWD. The form, chart title
  and saved metadata identify the sources. Global ICON-EPS members vary
  only at the surface.
- Select NOAA's new NOMADS host with `SHARPMOD_NOMADS_HOST` once NOAA
  opens its cloud service. Keep the operational host as the default.
- Let the optional NSSL MPAS field test fetch a chosen NOAA cycle through
  the app's archive reader or run offline with local samples.

### Fixed

- Reuse unchanged soundings when redrawing on Windows with Python 3.12 or
  3.13. The renderer still checks for changes to the source and its metadata.
- Apply the release pins to isolated Python builds on all desktop platforms.
  Windows builds also accept checkout paths that contain spaces.
- Stop reporting bundled compatibility modules as missing during desktop builds.
- Keep the last GOES scan and its time visible during refreshes for up to
  20 minutes from the scan time. Allow rendered GOES frames up to 16 MiB
  so detailed views of the Atlantic and Americas can load in full.
- Trace the curved coverage limits of ICON-D2-EPS, ICON-EU-EPS, REPS,
  MOGREPS-UK and HiResW maps. Preserve the outline when a field has gaps.
- Use consistent title capitalization in Overview, forecast and sounding
  pickers, map controls and Logs.
- Keep station markers round at the globe horizon. Ignore clicks in the sky
  and update wind barbs as the globe turns or crosses the date line.
- Load UWyo station lists from its station map and fall back to the archive
  service on a timeout or temporary error. Verify the UTC launch before sharing
  results for ten minutes. A failed check still allows an immediate manual retry.
- Show NSSL MPAS check times in whole UTC seconds so available runs pass
  validation. Refresh the model list along with provider statuses and retain
  the previous list if the catalogue request fails.
- Keep sounding progress inside its chart so a hidden or resized viewer
  cannot leave a second loading message over the active chart.
- Keep linked globe panels responsive when selecting the same map region
  again after zooming in.
- Retry only the failed map layer and show the UTC time of any image or
  warnings still on the map after a failed update.
- Start Live Tracking playback with the same nearest radar shown on the map
  when no camera position has been saved.
- Keep missing sounding data masked during interpolation and prevent known
  NumPy warnings from triggering fallback parcel and storm-index calculations.
- Keep nearby NWS surface observation requests within the selected time window
  and page size when following a station's next page. This avoids downloading
  days of unrelated reports.
- Refresh the map and legend when an NWS response arrives after the minute
  changes or the user clears alert history. Reject snapshots for the wrong
  time. Reuse unchanged boundaries and count them once in the live cache.
- Check the full byte range returned by a forecast mirror before choosing it.
  Reject partial responses to whole-file requests. If the newest NSSL MPAS
  archive is gone, check the previous listed cycle.
- Keep NWS warnings and watches available on busy days when the national map
  exceeds 12 MiB or 400,000 boundary points. Request compressed downloads and
  allow up to 45 seconds per request. Preserve the original polygons through
  desktop and browser refreshes.
- Read MRRL radar volumes with the new .bz2 suffix and load OPERA
  reflectivity from EUMETSAT, including stations with a single scan listing.
- Show the pressure, temperature and dew point when a box sounding fails the
  supersaturation check.
- Resolve missing ERA5 vorticity and mixed GRIB height fields per level. Use
  terrain-relative parcel ceilings, wrap box selections across the date line,
  and handle repeated pressures and the satellite horizon correctly.
- Keep mirror results separate when the reference URL changes. Reject mismatched
  byte ranges, conflicting RRFS or REFS members and WRF records without a valid time.
- Use the release position for sounding and region edits, preserve popup drag
  ownership, and offer GIF copying only when the platform can write GIFs.
- Validate timestamps, frame metadata, byte arrays and sounding edits at the
  input boundary. Preserve negative temperatures when converting display units.
- Avoid closing a reused file descriptor after a failed export. Reject oversized
  desktop messages even when the newline arrives in the same read.
- Reject duplicate ensemble members and threshold results whose verdicts or
  fractions disagree with the member rows. Handle invalid counts on cancelled
  runs without overflowing.

### Changed

- Use an icon-only navigation bar on phones. Give map controls, the timeline
  and popups more room in both portrait and landscape.
- Adjust UI scale in Settings → Appearance from 70% to 125% in 5% steps.
  The default is 80%. The app remembers the scale on this device without
  changing map zoom or station symbols.
- Match menus, dialogs and controls to the clear glass title bar. Keep
  text from the underlying workspace out of open menus and status panels.
- Choose from 19 map regions in Model Viewer and Live Tracking. Select CONUS
  to return to the original view. Use Map layout to switch between one, two
  and four maps or compare forecast runs.
- Hide country names when zooming in past each map's default view. Zoom
  back out to see them again. City labels and borders keep their own settings.
- Keep linked maps in sync while panning and zooming. Reuse forecast images
  during playback. Thin dividers and single-line parameter names leave more
  room for the map, and loading a new hour keeps each title in place.
- Preview workspace themes and sounding colors side by side in Settings.
  Switch sections from the header on narrow screens and compare rendering
  profiles with the active profile highlighted. Open individual highlights
  in What’s new to read the details of a change.
- Share the GEFS inventory during paired downloads and construct each forecast
  field's search text once. High-precision radar scans validate display pixels
  without retaining a second grid alongside the native measurements.
- Skip Windows browser builds for pull requests limited to backend dependencies,
  the science crate, release tooling or changelog edits. Keep the full checks
  on main and preserve the dependency audits.
- Reuse compatible Rust test dependencies for pull requests and save new test
  caches on successful pushes to main. Linux desktop builds can reuse compatible
  Rust dependencies from the same workflow ref or the default branch.
  Separate release tags cannot share tag-specific caches.
- Group weekly Python minor and patch updates and Rust patches. Keep Ruff and
  security updates separate. Update the release action, Tokio, ecCodes,
  maturin, netCDF4 and Ruff.
- Read change-policy inputs in one Git batch and scan each frontend file once
  for boundary violations. Repeated local lint runs can reuse unchanged
  results while CI continues to run the full checks.
- Show ECMWF 0.1° and ECMWF 0.25° throughout the model picker, soundings
  and map controls. Saved model keys and forecast grids stay the same.
- Compare model runs and provider results in Overview. Review recent events,
  request durations and the latest error without opening the full log.
- Identify the sounding being drawn in a compact glass indicator.
- Compare request times in Logs and search by source name, operation or
  UTC time. Expand an event to see its original details. Narrow windows
  stack the event under its source and time.
- Use the sounding viewer's glass treatment for loading and error messages
  across the app. Notices inside panels share the panel's blur.
- Preview the current map before exporting, choose forecast hours by valid
  date and time in UTC, and see the loop duration before creating a GIF or
  WebP. Review finished images and repeat an export from the preview.
- Compare grid spacing and availability in the forecast model picker. See
  pending cycles and forecast ranges by run date, and pick hours by valid
  date in UTC. Keep the forecast controls separate in narrow browser windows.
- Browse miniature month calendars and step between years in the date picker.
  Tell active map tools apart from hovered tools and see valid times above a
  wider forecast slider.
- Review the last hour in Live Tracking on the same timeline as forecasts.
  See the actual radar scan time and age, then return to live updates in one
  click. Radar readouts show the site, tilt when available and measured value.
- Keep Live Tracking responsive with multiple overlays. The map skips distant
  alert regions on flat maps, reuses unchanged boundaries and checks alerts
  and reports for clicks only.
- Share weather text and display formatting, desktop input checks and map test
  setup. Remove unused renderer data, redundant work and duplicate test helpers.
- Share alert validation, radar rendering, satellite read planning and forecast
  point caching. Consolidate satellite test fixtures and correct HDF5 attribute
  name lengths in the generated test data.
- Consolidate map diagnostics, contour rendering and pressure smoothing across
  grid precisions. Share layer sampling for weighted and unweighted wind means.

## [v3.12.0] - 2026-12-26

### Changed

- Select the SHARPpy logo or title in Overview, the map toolbar or Updates
  to return to the project website. Returning visitors now see the landing
  page and can choose **Open web app** when they want to resume.
- Click a warning or watch in Live Tracking to read the full NWS bulletin.
  The popup aligns the affected area, timing and impacts, groups forecast
  details into a list and separates NWS instructions from the description.
  Switch between overlapping alerts in the same popup.
  Click storm reports, surface observations and Spotter Network markers for
  details. Surface observations include the original METAR or SPECI when
  available. Drag a popup by its header. Only spotter popups close on an
  outside click. Radar values follow the pointer.
  Large nationwide NWS updates now support up to 400,000 boundary points.
- Put the model run, live radar and sounding shortcuts beside the outlook on
  wide screens. Overview labels the outlook categories and products, shows the
  active sounding beside Resume and fits the panel to the briefing.
- Preview the active sounding and its valid time in the restore prompt.
  Expand the preview to see other saved soundings.
- Use a single heading for map selections. Stations pair the launch time
  with availability. Box soundings show dimensions beside grid spacing
  and keep drawing instructions under How it works. The panel stays above
  the timeline. The parameter scale adapts to the remaining space, and the
  GitHub reminder waits while map details are open.
- Show station names and coordinates beside the editable sounding station ID.
  Switch between a selected station and manual coordinates in ERA5 without
  losing a typed point. The file picker groups formats and the size limit,
  then shows the file name and size before opening. Use the arrow keys, Home
  or End to switch sources. Selected profiles and menu choices use a tint.
- Give Soundings controls more room on wide screens. Chart and hodograph
  settings pair each label with its value and fold away while editing.
  Dropdowns mark the current choice, and export actions share one row.
- Redesign the glass Layers panel. Adjust opacity beside active weather layers,
  add layers from the adjacent list and toggle map features separately from
  station and place labels. Legends show opacity beside each layer name and
  give color scales the full panel width.
- Show category counts, the result total and measurement units as plain,
  right-aligned text in the Model Viewer parameter picker and preview.
- Replace Herbie with [oxidize-nwp](https://github.com/ShianMike/oxidize-nwp)
  for indexed NOAA and ECMWF forecast soundings and availability checks. Check
  each index against the forecast file size before selecting pressure and
  surface fields. Source builds now require Rust 1.89 or newer.
- Combine matching GEFS half-degree forecast files and read humidity at
  each pressure level. Restore historical CONUS HiResW soundings through
  the NSSL HREF archive, including their direct dewpoints. Keep unavailable
  humidity masked in wet-bulb and equivalent potential temperature profiles.
- Refresh the usage and sounding parameter guides for v3.12.0. Document run
  comparisons, box soundings, archive limits, hodograph controls and multi-hour
  exports. Add a worked example from the bundled Omaha sounding.
- Update the scientific backend to Serde 1.0.230 and Tokio 1.54.2. Update
  eccodeslib to 2.50.2.38, pip to 26.3.1 and the GitHub release action to
  3.0.6. CI now uses the project's Ruff 0.17.7 pin.

### Fixed

- Keep the forecast slider steady as frames load and the valid time crosses
  midnight. Brief requests no longer flash a loading label.
- Hide map color scales, range labels and layer buttons behind the glass
  in Soundings, Overview, Settings and Logs. They return with the map.
- Open Overview at its full panel size while it loads. Keep the spinner and
  loading text centered until the briefing appears.
- Keep unexpired NWS warnings and watches visible while Live Tracking
  refreshes. If an update fails, show the last check time and use the
  previous snapshot for up to five minutes. Playback still requires a
  saved snapshot for the selected time.
- Keep standalone RRFS and REFS downloads in the configured model cache.
  Repeated point extractions report a cache hit when they reuse a verified
  grid, and changing cache directories isolates the downloads.
- Use the model catalog's estimated publication delay for automatic GRIB
  sounding downloads and availability probes. GFS and GEFS requests no
  longer default to a new cycle as soon as its clock hour arrives.
- Start automatic NAM and CONUS HiResW sounding requests at the final
  archived run for each product. Report later cycles as unavailable and
  keep earlier dates selectable.
- Make forecast probes with `--open-subset` fail when a requested GRIB
  subset cannot be downloaded or opened. With `--lookback-cycles`, the
  search continues to the next older run.
- Distinguish a sounding with no effective inflow layer from one missing
  required hazard inputs. Keep effective shear and helicity masked when the
  layer is absent. Incomplete soundings still report insufficient data.
- Keep dewpoint equal to air temperature at exactly 100% relative humidity
  in GRIB, Zarr and ERA5 conversions. Pressure levels reported above 100%
  retain their excess moisture for quality control.

## [v3.11.5] - 2026-12-18

### Changed

- Render [GOES satellite imagery](benchmarks/results/2026-12-16-goes-satellite-render.md)
  and [radar scans](benchmarks/results/2026-12-16-polar-radar-render.md) with
  less memory copying, and speed up radar site, capability and frame lookups.
- Draw [contours](benchmarks/results/2026-12-16-contour-extraction-parallel.md),
  [isobars](benchmarks/results/2026-12-16-isobar-paths-and-pressure.md),
  [reprojected forecast grids](benchmarks/results/2026-12-16-map-reprojection-bicubic.md)
  and [map labels](benchmarks/results/2026-12-16-map-overlay-and-geography-rules.md)
  with fewer repeated passes.
- Decode [outlooks, weather alerts](benchmarks/results/2026-12-16-geojson-streaming-decode.md),
  [surface observations and storm reports](benchmarks/results/2026-12-16-observations-and-reports-decode.md)
  faster while keeping cache cleanup and edge proxy checks lightweight.
- Speed up forecast run discovery, byte-range downloads and profile loading
  across [GRIB](benchmarks/results/2026-12-17-grib-point-cache-and-regional-grids.md),
  [Zarr](benchmarks/results/2026-12-17-zarr-wrf-rrfs-and-point-routes.md),
  [NSSL MPAS](benchmarks/results/2026-12-17-mpas-archive-refs-and-field-cache.md),
  [ICON](benchmarks/results/2026-12-16-icon-mesh-and-refs-zarr.md) and
  [box soundings](benchmarks/results/2026-12-16-box-sounding-aggregation.md).
- Reduce repeated work in [parcel](benchmarks/results/2026-12-16-parcel-kinematics-and-parsing.md),
  [ECAPE](benchmarks/results/2026-12-16-ecape-integration.md) and
  [SARS analog](benchmarks/results/2026-12-17-batch-sars-ensemble-and-wind-grids.md)
  calculations, [hodograph and Winter sounding views](benchmarks/results/2026-12-17-hodograph-winter-tables-and-render.md),
  [CSV exports](benchmarks/results/2026-12-16-threshold-catalog-and-csv-export.md)
  and [GIF animations](benchmarks/results/2026-12-16-frontend-gif-encoder.md).
- Cut data copying between the interface and the [background weather engine](benchmarks/results/2026-12-16-bridge-protocol-zero-dom.md)
  when loading maps, soundings and threshold tables.
- Make map movement, zooming, cursor hover popups, popup dragging, glass panels,
  playback, sounding level inspection, workspace switching and browser startup feel
  smoother and faster.

### Fixed

- Allow large GOES satellite files with standard compression settings to open,
  keep missing-data pixels transparent, and reject broken quality masks instead
  of letting bad pixels through.
- Prevent simultaneous GRIB decodes from clashing, rotate rotated-grid winds for
  RRFS North America soundings, retry NOMADS rate-limit redirects cleanly,
  report failed model downloads reliably, leave regional wind shear blank when
  upper winds are missing, and handle wrapped `0–360°` longitudes and complex
  grid cells in box soundings.
- Stop canceled browser and sounding requests right away, align binary map,
  radar and satellite frames cleanly, clear all in-memory live weather layers
  when clearing the cache, and close helper processes cleanly on macOS and Linux.
- Keep WPC rainfall and winter layers in sync across map playback and forecast
  exports, ensure whole-layout exports include later-hour products and clear
  unit labels, keep Live Tracking and run-comparison loading indicators matched
  to active layers, and return cleanly to Live mode when stepping to the
  latest minute.
- Keep `Escape` inside popups and text boxes from closing fullscreen or
  clearing map selections, reopen station details cleanly when re-selecting the
  same Live Tracking station, clear stale cached data after emptying storage,
  isolate radar network filters per panel, keep radar source credits in the
  Layers legend instead of overlapping map panels, and stop toolbar retry buttons and
  narrow window layouts from crowding or overlapping controls.
- Keep local sounding image previews open until replacement frames finish
  loading, cancel interrupted chart or map-box drags safely, finish discarding
  old recovery sessions cleanly, keep WRF and ERA5 sounding form checks and
  pending status labels accurate, and protect inspector coordinate copying and
  service status notices across quick selection changes.
- Prevent overlapping map image captures from tangling resolution scaling, lock
  accidental map rotation, hide far-side markers and wind barbs cleanly on the
  Globe while keeping longitudes wrapped across the date line, keep
  multi-panel model visibility toggles available in run comparison, and prevent
  missing map icon warnings, empty label texture warnings, and glass panel
  glitches after graphics resets.
- Guard network timeout settings, special characters in outlook and discussion
  text, cache folder shortcut links, and Cloudflare edge cache expiration math.

## [v3.11.4] - 2026-12-15

### Fixed

- HRRR soundings can now open when the first pressure level sits at or
  slightly below the model terrain. The Rust GRIB decoder keeps the verified
  surface row and skips only the overlapping level. Larger height discrepancies
  and inversions aloft still fail quality control.

## [v3.11.3] - 2026-12-14

### Changed

- Decode independent [NEXRAD Level II archive blocks](benchmarks/results/2026-12-14-archive-block-decode.md)
  in parallel and reuse gate data when switching products and tilts. Radar
  frames for the same site and map extent can share a projection.
- Read [GOES imagery](benchmarks/results/2026-12-14-goes-packed-imagery.md)
  and radar samples directly from packed data. Reduce copying when sending
  radar images and forecast fields to the desktop map.
- Reuse grid coordinates and pressure levels when sampling forecast fields,
  drawing [contours](benchmarks/results/2026-12-14-contour-layer-decoding.md)
  and reprojecting [precipitation grids](benchmarks/results/2026-12-13-precipitation-grid.md).
- Reduce repeated checks when decoding weather alerts and placing labels
  inside [detailed outlook areas](benchmarks/results/2026-12-14-outlook-label-scans.md).
- Reuse profile data during [parcel calculations](benchmarks/results/2026-12-13-parcel-sampling.md)
  and wind analysis. Reduce copying when opening sounding files, displaying
  [sounding images](benchmarks/results/2026-12-13-sounding-view.md) and exporting
  [GIF animations](benchmarks/results/2026-12-13-gif-dictionary.md).

## [v3.11.2] - 2026-12-11

### Changed

- Show ECAPE, 3CAPE, and 6CAPE next to CAPE for the SFC, ML, FCST, and MU parcels
  in the severe sounding table. Equal-width columns leave room for five-digit
  values. The CAPE view groups the mixed-layer EL, LFC, and MPL at lower right
  and puts NSTP and WBZ below the parcel table. The **LFC / EL / MPL** table
  option brings the lower ECAPE, 3CAPE, and 6CAPE readouts back. Unavailable
  values display as `--`.
- Clarify Winter sounding images with larger precipitation estimates and source
  heights, clearer diagnostic headings, a more legible thermal-layer table,
  freezing levels beside the thermal layers, and aligned freezing-fog and
  drizzle checklists. Use DGZ-style brackets for cloud, icing, and warm layers,
  with one title for each diagnostic across separated segments.

## [v3.11.1] - 2026-12-08

### Added

- Set the hodograph trace top to 200, 150, or 100 mb, with 150 mb as the
  default. The plot fits the selected trace and visible wind vectors, with
  options to center on the right mover, left mover, mean wind, or wind origin.
  Choose which storm-motion vectors to show from Soundings Controls. The
  plot keeps the wind trace and vectors clear of the upper-left locator map
  and draws speed rings every 10 kt through 500 kt, spacing out the labels
  as the view zooms out.
- Add an Image mode to forecast export. Pick Image or Animation at the top
  of the export screen: Image saves one PNG per selected forecast hour with
  per-file download links and a save-all action, while Animation keeps the
  per-hour timing control and the GIF and WebP encoders. Both modes share the
  forecast-hour grid and its range shortcuts, and the chosen mode is
  remembered. PNG batches can contain up to 128 MiB of images.
- Compare two or four runs of the selected forecast model at the same valid
  time in Model Viewer. Use a shared parameter across all panels or compare
  two parameters across two runs in the four-panel layout. Each panel shows its
  run and lead time, and unavailable fields leave a gap at the selected time.

### Changed

- Run two CI jobs on pull requests and pushes to main. Remove duplicate
  test matrices and smoke-test installed Windows and Linux release packages.
  Apple Silicon builds are available through a manual workflow.
- Check release highlights, published changelog history, and Python source
  growth in CI. Consolidate the developer guides around the typed contracts
  and executable checks. Ignore local working notes and generated validation
  output in Git.
- Replace the Lucide icon set with bold-weight Phosphor icons across the
  interface, preserving every control label, icon size, glass treatment, and
  the expand chevron rotation.
- Match the map toolbar's separators to the centered hairline design used
  between forecast and radar fields instead of full-width rules.
- Place the map tools below the lower-left title in four-panel Model Viewer
  layouts so the title can align with the map edge.
- Update the packaged Qt runtime to PySide6 6.12.1 and the forecast data
  client to Herbie 2026.11.0. Linux source installs using Python 3.11 keep the
  Qt 6.11 compatibility limit.
- Update the GitHub Actions pins for Node setup and release packaging.

### Fixed

- Refresh the frontend dependency audit on every publish attempt. Stop draft
  retries on unexpected attachments before removing any legacy build assets.
- Resolve batch export paths consistently on Windows so valid batches can
  create and reopen their manifests.
- Redraw Liquid Glass panels as they slide back into the viewport, including
  subpixel movement, and avoid redundant collection for stationary hidden panels.
- Validate release metadata from the selected source when rebuilding a candidate
  from a tag that predates the change-policy scripts.

### Security

- Update `serde_json` to 1.0.157 across the Rust components to address
  RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

## [v3.11.0] - 2026-11-28

### Added

- Add archive-backed CONUS maps for NSSL MPAS-HTPO (F000–F048) and NSSL
  MPAS-RN (F000–F084). The forecast picker offers these models when NOAA has
  a downloadable run. Maps share the HRRR definitions for fields the NSSL
  grids supply, including 1 km reflectivity with precipitation type,
  pressure and thickness contours, and 2 m surface fields with 10 m wind
  barbs from F001. Rust reads the requested forecast hour by TAR byte
  range and shares its decompressed grid across parameter changes.
- Add `Precipitation Type, Rate, 1000–500 mb Thickness` (`prate-ptype`) for GFS
  (`gfs`) and ECMWF IFS (`openmeteo-ecmwf-ifs025`, `ecmwf-ifs-9km`) on the
  4×17 `Rain`/`Snow`/`Frzr`/`Sleet` rate scale (`in/h`, ticks `0.05`, `0.1`,
  `0.2`, `0.5`) with 2 hPa MSLP isobars, `H`/`L` pressure centers, and dashed
  6 dam 1000–500 mb thickness contours (blue `<= 540` dam, red `> 540` dam).
- Add `1 km AGL Reflectivity, Precipitation Type, 1000–500 mb Thickness` (`refd-1km-ptype`)
  for HRRR (`hrrr`, from F001, `dBZ`, floor `5 dBZ`, ticks `10–50 dBZ`) on the
  matching 4×17 color table with 2 hPa MSLP isobars, `H`/`L` centers, and
  1000–500 mb thickness.
- Add `Precipitation Type, 1 h Average Rate, 1000–500 mb Thickness`
  (`qpf-1h-ptype`) for REFS Members 1–5 (`refs-m1`–`refs-m5`, from F001)
  combining 1-h `APCP` and `CRAIN`/`CSNOW`/`CFRZR`/`CICEP` flags with 2 hPa
  `MSLET` isobars, `H`/`L` centers, and native 1000–500 mb thickness.
- Add `Precipitation Type, 6 h Average Rate, 1000–500 mb Thickness` (`prate-ptype`,
  from F006) for GDPS (`gdps`) and RDPS (`rdps`) using 6-hour rolling
  accumulations at 6-hour multiples and 6-hour differences of run-total
  accumulations on intermediate hours, plus standalone `Mean Sea-Level Pressure`
  (`mslp`) on HRDPS (`hrdps`).
- Add automated synoptic `H`/`L` sea-level pressure center detection
  (`pressure_centers.rs`) and optional dashed 1000–500 mb thickness contour
  overlays (`ContourLines.centers`, `ContourLines.thickness`) across
  `sharpmod-rs`, Tauri DTOs, and the frontend contour/isobar layers.
- Add `500 mb Height Anomaly` (`hgt-anom-500`) across GFS (`gfs`), AIGFS
  (`aigfs`), ECMWF IFS (`openmeteo-ecmwf-ifs025`, `ecmwf-ifs-9km`), GDPS
  (`gdps`), and DWD ICON Global (`openmeteo-icon-global`) on the 82-band stepped
  `dam` scale (`-40` to `+40` dam ticks) with 3 dam 500 mb height contours,
  computed against the bundled 1990–2019 ERA5 6-hourly 500 hPa harmonic
  climatology (`sharpmod-weather`).

### Changed

- Set the application, workspace crate, frontend, and sidecar contract
  versions to 3.11.0.
- Replace frosted glass panels across the interface with a WebGL2 QuartzCore
  Liquid Glass pipeline (`frontend/src/lib/liquidGlass/`), combining supercircle
  SDFs, quarter-circle bevel refraction, chromatic dispersion, a separable
  Gaussian mip pyramid, dark/light contrast calibration, dual-side key/fill
  specular rim highlights, and two-layer compositing (base chrome/floating
  panels plus top-level map popovers and tooltips) over live MapLibre and
  deck.gl frames. Keep CSS Liquid Glass styling for DOM and sounding overlays,
  preserve opaque panels under the Low graphics profile,
  `prefers-reduced-transparency`, and unsupported browsers, update the Settings
  profile comparison row to `Liquid glass` (`Off`, `Light`, `Full`), and
  calibrate dark and light surface opacity and text contrast for readability.
- Upgrade existing precipitation-type composites: add 2 hPa MSLP isobars,
  `H`/`L` centers, and hydrostatic 1000–500 mb thickness to REFS Mean (`refs`)
  `qpf-1h-ptype`; switch HRDPS (`hrdps`) `prate-ptype` to the 6-hour average
  rate from F006 on the 4×17 `Rain`/`Snow`/`Frzr`/`Sleet` scale; update DWD
  ICON Global (`openmeteo-icon-global`) `prate-ptype` to a 3-hour average rate
  from F003 with `Rain`/`Snow`/`Frzr`/`Mix` labels and native `FI` 500/1000 hPa
  thickness; unify all precipitation-type legends on the REFS icon-topped
  4-column vertical map scale and single-column stacked icon export layout; and
  decode HRRR `refd-1km-ptype` across its true 5–50 dBZ stop range.
- Improve MSLP isobar contrast in both map themes with outlined strokes and
  bold hPa labels. Distribute labels across local pressure levels, including
  near closed highs and lows. Draw larger outlined blue `H` and red `L`
  markers with a high-contrast pressure reading above on maps and forecast
  exports.
- Interpolate contour grids before tracing sea-level pressure, 1000–500 mb
  thickness, and geopotential height. Join and round the lines in Rust within
  the existing geometry budget. Antialias solid strokes and rounded thickness
  dashes on maps and forecast exports, with previous contour caches available
  offline.
- Speed up precipitation-type composites and other contoured maps in Rust.
  Classify grid samples once to find crossings, project contour coordinates
  without formatting most points through strings, and skip precipitation
  interpolation below the visible threshold. Preserve contour geometry,
  precision, and precipitation categories.
- Group All parameters by weather category and use the same field order in
  every model's parameter picker and layer settings. Standardize full and
  short names for equivalent fields, with averaging periods, ensemble
  statistics, and added overlays identified where they apply.
- Draw labeled 2 hPa mean sea-level pressure isobars with the 10 m wind barbs
  on 2 m temperature, dewpoint, and theta-e composites. Use the pressure
  record published by each model and refresh older wind-only overlay caches.
- Filter small-scale pressure ripples before tracing isobars across all forecast
  models, including REFS members 1–5. Scale the smoothing to grid spacing and
  preserve missing-data boundaries, contour intervals, and H/L readings.
- Preload all three Overview outlooks when the page opens, starting with the
  Day 1 summaries and warming the remaining days and hazard products in the
  background for faster switching.
- Upgrade global and regional map reprojection to bounded bicubic in
  `sharpmod-rs` (`grid-v3` / `grid-v4` cache keys). In Smooth WebGL rendering,
  use monotone cubic interpolation for both scalar fields and precipitation
  intensity to keep steep gradients from flattening into bands. Choose the
  precipitation type separately and antialias coverage, type boundaries, and
  scalar valid-data edges across one screen pixel.
- Migrate additional Python backend geometry, geography, thermodynamic, and
  planning modules into Rust (`sharpmod-rs`, M15–M20): map overlay polygon
  decoding, containment, image detection, and raster intersection
  (`map_overlay_geometry.rs`); map geography draw order, label decluttering,
  scale bars, and contrast (`map_geography.rs`); locator bounds, overlay spec
  exclusivity, and inspection formatting (`locator_geometry.rs`); ERA5 geodesic
  grid selection, dewpoint, and vorticity math (`era5_math.rs`); isotherm
  crossing, vertical interpolation, and 6 km CAPE eligibility
  (`vertical_profile.rs`); and forecast timeline state, animation planning, and
  ensemble ledger validation (`timeline_ledger.rs`).
- Migrate remaining Python visualization, provider, cache, validation, and
  export logic into Rust (`sharpmod-rs`, M21–M32), wiring existing Python
  callers lazily to `sharpmod_rs` while preserving public contracts and
  exceptions: theme contrast, semantic palettes, tier scales, and box field
  ramps (`viz_colors.rs`); hodograph height-level placement, Skew-T surface
  label packing, and unit suffix splitting (`chart_layout.rs`); Open-Meteo
  access inference, credential redaction, URL/host handling, cycle flooring,
  and surface height interpolation (`openmeteo_logic.rs`); box-sounding CSV,
  antimeridian-safe GeoJSON cells, and export formatting (`box_export_format.rs`);
  IGRA2 station/header selection and ERA5 grid scalar/vorticity math
  (`igra2_selection.rs`); HD/UHD PNG density scaling, hour-cache key prefixes,
  and IFS request checks (`render_and_cache_rules.rs`); hodograph locator bounds,
  county tile decoding, global linework filtering, and overlay projections
  (`locator_tiles.rs`, `locator_overlay_geom.rs`); Skew-T HGZ/CAPE buoyancy
  polygons and inset cursor readouts (`skewt_buoyancy.rs`); index-board, SHIP,
  and custom-panel formatting and barb decomposition (`board_formatting.rs`);
  export composition layout, PNG verification, render-patch validation, box
  sequence hours, and observed filename tokens (`export_layout_rules.rs`); and
  SharpTab physical-range clamps, download-progress windows, bridge parameter
  validation, and surface index validation (`profile_and_progress_rules.rs`).
- Migrate additional Python provider, overlay, sounding, analysis, bridge,
  domain, and export-path rules into Rust (`sharpmod-rs`, M33–M44; 94 PyO3
  functions registered in `REQUIRED_RUST_CAPABILITIES` under
  `BACKEND_API_VERSION = 7`), wiring 19 existing Python modules lazily to
  `sharpmod_rs` while preserving public contracts and exceptions: SPC convective
  outlook rules (`spc_outlook_rules.rs`); storm report formatting, filtering,
  view, URL, and cache rules (`storm_report_rules.rs`); ECCC GeoMet
  rotated-grid projection, cycle flooring, and capabilities parsing
  (`geomet_grid.rs`); radar scan selection, mosaic bounds/sizing, and
  nearest-site rules (`radar_rules.rs`); surface observation wind state,
  decluttering, rings, descriptions, and CSV export (`surface_overlay_rules.rs`);
  overlay marker hit testing and place-name geometry (`overlay_hit_testing.rs`);
  UWyo sounding thinning, metadata parsing, and station catalog lookup
  (`uwyo_rules.rs`); box-mean profile composition, log-pressure interpolation,
  and centroid math (`box_mean_rules.rs`); ensemble threshold validation and
  count reconciliation (`threshold_rules.rs`); bridge request framing and
  RFC3339/UTC time validation (`bridge_protocol_rules.rs`); model domain bounds,
  antimeridian longitude segments, and forecast-hour filtering
  (`model_domain_rules.rs`); and SharpTab lapse rates and export path probes
  (`sharptab_lapse_and_paths.rs`).
- Shorten the Soundings sidebar controls tab label from `Sounding controls` to
  `Controls`.
- Update `docs/RUST_BACKEND.md`, `README.md`, and `frontend/release-notes.json`
  for v3.11.0.
- Update dependency pins for Ruff (`0.17.4` → `0.17.5`, mirrored in
  `installation.txt`) and `sharpmod-rs` `base64` (`0.22.1` → `0.23.1`) and
  `libloading` (`0.9.0` → `0.9.1`).
- Update GeoMet cycle selection, map label visibility, and SPC archive sorting
  to satisfy current stable Rust lints.

### Fixed

- Keep Overview outlook category hover tooltips above sibling buttons under
  WebGL Liquid Glass so hovered labels do not clip behind adjacent icons.

- Show the abbreviated UTC weekday beside the Valid label with compact spacing
  in Model Viewer and include it in the forecast scrubber's time announcements.
- Start precipitation-type composites at the model's first eligible forecast
  hour. When selected early, advance the Model Viewer to that hour and use
  only eligible hours for the forecast timeline and playback.
- Restore HRRR 1 km reflectivity and precipitation-type shading with isobars
  and 1000–500 mb thickness contours. Read instantaneous forecast records
  when the first eligible hour is F001 and keep the trailing windows for
  accumulated precipitation and maximum updraft helicity.
- Extend the shared interface motion to Overview outlook controls and
  disclosures, the Soundings sidebar, Live Tracking controls, Layers
  settings, and Draw Forecast. Let outgoing forecast pickers finish closing
  when switching directly between them. Respect the system's reduced-motion
  preference and keep keyboard focus on the active controls.
- Keep pressure centers, hPa labels, and thickness labels readable where the
  overlays meet. A transparent layer no longer hides pressure or thickness
  from another visible layer, and thickness labels update with the map theme.
- Detect global pressure centers across the antimeridian and refresh cached
  pressure geometry. Include the current grid and contour cache files in map
  cache expiry and size limits.
- Check both accumulation endpoints before offering GDPS and RDPS six-hour
  precipitation-type maps at intermediate forecast hours.
- Update native desktop tests for expanded forecast catalogs, connected contours,
  and the Rust bridge used with the Python scientific backend.

### Removed

- Remove the retired HRW WRF-ARW, HRW WRF-NSSL, and HRW FV3 choices from the
  Model Viewer and Soundings selectors.

## [v3.10.0] - 2026-11-25

### Added

- Add NOAA WPC Day 1–3 Excessive Rainfall and Winter Weather outlooks to
  Overview and Model Viewer, with forecast discussions when available. The
  winter outlook includes overall impact, snow amount, ice accumulation, snow
  load, and blowing snow.
- Add an opt-in Cloudflare Worker for the hosted web app. Route eligible reads
  to OVH, limit edge traffic, cache public assets, and publish independent
  origin, HRRR, MRMS and stable-release status.
- Add 1 km AGL Reflectivity, 0–3 km AGL CAPE, Surface-Based CIN, and
  Surface-Based LCL Height to HRRR and RRFS. Offer the matching NOAA fields
  in RAP, GFS, REFS Mean, and archived NAM runs where published. Add
  Surface-Based CIN from MSC Datamart to GDPS and RDPS. The 1 km map shares
  the composite reflectivity dBZ scale, and the other fields use their
  stepped CAPE, CIN, and LCL scales.
- Add an Ensemble category to the Model Viewer forecast picker. Find the
  individual REFS members and open NOAA's REFS ensemble mean for 500, 700, and
  850 mb geopotential height and wind. Check the published fields for the
  selected run and forecast hour, from F001 through F060.
- Add a Guidance category to REFS Mean parameters with SPC GREFS tornado,
  hail, and damaging-wind probabilities for four-hour and full 24-hour windows.
  The maps use the SPC GREFS viewer's color bands, and the timeline follows the
  selected product's valid forecast hours.
- Add REFS Mean maps for 2-m temperature, 2-m dewpoint, and precipitable water.
  Both surface maps include labeled mean sea-level pressure contours every
  4 hPa and 10-m wind barbs. The precipitable water map includes 700 mb wind barbs
  and a scale labeled in fractional inches.
- Add REFS Mean Surface-Based CAPE Min/Mean/Max and Most-Unstable CAPE Mean
  under Instability using the application's CAPE color scale and 0–6 km mean
  bulk shear wind barbs, with a Field selector for Ensemble Minimum, Ensemble
  Mean, and Ensemble Maximum on Surface-Based CAPE.
- Add REFS Mean 0–3 km and 0–1 km Storm-Relative Helicity under Wind Shear
  using the application's SRH color scales and m²/s² units.
- Add REFS Mean Energy Helicity Index (0–1 km and 0–3 km AGL, derived from
  SPC REFS ensemble-mean SBCAPE and SRH), Supercell Composite (derived from
  SPC REFS ensemble-mean MUCAPE, 0–3 km SRH, and 0–6 km bulk shear), and
  Significant Tornado Parameter under Composite Parameters using the
  application's EHI, SCP, and STP color scales.
- Add REFS Mean 4-h and 24-h maximum 10-m wind speed (under Surface, kt) and
  4-h and 24-h maximum reflectivity (under Radar, dBZ) using the application's
  surface-wind and reflectivity color scales and forecast-window schedules.
- Add REFS Mean 1-h QPF and Dominant Precipitation Type under Precipitation
  with SPC REFS consensus rain, snow, freezing rain, and mix color bands in
  inches.
- Add REFS Mean 3-h, 6-h, 24-h, and 48-h QPF Mean under Precipitation using
  the application's precipitation color scale in inches and each accumulation
  window's forecast schedule.
- Add ECCC Canadian HRDPS (2.5 km continental rotated grid, 00/06/12/18Z runs,
  hourly F000–F048) under Regional (Maps only) via MSC Datamart with 20 map
  parameters: 500/700/850 mb Height & Wind, 10 m AGL Wind Gusts, 2 m AGL
  Temperature, Dewpoint, Relative Humidity, and Theta-e with 10 m wind barbs,
  Precipitation Type & Rate (`in/h`), 6-h/12-h/24-h/Total QPF, Total Snowfall
  (10:1), 700–500 mb Lapse Rate, Surface-Based CAPE, Surface-Based LCL Height,
  Surface–500 mb Bulk Shear, 0–3 km SRH, and 0–3 km EHI.
- Add DWD ICON Global under Global. The 21 forecast maps include 500/700/850/925 mb
  height and wind, near-surface temperature, dewpoint, relative humidity and
  theta-e, sea-level pressure and 10 m wind, precipitation type and rate,
  6/24/48/120-hour and total QPF, precipitable water, 700–500 mb lapse rate,
  mixed-layer CAPE, surface LCL, and surface–500 mb bulk shear. The 6-hour
  maximum 10 m gust map uses the supplied 15–75 mph scale. Forecasts run hourly
  through F078 and every three hours thereafter to F120 or F180 by cycle.
- Add `Updraft Helicity: 0-3 km AGL (run max)` (`0-3km UH Max`) and
  `Updraft Helicity: 2-5 km AGL (run max)` (`2-5km UH Max`) under Explicit
  Convective across all models publishing hourly MXUPHL (HRRR, RRFS-A,
  NAM 3 km CONUS, REFS Members 1–5, and HiResW), computed as the run-to-date
  maximum from F001 through the selected forecast hour.
- Add `Supercell Composite` (`SCP`) and `Significant Tornado Parameter` (`STP`)
  to REFS Members 1–5 (`refs-m1`–`refs-m5`) under Composite Parameters using
  published surface-based CAPE/CIN, 2-m temperature/dewpoint LCL height, 0–3 km
  / 0–1 km SRH, and 0–6 km bulk shear from the reduced REFS member stream.
- Add `Surface-Based CIN`, `Surface-Based LCL Height`,
  `Energy Helicity Index (EHI): 0-1 km AGL` and `0-3 km AGL`, and `1-h`, `6-h`,
  `12-h`, `24-h`, and `Total QPF` across REFS Members 1–5 (`refs-m1`–`refs-m5`).
- Add `1-h Snowfall` under Winter Weather for REFS Mean (`refs`, from SPC REFS
  Zarr `snow_01h_acc_mean`) and REFS Members 1–5 (`refs-m1`–`refs-m5`, derived
  from consecutive cumulative `ASNOW` records) using the 0.1–60 in snowfall
  color scale.
- Add an in-app GitHub star notification for `ShianMike/SHARPpy-Reimagined`
  that appears after a few cooled-down interactions and 30 seconds of
  inactivity while the window is visible and no Release Notes or update review
  dialog is open. Clicking **Star on GitHub** stars the repository directly via
  the Rust/Tauri backend and GitHub API when an authorized local GitHub
  credential (`GH_TOKEN`/`GITHUB_TOKEN`, `gh auth token`, or
  `git credential fill`) is available, or opens the repository in the browser
  otherwise. Include **Not Now** (7-day snooze) and **Don’t ask again**
  dismissal options, preserve the choice across sessions and settings resets,
  stop prompting after a successful star, and never star without explicit user
  consent.
- Add `5×` and `6×` playback speed options in **Settings → Playback** and on
  the **Model Viewer** and **Live Tracking** timelines.

### Changed

- Restyle the Overview outlooks with the app's glass surface, a prominent risk
  summary, compact category and product icons, aligned UTC timing, and a
  continuous forecast discussion reader.
- Refresh the README gallery with full-resolution v3.10.0 screenshots of
  Overview, the REFS Mean parameter picker and F043 precipitation map, Live
  Tracking, and Soundings.
- Start Model Viewer panels with Road networks and Rivers off by default.
- Preserve subtle map shading and frame-to-frame color changes in forecast and
  sounding GIFs while keeping cropped-frame compression.
- Print the app version in the header of forecast map PNG, GIF, and WebP exports.
- Keep labeled **Sources** and **Sounding controls** tabs visible at the top
  of the Soundings sidebar. Reopening the sidebar restores the last view.
- Restore NAM and NAM 3 km CONUS in the CONUS model selectors as archive-only
  choices. Default to the final published 3 November 2026 06 UTC run and
  allow earlier dates.
- Refine the Model Viewer forecast picker with underlined category tabs,
  a searchable model list with aligned grid spacing, and a highlighted current model.
- Use the same 20–80 kt wind shading and legend for the 700 and 850 mb maps
  across all supported models.
- Use a 20–140 kt wind scale with 1 kt color steps for 500 mb Height and Wind
  across supported models.
- Set the application and package versions to 3.10.0.
- Migrate additional Python backend compute, planning, and I/O modules into
  Rust (`sharpmod-rs` and `sharpmod-weather`, M9–M14): model field and HTTP
  byte-range planning, NOAA RRFS/REFS NOMADS inventory and provenance handling,
  derived convective/hazard/winter/fire indices and fast effective STP/CIN,
  box grid regions/lattice/transects/statistics, sounding profile decoder
  cleanup and bridge gzip/TTL/storage caching, and batch extraction manifest
  loading, containment, and SHA-256 fingerprinting.
- Replace the plain sounding loading badge with a centered status overlay
  covering initial rendering, profile recalculation, updated sounding redraws,
  preview-ready locator refinement, and centered workspace loading states.

### Fixed

- Install the existing Zarr codec in Rust CI so the REFS Blosc decoding test
  runs in the standalone test environment.
- Show separate Rain, Snow, Freezing rain, and Mix color tables with weather
  icons for REFS Mean 1-h QPF. Stack the tables in a single column in forecast
  exports. The interactive scale reports amounts in inches.
- Label geopotential height contours with their values in decametres on height
  and wind maps. Refresh saved contour frames when the source fields are
  available and retain earlier geometry when a refresh cannot be loaded.
- Preserve exact contour coordinates when reading compressed forecast frames
  from disk.
- Make geopotential height contours easier to follow in dark mode with pale gold
  strokes, contrasting outlines, and larger numbers that match the lines.
- Fix the 5-control forecast toolbar width and spacing so model names, UTC cycle
  hours, `Forecast hour` labels, and ensemble field variants display without
  premature truncation or multi-line wrapping.
- Align forecast catalog, cache, cancellation and precipitation tests with
  the products, cycles and request paths each model supports.
- Check HRDPS availability in Overview through MSC Datamart and show its
  map-only capability in the box inspector.
- Wait for the selected forecast hour's inventory before loading its fields
  and contours so unavailable accumulation windows do not trigger requests.
- Verify the map detail defaults in Model Viewer and Live Tracking, and keep
  the forecast palette tests within the frontend's source boundaries.
- Update the map legend tests for the WPC winter layer and the forecast
  discussion reader. Reduce repeated model-selector interactions, isolate the
  radar error-state test, and reuse the GIF test decoder.
- Run frontend performance tests without treating the GIF benchmark's type
  declarations as a test suite. Check the desktop sidecar process ID on
  every supported platform.
- Fit the release highlights into the What’s New dialog at the minimum
  desktop window size.
- Keep the background outline of Skew-T lapse-rate labels stable across
  repeated renders by drawing it with the same font as the label.
- Unify Live Tracking's Surface observations layer and controls with Model
  Viewer so both views use the shared worldwide METAR snapshot, keep reporting
  station markers visible through pan and zoom, and show station plots at
  closer scales without querying separate per-frame nearby-station snapshots.
- Check REFS Mean (`refs`) availability in Overview (`model_status`) against
  NOAA/NCEP NOMADS map inventories and include it in the models catalog as a
  map-only model instead of rejecting it as missing from the forecast
  catalogue.

### Security

- Update the locked Rust URL, cookie, and filesystem dependencies and the
  HDF5 reader's cache dependency to versions with upstream fixes.

## [v3.9.0] - 2026-11-21

### Added

- Add a Spotter Network layer to local Live Tracking. Show positions updated
  in the last 10 minutes and distinguish chase-cam affiliates. Share one
  refresh across panels and pause it while viewing past radar frames.
  Show the public display name, last position time, and reported movement
  when inspecting a marker. Click or tap a marker to hold its card open.
- Restore Surface observations in Model Viewer. Load a shared, cached worldwide
  METAR snapshot, keep a marker for every reporting station during pan and zoom,
  and show station plots at closer scales. Show the reporting station count and
  the observation snapshot time in Layers.
- Draw, edit, and remove custom categorical, tornado, hail, and wind outlook
  areas on the forecast map. Use the Move area tool to drag an entire contour,
  or add and move vertices to reshape it. Round corners through edits and exports.
  Keep the draft stroke connected through the last vertex and prevent stray
  triangles as the outline updates.
  Generate surrounding lower-risk contours that can be selected and adjusted
  directly on the map or from the risk picker, with fewer edit handles and
  less overlap at wider zooms. Pick an outlook type and risk level, then start
  drawing directly from the picker. Match risk swatches to their map colors,
  preview conditional-intensity hatch patterns, and highlight the selected
  risk. Drag the picker by its header and keep it open while using the map.
  Switch to Outlines only to view and export risk boundaries without obscuring
  the map. Open Areas to manage existing contours. Open Copy outline to choose
  any saved Marginal through High contour, then select tornado, hail, or wind
  and click a probability to apply it. Reuse the copied outline from any
  hazard tab during the same session.
  Use about two miles between automatic risk contours. Adjusted lower
  contours bend where needed to keep that clearance around higher risks.
  Keep conditional-intensity hatching inside the matching probability area.
  Undo and redo draft edits with Ctrl+Z, Ctrl+Y, or the controls beside the
  drawing progress above playback. Save authored areas on the device. Hide
  station markers, station labels, and the previous map selection while
  drawing and exporting. Export any visible outlook to PNG from its risk tab.
  Add the author or team and outlook day before exporting. Use consistent
  typography for outlook details, the unofficial forecast notice, and map credits.
- Add a Rivers switch under Layers → Map → Map details. Toggle river lines,
  waterway labels, and wide river fills independently of lakes and oceans.
  Save the setting per map panel.

### Changed

- Use compact frosted-glass rows in the forecast point inspector with values
  and units together, more space for descriptions, and a clear active panel.
- Combine the Layers categories and panel selector into a compact toolbar
  that wraps when the popup is narrow.
- Use compact icon buttons with hover and keyboard labels for outlook products
  in the SPC briefing. Remove the tagline from the Overview header.
- Simplify the sounding recovery dialog with aligned UTC times, a quieter
  last-viewed marker, and clearer restore and discard actions. Close it after
  a discard is saved so a quick refresh cannot bring back the discarded copy.
  Show the autosave state on one line in the sounding sidebar.
- Use compact rows in Open soundings with aligned forecast hours and valid
  times, a slim active marker, and consistent close targets.
- Shorten the waiting and download messages for model soundings to the current
  stage and model, with transfer figures when available.
- Set the Skew-T lapse-rate bracket to −25 °C and the effective inflow
  bracket to −15 °C, with the height and helicity tags centered above it.
  Lift the brown lapse-rate tiers to readable amber on dark plots and add
  a bolder value and bracket for clearer reading over the grid.
  Use 70% of the original opacity for the focused sounding's temperature
  and dewpoint strokes.

### Fixed

- Share concurrent revision probes for the same model GRIB file across fields.
  Keep revision checks for later loads and preserve independent cancellation.
- Reuse palette lookups for model shading samples in the same color band and
  wrap texture coordinates only across the date line.
- Keep in-flight forecast preloads when playback advances and the same hours
  are still in the look-ahead window. Release loads that fall outside it or
  belong to a previous model, run, or panel configuration.
- Update only the affected forecast-hour cache row, and skip the cache
  watcher when the picker is closed and there is no download status to report.
- Keep the displayed map layers when only the forecast capture time or
  readiness changes. Refresh label layout when its inputs change.
- Reuse storm-report captions during playback while the flat map view stays
  still. Reposition captions as the camera moves, and reduce work when
  checking nearby map labels for overlap.
- Remove selected forecast frames directly when the memory cache fills.
  Keep the existing cache budget and retain frames still in use.
- Keep recently edited sounding images in the render cache. Reopening a
  view after a few edits can reuse its saved PNG.
- Use wind measurements to choose the shared animation axis and reserve PNG
  encoding for the playback frames. Keep the same clipping and edited winds.
- Keep the previous sounding session in place when recovery is deferred.
  Saving the current session updates its checkpoint and retains the deferred copy.
- Reuse radar projection grids when switching between sites or scan geometries
  that fit within the existing memory limit. Decode high-precision radar readings
  directly into the gate grid.
- Reuse normalized station names and IDs while searching the same catalog.
- Decode WebP animation frames directly into byte buffers and assemble the
  lossless export without intermediate frame copies.
- Skip model payload reads when calculating Storage totals and pruning cached
  files. Validate payloads when opening them or reporting forecast readiness.
- Keep generated benchmark and verification artifacts out of the frontend lint scan.
- Keep the map runtime and backend client within the frontend file size limit.
  Move forecast download fixtures into test support and make browser checks
  for sounding fetch and station catalog loading deterministic.
- Resample global and regional model fields from their native values before
  map shading to reduce repeated grid blocks. Wrap global grids at the
  antimeridian and preserve the model coverage and missing cells.
  Keep previously cached frames available when their source data cannot be reloaded.
- Load sounding animation hours by the original model ID and run, including
  GDPS, RDPS, and models with different names in the picker. Preselect the last
  two hours when opening animation from the final forecast hour.
- Blend overlapping drawn risk fills in severity order so the globe shows the
  full area inside each outline.
- Keep valid Spotter Network positions visible when the provider sends
  malformed text. Omit names that cannot be decoded.
- Keep native model-field cache reservations compatible with Rust 1.88 and
  stable Clippy. Update the native forecast tests to avoid a needless clone
  and verify cancellation with a held response.
- Account for tiny grayscale raster differences seen in repeated uncached Qt
  renders when checking sounding PNG parity. Keep exact checks for colored
  pixels, transparency, dimensions, and sounding metadata.
- Publish tested Apple Silicon and Intel preview DMGs when Apple notarization
  is disabled. Include both packages in the release checksums and GitHub
  build attestations.

## [v3.8.6] - 2026-11-19

### Fixed

- Restore model sounding downloads that use the NOMADS geographic subset.
  The Rust downloader now checks cached GRIB files directly and lets model
  retrieval fall back to indexed downloads when the subset is unavailable.
- Request the combined 0.25° ECMWF IFS feed explicitly so standard IFS
  soundings receive both pressure levels and surface fields.
- Remove Canadian GeoMet pressure levels at or below the verified terrain
  height before validating the sounding.
- Use J/kg for HGZ CAPE and ECAPE, and J/kg/m for NCAPE in Severe sounding
  images so the units render correctly.

### Added

- Build the desktop app for Ubuntu 24.04 x64 and macOS 15 on Apple Silicon
  and Intel. The Linux package and macOS disk images include the scientific
  backend and verify model and WRF dependencies, file-sounding import, and
  Severe and Winter rendering after installation.

### Changed

- Include the tested Linux package in GitHub releases and support
  publishing macOS disk images with Apple signing and notarization. On Linux
  and macOS, Settings → Updates links to GitHub Releases for manual installs.
- Cache Ubuntu package downloads and compiled macOS dependencies in GitHub
  Actions. Reuse PyInstaller's ad-hoc signatures for Mac test packages and
  keep the installed runtime checks on every build.
- Build the Rust sidecar in the Windows bridge job and run the frontend
  lifecycle tests with the Python fallback.

## [v3.8.5] - 2026-11-19

### Fixed

- Verify Windows upgrades with fixtures that represent files owned by the
  previous installation's runtime inventory. Exercise both the installer and
  the app's updater while checking that saved soundings survive.
- Keep the native parcel and WRF column code compatible with stable Rust's
  Clippy checks and the Rust 1.88 build. Install the existing WRF dependencies
  for the Rust CI tests that read NetCDF profiles.
- Keep Storage readable when the optional native extension is unavailable.
- Build the matching Rust sidecar for the frontend lifecycle check. Scope
  the sounding cancellation assertion to the source form so that recovery
  status can appear at the same time.
- Restore the shared hover color on appearance, unit and playback choices.
  Exercise the current layer editor, playback handoff, sounding sidebar and
  Overview repository link in the browser suite.
- Keep the current map visible during playback while the next frame's enabled
  overlays load. Use the destination hour's product inventory and retain the
  prepared fields and overlays until the panels draw them. Keep Live Tracking
  frames through minute changes and bitmap cache eviction, and reuse the
  freshly loaded radar scan when playback returns to Live.
- Keep prepared fields and overlays available throughout forecast export
  capture. Discard a capture if its forecast selection or layer settings
  change during rendering.
- Keep observed UWyo soundings usable when reported pressure or height repeats
  or arrives out of order. Select consistent measured levels before analysis
  without changing their values or relaxing portable sounding validation.
  Report unusable observed profiles as sounding data errors.
- Try the next explicitly configured observed provider when downloaded levels,
  optional omega arrays, coordinates or timestamps fail validation. Preserve
  the selected provider's measurements, masks and provenance without combining
  archives.
- Roll back observed NPZ and metadata files when opening is canceled or later
  decoding or registration fails, and retain files that a rendering or recovery
  request still owns after cache eviction. Avoid deleting neighboring cache IDs.
- Retain profiles in the open sounding list while background opens put pressure
  on the bounded source cache. Release that retention when a profile closes,
  serialize open-list synchronization, and preserve source ownership when an
  in-flight entry is re-added after eviction.
- Protect open profiles before model-animation loading with one retention
  acknowledgement instead of requesting scientific analyses for every open
  profile solely to update its LRU position.
- Roll back model, ERA5 and WRF cache outputs if decoding, cancellation or
  registration fails after extraction. Preserve the original source files and
  shared model-hour cache.
- Copy each edited sounding column once per edit transaction and reject
  incomplete storm-motion edits before applying temperature or dewpoint edits.
- Reject invalid HRRR Zarr chunk dimensions, numeric dtypes and point indices
  before sampling, while retaining partial edge chunks and C/Fortran storage.
- Try GRIB when an HRRR Zarr analysis is missing, unreadable or has malformed
  metadata. Keep cancellations from starting another download and stop queuing
  Zarr chunks after a retrieval failure.

### Changed

- Align the application, frontend, native packages and health metadata at
  v3.8.5. Update the README, usage guide and in-app release highlights.
- Replace solid grey fills in the recent Overview, Settings, point inspector,
  session recovery and export panels with a shared translucent glass inset.
  Keep one blur layer per sheet and opaque surfaces for low graphics,
  reduced transparency or browsers without backdrop-filter support.
- Reduce scrolling in Layers with a separate settings area, compact
  pixel-rendering choices, a persistent color key and source/explanation text
  behind Details & source. Keep loading
  and error states visible, and open one weather-layer editor at a time. On
  narrow windows, switch between the layer list and its editor with a back action.
- Redesign the point inspector with compact readings, aligned values and
  units, an active-panel indicator and selectable rows for switching map
  panels. Add coordinate copying with success and failure feedback, keeping
  the sounding action accessible while readings and source details scroll.
  Keep secondary map controls clear of the inspector on narrow windows and
  remove the redundant Layers shortcut from the inspector header.
- Redesign Workspace settings with a compact saved-setup summary, current
  panel count and theme, and a distinct reset section that explains which
  work is kept and groups confirmation actions together. Align the saved
  status and retained-work note with the card padding using text-only labels.
- Combine update availability and automatic check timing into one concise
  message in Settings, removing the separate schedule divider.
- Replace the static Overview welcome cards with a compact SPC briefing for
  Day 1, Day 2, or Day 3. Show each day's latest issuance, official UTC times,
  outlined risks and the states partially covered by the highest risk.
  Match the SPC polygons to bundled Census boundaries. Follow the current
  clock independently of model and live-history selections.
  Include tornado, wind and hail for Days 1–2,
  plus combined severe probability for Day 3. Refresh while open and label
  upcoming guidance. Remove the embedded map and heading shield. Keep
  shortcuts to forecasts, live tracking and soundings.
- Redesign Appearance, Units and Playback with consistent choice cards,
  descriptive labels, responsive layouts and visible keyboard focus. Add 3×
  and 4× playback to both forecast and live timelines and save the selected
  speed across app restarts.
- Show the current app version beside the Overview title, using the same
  package metadata as Settings → Updates. Invite users to star the project
  through the Overview footer's GitHub link and the repository README.
- Open backend details from a compact info icon in Overview and Logs. Show
  version and runtime details directly when the backend is ready.
- Draw matching cyan Skew-T brackets with capped ends and labels directly on
  the plot, aligned to −35 °C for both the Severe HGZ and Winter DGZ.
- Give the sounding locator a visible outline and remove its tiny color scale
  from displayed, copied and saved images. Document the current locator in
  the user and image integration guides.
- Use thinner, softer center axes and dimmer speed labels in both hodographs.
- Move the Severe sounding's wet-bulb zero height from the Skew-T annotation
  to a text readout directly below ECAPE.
- Space the Severe sounding's SFC, LCL–EL and EHI layer labels so the range
  endpoints and units are easier to read.
- Draw the green mixing-ratio labels directly on the Skew-T grid.
- Space Fahrenheit and humidity units and STP qualifiers in the Severe
  diagnostics. Use superscripts for shear, significant-severe and CAPE-family
  units. Set PWAT's inch unit in the same size as its value.
- Keep the sounding source form at its full height above the open profiles.
  Put the observed date and launch on one row on short windows and use the
  sidebar to reach content when it needs more room.
- Make Create GIF the primary action in sounding animation and keep WebP as
  another format choice. Group Save and Copy with the finished file and give
  playback and export controls room to wrap on narrow screens. Give the frame
  picker its own shortcuts, a visible selection limit, and aligned profile
  tiles that keep each UTC timestamp together. Separate sounding details,
  frame selection and timing controls with subtle divider lines.
- Use a compact restore dialog with source and valid time for each saved
  sounding. Place Last viewed beside the title and wrap source details on the
  line below. Scroll only the saved-soundings list, keeping the heading,
  description and actions in place. Group recovery in the sounding sidebar
  and distinguish a previous session from the current session's save status.
- Move observed-provider fallback, pre-save validation, NPZ/metadata assembly,
  observed bridge registration and opened-profile cache ownership into Rust.
  Retain the existing provider adapters, public schemas, archive decoders and
  validated atomic output transaction.
- Move display thermodynamic indices, pressure-weighted humidity, precipitable
  water, lapse rates and inferred temperature advection into Rust, preserving
  the pinned SHARPpy sampling, masks and conversion constants. Compute TEI,
  ESP, WNDG, significant-severe, SHIP and the complete MMP predictor natively.
- Share portable NPZ archive, array, scalar and physical validation through one
  native boundary. Move NPZ/JSON pair publication, cancellation and rollback
  ownership into Rust while retaining matching generations and recovery files
  when restoration fails.
- Move model, ERA5 and WRF opening, metadata assembly and registration into
  native transactions behind the existing CLI and bridge interfaces.
- Select WRF NetCDF point hyperslabs and adjacent staggered wind cells before
  materializing scientific arrays. Transform only the selected columns in Rust.
- Run ECCC GeoMet point scheduling, exact run/time checks and normalization in
  Rust. Move Open-Meteo point orchestration and column assembly into Rust while
  retaining its single-request billing and credential-aware HTTP adapter.
- Plan HRRR F000 Zarr metadata, schedule bounded chunk requests and normalize
  point profiles in Rust. Reuse the native pooled HTTP client and retain
  numcodecs for compressed chunks, current caches and the GRIB fallback.
- Move NOMADS geographic subsets and the permissive Herbie transfer fallback
  into Rust, including local byte ranges, HTTP 200 responses that ignore Range,
  atomic publication and cancellation of stalled reads.
- Assemble sounding edit targets, inspection records and original edit values
  in Rust while retaining the existing Qt plot transforms and public shapes.
- Check the new required native operations when selecting the Rust backend so
  stale source-development wheels report the existing rebuild guidance.

## [v3.8.4] - 2026-11-17

### Added

- Offer Restore previous session after reopening the app, including original
  sounding sources, completed profile edits and undo/redo history, selected
  times, chart options, and the selected Severe or Winter view. Store recovery
  copies locally and separately from temporary weather caches; show save
  progress and failures, and preserve the saved session after backend restarts.
  Allow deferring restoration or starting fresh without closing current work.
- Remember forecast export resolution, frame duration and panel/layout scope
  across dialog reopening and app restarts. Keep a saved layout choice when
  temporarily using a single map, and restore it for multi-panel exports.
- Add Next 6 hours and Next 12 hours selections from the current forecast
  hour, including the endpoint, and an Every 3 hours shortcut for thinning
  selected hours. Support Shift-click and Shift-Space to select or clear a
  range using only available forecast hours.

### Fixed

- Give sounding recovery controls and data handling distinct module names so
  Windows builds resolve the prompt and save-status components correctly.
- Recover from cached sounding PNGs with invalid headers, empty content,
  excessive size or missing files by discarding stale cache references and
  rendering again. Check new standard and interactive image headers and size
  before publishing, clean up failed render output, and bound disk reads by
  the bridge's image-response limit.
- Reject invalid sounding animation ranges and incomplete storm-motion edits
  before starting a render worker, with structured request errors. Normalize
  drag target IDs before matching native edit points, and share cached images
  when Severe/default time selections are omitted or stated explicitly.
- Normalize Windows and Unix upload paths to the same displayed sounding file
  name. Reject empty path components and invalid upload data before writing;
  remove staged files if decoding, summary assembly or registration fails.
- Reject zero-dimension sounding PNGs and malformed IHDR lengths before returning
  an image through the bridge, using the same native check as CLI PNG reports.
- Keep storm-report hazard filters and event windows independent for each
  Model Viewer and Live Tracking panel. Preserve the choices across layout
  changes and restarts, migrate existing shared selections, and reset each
  workspace without changing the other workspace's report settings. Load
  live-history playback with each panel's own report choices.
- Load every enabled storm-report, SPC outlook and isobar overlay for all
  selected forecast hours and panels before export capture. Wait for current-time
  overlays and their rendered layers before saving PNG, GIF or WebP frames,
  with explicit failures for unavailable requested overlays.
- Remove obsolete installed runtime code, native wheels and package metadata
  during Windows installer and in-app upgrades at the registered install path.
  Record the previous runtime files before installing the new ones. Fresh
  destinations never prune existing files. Validate paths before copying or
  deleting, reject links and junctions, and report locked files.
  Preserve current runtime files, unknown documents, saved soundings, preferences
  and session recovery. Verify stale-file removal in direct and public-updater
  acceptance alongside the existing rendering and restart checks.
- Keep another panel's shared field acquisition alive when its original
  consumer cancels, and retry an abandoned shared producer once for a still-active
  consumer. Avoid holding cache locks during Python callbacks, prevent
  cleared in-flight work from repopulating the cache, and join companion work
  before its owning retrieval exits.
- Reject out-of-horizon forecast requests, incomplete trailing-hour windows
  and inventory spans outside a validated GRIB object before field decoding.
- Preserve the original GRIB decode error when a failed decoder closes the
  bounded transfer channel, instead of masking it with a secondary send error.
- Preserve NAM accumulation order and NaN propagation in trailing maxima
  across bounded batches, with native regressions for revision changes,
  independent output ownership, cancellation and cache memory limits.

### Changed

- Install the existing certificate-bundle dependency in standalone Rust CI
  and build the native backend for Windows sidecar lifecycle checks, so real
  sounding-upload, session-recovery and shutdown tests use their required
  runtime interfaces.
- Move standard and interactive sounding PNG cache transactions, staged-file
  ownership, cache alias eviction and response base64 encoding into Rust.
  Preserve the existing Qt render worker, per-sounding render lock, quality,
  parcel/color choices and bounded interactive cache.
- Move interactive sounding request validation into Rust, retaining existing
  chart and panel choices, numeric bounds, the 2000-level edit limit and
  non-destructive request handling. Keep Python as compatibility wiring.
- Move sounding-upload validation, base64 decoding and staged-file ownership
  into Rust. Retain the existing format decoders, metadata, public bridge
  errors and 5 MiB import limit. Share rollback handling with session recovery.
- Route the bridge's sounding PNG dimension check through Rust, sharing the
  header implementation with machine-readable CLI reports without decoding or
  re-encoding image pixels.
- Fit all five forecast-hour shortcuts in one row with Select all/Clear icons
  and compact time-range labels. Retain full accessible names and tooltips.
- Add regression coverage for panel-specific report settings, saved-preference
  migration and restoration, and delayed overlay loading during export.
- Test sounding recovery after source-cache deletion, completed edit history,
  multi-time selection, failed checkpoints, deferred restoration and backend
  restarts. Exercise desktop recovery commands through IPC using the host
  platform's local app origin.
- Share immutable decoded GRIB ingredients between map parameters and panels,
  with bounded memory and separate output arrays. Cache inventories and fields
  by the source object's strong validator and size; check the revision before
  reuse and use conditional requests when downloading its fields. Sources
  without strong validators continue to load without cross-request reuse.
- Decode complete map ranges while other ranges download, retaining ecCodes'
  existing serial decoding lock. Limit coalesced responses to 64 MiB and process
  long accumulation/maxima products in batches so they do not retain every
  forecast hour's decoded grid at once.
- Learn range coalescing, worker counts and compatible mirror preferences from
  completed transfers. Preserve existing request ceilings, byte budgets,
  retries, cancellation and source-size checks, with existing defaults before
  enough measurements are available.
- Choose sounding point-subset versus cloud-range downloads using observed
  transfer/decode costs and the current NOMADS queue. Move request spacing and
  per-request timing into Rust, retaining NOMADS' ten-second spacing and
  excluding cache hits and queue time from completed subset measurements.
- Start required surface or terrain companions alongside pressure-level
  downloads. Reuse bounded companion bytes for up to five minutes, sharing
  invariant F000 terrain within a model run while materializing a separate file
  for each sounding's existing cleanup lifetime.

## [v3.8.3] - 2026-11-16

### Changed

- Keep the lapse-rate position regression in Rust, checking the −30 °C
  column across widget sizes, omega visibility and inflow layer changes.
  Retain the existing value, color, layer-depth and transparency checks.
- Simplify the native radar viewport validation without changing its accepted
  coordinates or range limits, keeping the Rust warning gate clean.
- Keep lossless-frame iteration compatible with current stable Rust linting
  and the existing minimum supported Rust version.

### Added

- Animate selected forecast hours or profiles in a multi-time file in the
  Severe and Winter sounding layouts. Preload the complete selection, keep
  plot axes fixed, and offer playback, scrubbing, GIF and animated WebP exports.
  Keep each animation to 2–12 profiles and preserve open soundings and edits.
- Export the complete two- or four-panel Model Viewer layout as one PNG, GIF
  or animated WebP. Load every selected panel and hour before capture; keep
  each panel's parameter scale, valid time, overlays and credits.
- Add full-color, lossless animated WebP exports using the shared Rust
  encoder in the desktop and browser backends. Capture original-resolution
  PNG frames before encoding, with discrete frames and infinite looping.

### Fixed

- Use distinct animation component and data-module names so Windows builds
  resolve the sounding animation component correctly.
- Anchor the Severe sounding's lapse-rate bracket and value at the −30 °C
  bottom-axis position. Keep the annotation fixed across profiles, omega bars,
  screen sizes and animation frames while retaining the layer's true depth.
  Keep the SFC annotations in their existing −20 °C column.

## [v3.8.2] - 2026-11-16

### Added

- Export the current forecast hour as a lossless PNG alongside selected-hour
  GIFs. Offer HD, Full HD, QHD and UHD output, with the full map, color scale,
  forecast times, displayed overlays and source credits. Copy completed PNGs
  and, on Windows, animated GIFs, with a save fallback when clipboard access
  is unavailable. Keep native GIF copy bounded to 16 MiB.
- Compose an OpenStreetMap-based locator from the displayed Model Viewer
  map into sounding images. Zoom to 6.4 times the displayed map scale and render
  a fresh crop at a density suited to the selected sounding resolution. Make the
  inset 20% taller at the same width, and fill it with the map, selected point,
  displayed layers and parameter scale. Put the location name in the sounding
  header above the map, using coordinates when a name is unavailable. Include the
  locator in displayed, copied and saved PNGs. Omit mismatched forecast
  times and points outside the map; retain the normal image when capture is unavailable.

### Changed

- Move cache-pruning order, expiration decisions and exact byte-budget accounting
  into Rust. Retain stable LRU ties, pinned/protected entries, failed-deletion
  accounting and the existing second-pass retry. Keep filesystem removal with
  the cache owner and retain optional-extension/Python compatibility.
- Move portable-sounding physical quality checks and model-cache entry assembly
  into Rust behind the existing public adapters. Share a single-pass QC scan
  without filtered coordinate arrays; preserve issue order, missing sentinels,
  portable advisory handling, array conversion and the stricter basic-QC checks.
  Retain cache result objects, stable newest-first order, pins/protection and
  optional-extension/Python compatibility. Keep file discovery, archive
  validation and deletion with their existing owners. Keep inspection and
  portable validation available without a working scientific backend.
- Move custom pressure-weighted and unweighted wind means, and custom-layer
  storm-relative helicity, into owned Rust workspaces. Retain exact fractional
  layer-top sampling, pressure interpolation, separate component masks,
  storm-motion subtraction, signed helicity and the existing knot conversion.
  Keep standard-layer caches and the optional-extension/Python fallback; stream
  mean-wind samples instead of materializing interpolation grids. Add an opt-in
  paired public-adapter benchmark with raw samples, source hashes and local
  timing limits.
- Move Ensemble CSV assembly into Rust, retaining field order, missing-value
  blanks, timestamps, quoting and member outcome and denominator rules. Stream
  formatted rows in bounded batches and keep the existing Python fallback.
- Fingerprint profile metric cache inputs in Rust from immutable data/mask
  snapshots, including shape, dtype and revision. Detect in-place edits while
  retaining read-only, masked, strided and nonnumeric-column compatibility.
- Move provider surface-row filtering, saturation checks and aligned column
  assembly into Rust. Share the verified ground-row contract with the native
  GRIB decoder; preserve provider result objects, units, level order and the
  explicit Python fallback.
- Reduce MMP wind endpoint pairs in Rust without allocating a matrix or
  changing the existing interpolation, regression coefficients, knot-to-m/s
  conversion or missing/overflow behavior. Retain Python-science compatibility.
- Sample every captured forecast hour and its scientific color ramp for one
  stable 256-color GIF palette. Capture every selected hour at the requested
  resolution before encoding; retain smooth pixels and discrete looping frames.
- Add opt-in Rust sounding-render and browser GIF-export benchmarks with
  source and environment metadata, raw phase samples and decoded-output checks.
  Identify older measurements as historical and keep active test budgets separate.

### Fixed

- Install the matching extension before running Rust adapter tests in CI, and
  isolate the tests that replace the shared Python backend during comparisons.
- Draw hodograph motion, mean wind and ring labels without background plates
  so the traces and rings behind them remain visible.
- Keep the Skew-T SFC label, inflow heights and helicity values, and the
  lapse-rate bracket and label in place when omega bars cross them.
- Preserve pin/provenance metadata when a cache access timestamp is malformed
  or non-finite; use the metadata file's modification time for retention instead
  of discarding the entry's metadata. Recheck active leases at the removal
  boundary so a lease acquired after a prune/clear scan blocks deletion.
- Keep cache listings and Storage available when optional metadata contains
  list/dictionary values or a null source-field list. Preserve pinned cache
  payloads and source metadata. Native entry presentation also normalizes
  non-finite access times and ignores non-iterable source-field metadata.
- Retain GIF worker startup, message and encoding errors so later frame writes
  fail instead of waiting forever. Release failed workers and queued chunks,
  avoid creating a worker for an already cancelled operation, and start the
  encoder only after all selected lossless map captures are ready.
- Invalidate both captured map buffers when the camera moves or the map resizes,
  preventing a new basemap from being combined with an older weather overlay.
- Keep fractional and small scientific color-scale labels distinct in forecast
  PNG/GIF exports and sounding map locators. Omit locator points with invalid
  projected coordinates.
- Cancel sibling forecast preloads when a selected hour fails, report map-capture
  draw errors promptly, and release render listeners and temporary pixel-density
  changes on failure or cancellation. Reject hidden maps before resizing them.
- Keep a pending sounding copy scoped to its image, so a replacement image can
  be saved or copied and older completions cannot overwrite its export status.
- Stage native Ensemble CSV exports beside the destination, flush and sync
  the completed file, and replace the saved file only after success. Preserve
  existing exports on formatting, write or replacement failure and clean up
  unfinished temporary files. Preserve the existing POSIX access mode when
  replacing a CSV, including private exports.
- Capitalize Winter diagnostic captions consistently, use ≥, ≤ and °C in
  ingredient labels, and wrap the DGZ notes within their own column using Qt's
  measured text widths. Keep all diagnostic footers aligned at the bottom and
  display an empty icing layer's depth as 0 m.

### Removed

- Retire unused sounding Compare and Trends code, including the
  `get_sounding_trends` command and its browser API route. Forecast playback,
  multi-time soundings and Ensemble threshold tools remain available.

## [v3.8.1] - 2026-11-15

### Fixed

- Include `qtpy.QtSvg` and `PySide6.QtSvg` in the frozen backend alongside
  the SVG widgets. Restore Winter sounding images in installed Windows builds
  that failed with `No module named 'qtpy.QtSvg'`.
- Exercise the interactive Severe HD and Winter HD/UHD image routes in the
  packaged desktop smoke check, and require their dimensions in the release
  and installed-upgrade gates. Keep the older installer usable as the upgrade
  baseline without requiring its report to contain the new fields.

### Changed

- Extend hodograph speed rings through 200 kt in Severe and Winter views,
  retaining the selected zoom, centering and existing labels.
- Capitalize the Winter source caption as `Precipitation Source · Height AGL`
  and label its separate hazard readout `Severe Weather Possible Hazard Type`,
  fitting the heading to its existing box.

## [v3.8.0] - 2026-11-15

### Added

- Add Severe and Winter choices above the sounding profile
  controls. The winter composition retains the Skew-T, wind-speed and inferred
  temperature-advection plots, omega meter and hodograph, with larger main
  plots in the familiar severe layout, the same compact forecast/version
  header and image dimensions, and no Skew-T lapse-rate label. Keep the header
  clear of trace legends, remove the extra ground-relative wind caption from
  the hodograph and the Skew-T cold-layer depth bar, and omit the redundant
  profile-guidance footer.
  Replace the severe diagnostic bank with native Rust precipitation-source and
  wet-bulb layer analysis, experimental Bourgouin/Birk guidance beside SPC,
  DGZ/OPRH, snow ratio, freezing levels, PBL and wind diagnostics, snow-squall
  parameter, and explicit freezing-fog/drizzle ingredient checks. Place the
  two precipitation estimates below the hodograph under one shared heading,
  with uppercase type labels and the source spanning the next two inset slots.
  Align the inset row's bottom border to the Skew-T frame above its axis labels.
  Show the severe view's exact Possible Hazard Type label and color in a separate
  source-area readout, so Snow phase and a possible BLIZZARD hazard remain distinct.
  Place four tall low-level profiles, including theta-e, in the severe view's
  lower-right chart positions using its native borders, axes and grids. Draw
  the shared divider beside the diagnostic tables once, without stacked
  panel/container borders.
  Place cloud and icing layer bars at the 20 °C and 30 °C bottom-axis positions
  with vertical labels, and retain PBL/DGZ markers. Align explanatory notes at
  the bottom of all four winter diagnostic columns with consistent type size,
  line spacing and padding.
  Give thermal-layer headings and values shared column edges, wider spacing
  for signed values, fixed-width numerals and a separate header rule.
  Color winter diagnostic values by their current magnitude, retaining cold
  and warm hues, neutral missing/zero magnitudes and theme contrast. Color each
  quantity independently in paired readouts. Apply matching met/unmet colors
  to fog/drizzle ingredient values without changing the checks. Give Met,
  Not met and N/A statuses a padded right-aligned column, with a separate
  value column. Keep explicit gaps around colored paired-value separators.
  Add verified, vector-rendered author-year references for fog, PBL/blowing-snow
  context, snow squalls and drizzle in place of the corresponding guide footers, with
  linked publications and method/attribution limits in the parameter guide.
  Omit parcel controls, tables, traces and levels in winter mode.
  Retain profile editing and lossless PNG export, and keep the existing severe
  composition available.
- Export the active Model Viewer parameter and selected forecast hours as a
  looping GIF from a button beside Smooth/Fast. Load and verify every selected
  hour first, then capture lossless PNG frames before background GIF encoding.
  Choose output resolution and time per hour; use smooth map pixels without
  transition blending. Fill the plot edge to edge without stretching geography,
  and overlay the parameter scale without a background panel. Include the
  model, run, valid time and compact source credits.
  Support progress, cancellation, preview and saving the completed GIF.
- Render Severe and Winter soundings through `sharpmod-render`, with `--out`
  as an alternative to the positional path. `--json` reports the PNG path,
  dimensions, format and size for automation. `--version` reports the package
  version, and the image integration guide covers headless setup and embedding.

### Changed

- Focus the README feature summary and screenshot gallery on v3.8.0.
- Include the Dependabot updates for ecCodes 2.50.0 → 2.50.1, Ruff
  0.17.3 → 0.17.4 and `softprops/action-gh-release` 3.0.3 → 3.0.4 in
  v3.8.0. Keep the release action pinned to its verified commit.
- Omit the locator map from default CLI images, including extractor `--render`
  output. Keep explicitly requested locator overlays available.
- Move height-aligned sounding comparison into Rust. Preserve the reference
  level order and pressure annotations, the existing duplicate-height order,
  the per-field masks and the maximum interpolation gap.
- Move height-chart AGL grid generation, stable per-series interpolation,
  Kelvin normalization, storm-relative wind speed, horizontal vorticity and
  signed streamwiseness calculations into Rust. Keep the existing Qt widgets,
  shared storm-motion selection, independent versus joint masks, first usable
  duplicate-height reports, endpoint behavior and no-data results. Retain the
  existing stepwise parcel calculation with its grid sampling routed to Rust.
  Give the winter chart-series definition a named type for the Rust lint check.

### Fixed

- Remove temporary desktop bridge data only after the bridge and its workers
  have exited. Retry transient file locks and recover abandoned, owned sessions
  after a crash on the next launch and during periodic scans. Keep ownership
  records through partial deletion, skip live owners and reparse points, and
  preserve saved files and reusable weather caches. Extend the existing real
  sidecar shutdown check to cover a Windows sharing violation.
- Center the winter precipitation-source pressure, height and temperature in
  their own content area above the separate possible-hazard box.
- Match winter sounding axes, rings, grid lines and plot borders to the severe
  view by restoring the native background once and preserving shared-border
  ownership. Retain the severe hodograph's zoom and selected centering instead
  of resetting winter to zero-wind center.
- Retain the model parameter catalogue and color scale while checking another
  forecast hour in the same model run. Keep model and run changes separate and
  apply the hour's actual product availability when its catalogue arrives.
- Keep dropdown menus above a parent popup's backdrop, including the forecast
  GIF resolution and timing selectors.
- Synchronize the weather framebuffer with MapLibre when export changes pixel
  density, preventing high-resolution frames from clipping the weather overlay.
- Wait for a fresh weather-overlay render after map movement and tile loading
  before capturing a GIF frame. Restore smoothing on the exported panel when
  export is cancelled after a panel-layout or workspace change.

## [v3.7.2] - 2026-11-14

Other planned models and parameter sets remain upcoming; the implemented
RAP/RDPS fields below are included.

### Changed

- Move ensemble metric distributions and pressure-aligned temperature/dewpoint
  columns into Rust. Preserve usable-member counts, linear percentile behavior,
  missing-value masks, duplicate-pressure selection and gaps outside each
  profile's observed pressure range. Keep Python entry points as compatibility
  calls for the existing profile metrics engine.
- Give the Live Tracking network, radar site, product and tilt selectors custom
  movable popups matching the forecast and radar-time pickers. Keep radar site
  search and the selected choice visible.
- Show service details directly in the backend status popup, without an extra
  dropdown to expand them.
- Center the map startup failure message, retry button and station list in the
  available map area. Reserve inspector space only while that panel is open.
- Move shared model-raster color tables, colorization, contour drawing, PNG
  encoding and browser-grid quantization into Rust. Preserve palette bands,
  transparent cells, numeric encoding and the existing overlay byte limit.
- Move shared Lambert transforms, model-domain outlines, GRIB wind-reference
  handling, and the common theta-e, EHI, SCP, STP, lapse-rate and precipitation
  type calculations into Rust. Reuse the native projection and thermodynamic
  kernels, and retain the existing Python entry points as compatibility wiring.
- Maintain the model hazard inventory checks for the supported RAP and RDPS
  parameter sets, and keep radar-control regressions in a focused test module.
- Give the vertical color scales in Model Viewer and Live Tracking a thin
  outline and show five rounded values from minimum to maximum in the selected
  units. Move the scales closer to each map's right edge. Place each Model
  Viewer layer visibility button beside its panel title
  at the same height in two- and four-panel layouts. In other views, keep the
  button below the scale.
- Use the existing wind colors at 20–80 kt for the 850 mb wind map, with each
  color band assigned to the corresponding speed in the reference scale.
- Use the supplied color bands for the 0–1 km and 0–3 km Energy Helicity Index
  maps. Keep values below 0.5 transparent and use the final shade from 16 up.
- Use the supplied 20–140 kt color table for Bulk Shear: 0–6 km AGL.

### Added

- Add RAP and Canadian RDPS map parameters using the shared HRRR color tables
  and controls. Check the published ingredients for the selected run and hour;
  preserve RAP's hourly cycles and 21/51-hour forecast limits. Decode RDPS's
  native rotated grid and rotate its wind components to true east/north.
  Draw RAP's actual curved grid perimeter instead of a rectangular CONUS box.
  Keep RDPS's generic CAPE and hourly winter precipitation accumulations
  labeled separately from HRRR parcel diagnostics and instantaneous rates.

### Fixed

- Keep backend status, startup diagnostics and storage usage available when the
  native calculation engine is missing. Resolve existing cache paths without
  loading the model calculations, and load the native wind and metric adapters
  only when their calculations are requested.

## [v3.7.1] - 2026-11-13

### Fixed

- Automatically load and refresh each radar provider's latest available live
  scan, including delayed NEXRAD volumes. Display its actual UTC time and age,
  and keep live and historical requests separate so older imagery is not
  presented as a new scan. Playback returns to live when it reaches the present.
- Resolve historical requests to a recent scan at or before the selected time,
  accounting for publication delays without showing a future scan.
- Load supported OPERA scans from the provider's current published object store
  and recognize its current CC BY 4.0 and French Etalab 2.0 license labels.
  Account for delayed scans from Australian, MRRL, German and OPERA feeds.
- Return to live data and stop playback when choosing a different radar site
  or switching between a single site and the mosaic.

## [v3.7.0] - 2026-11-13

### Added

- Add DWD's 17 German radar sites and live individual-site DX
  precipitation-scan reflectivity. Preserve source values and per-ray scan
  angles, mask clutter, show source attribution, and report missing or stale
  scans. Add a network selector and a documented worldwide radar inventory.
- Discover European OPERA radar sites and show compatible, attributed
  single-site DBZH reflectivity scans across ODIM 2.0–2.4 in 8-bit, 16-bit and
  floating-point encodings, preserving source calibration, exact hover values
  and ray geometry. Unsupported formats and licences remain unavailable.
- Add eleven Météo-France radar sites in France and overseas via MRRL InterRAD,
  with lowest-available reflectivity, source credits and capability-aware
  controls. Show the active radar frame's source credit in the bottom-left
  corner during Live Tracking.

### Changed

- Replace the radar scan grid and bulk loading with a UTC time selector,
  five-minute navigation, and on-demand playback; stop preloading unused radar
  products and tilts.
- Keep the README release summary focused on versions 3.7.0 and 3.6.0;
  earlier release history remains in the changelog.
- Move US NEXRAD Level II S3 volume listing, Archive II BZip2 and Message
  5/31 decoding, reflectivity and correlation-coefficient tilt availability, and
  geodesic polar rendering into the shared Rust weather core, eliminating
  Python bridge and MetPy overhead in desktop and browser backends.
- Move CONUS place-label indexing, boundary polygon checks, and offline
  reverse-town lookup, plus SPC convective outlook candidate resolution,
  GeoJSON polygon/hole decoding, and HTTP caching into the shared Rust weather
  core and desktop router.
- Move UWyo station availability retrieval, payload filtering, fixed-width HTML
  sounding table decoding, and high-resolution pressure thinning into the
  shared Rust weather core and desktop router.
- Move NOAA MRMS radar mosaic WMS retrieval, GetCapabilities XML time parsing,
  and box-mean sounding thermodynamics, moisture mixing-ratio saturation
  clamping, and vector-wind averaging into Rust.
- Move GOES ABI-L2-CMIPC S3 scan discovery, NetCDF4/HDF5 fixed-grid decoding,
  geodesic projection, and PNG rendering into the shared Rust weather core.
- Move US NEXRAD Level III NIDS decoding, directory scan listing, indexed
  polar PNG rendering, and single-site NCEP GeoServer WMS overlays into the
  shared Rust weather core and desktop router.
- Move the threshold diagnostic catalog, numeric-control bounds, condition
  formatting/evaluation, and CSV export into the shared Rust weather core and
  desktop router.
- Move desktop NWS weather alerts and storm-report options, filtering,
  formatting, and IEM feed caching into the shared Rust weather core and
  desktop router.
- Move surface station-plot wind-staff specification, reading formatting, and
  plot assembly into the shared Rust weather core and desktop router.

### Fixed

- Read NOAA's advertised radar scan times when they follow the layer name, so
  current and recent mosaic imagery can be selected correctly.
- Keep an earlier radar image from appearing as the newly selected historical
  time while a frame loads, and show the provider's actual scan time separately.
- Keep the sounding-palette bridge test's mock backend alive until shutdown, so
  its final response cannot race process exit.
- Install the native backend in the Windows WRF and live-provider checks, which
  exercise sounding and provider operations migrated to Rust.
- Install the native decoder in both property-test lanes while preserving the
  explicitly selected Python or Rust scientific backend.
- Update the radar browser check to match the current single-site description.
- Restore dark, light and protanopia sounding display choices in Appearance
  settings, preserving the selection across sessions and applying it to
  interactive, edited and exported sounding images.
- Show radar station codes in Live Tracking map labels, site pickers, search
  results, scan history and hover readouts. Keep place names searchable and use
  compact ODIM node codes for OPERA without changing saved station IDs. Keep
  the saved site's code visible if its catalogue entry is unavailable.
- Make Live Tracking radar site labels clickable to select that site on the
  clicked panel, highlight the active selected site label border in green, and
  highlight unavailable site label borders in red.
- Keep offline radar catalogue fixtures deterministic as live OPERA sites change.

## [v3.6.0] - 2026-11-08

### Added

- Generate a geographic box sounding from native model columns in Model Viewer.
  Draw, move, resize or clear a region on flat and globe maps, with keyboard
  corner controls and cancellation. Area weights, common above-ground pressure
  levels, specific humidity and wind components feed the existing sounding
  diagnostics and image layout. Record extraction geometry and coverage with
  the portable sounding; reuse leased sources and bounded native profile caches.
  Draw individual native-grid temperature, dew-point and hodograph traces behind
  the thicker area mean, preserving them in the portable file. Show all valid
  columns up to 64, with a deterministic sample for larger boxes; diagnostics
  continue to use the full area mean.
  Document supported grids, coverage/work limits and local measurements in
  `docs/box-soundings.md`, with scientific, contract and point-regression checks.
- Show simulated Composite Reflectivity in GFS Model Viewer. Use the published
  0.25-degree GFS composite field and the existing dBZ color scale; offer it
  when the selected run and forecast hour have the required record.
- Add GDPS forecast maps from ECCC's 15 km global grids, with available GFS-style
  choices for pressure, winds, temperatures, moisture, and precipitation.
  Show GDPS's native CAPE, label frozen precipitation rates as three-hour
  averages, and filter the choices against the selected run and forecast hour.

### Changed

- Update the Windows release inputs to pip 26.3, Maturin 1.16.0 and
  python-dateutil 4.0.0. Use Maturin 1.16.0 in native CI builds and keep the
  installation reference aligned with the supported dateutil range. Retain
  pytest below 9.2 while released pytest-xdist cannot preserve Qt worker groups.
  Build Linux compatibility wheels in Maturin's official 1.16.0 container,
  pinned by digest, retaining manylinux2014 auditing and clean-install checks.
- Reduce interface typography, spacing, controls, panels and popups to 90% of
  their original size through the shared design tokens.
- Open and dismiss pickers toward their triggers, with a shorter exit. Buttons
  respond immediately on press, and switches settle into their new state. The
  selection highlight follows the workspace dock, forecast model regions,
  Model Viewer and Live Tracking layer controls, Soundings sources, and
  Settings sections. Respect reduced motion and keep drag and map interactions
  immediate.
- Carry the selection highlight into the map layout, Navigate and Inspect,
  and parameter categories. Crossfade playback icons in Model Viewer and Live
  Tracking, and keep every parameter category reachable in shorter windows.
- Arrange Map details in two columns, retaining each layer's visibility toggle
  and expandable settings, with place-name status beneath the grid.
- Show loading in the eye control on model and radar scales. Keep the visibility
  toggle usable while loading and restore its eye icon when the request finishes.
- Give centered workspaces a brief settling transition and shorter exits.
  Expand and collapse recent activity and log details smoothly, keep log
  filters and copy feedback steady as counts change, show which recovery
  action is running, and keep timeline status changes from shifting controls.
- Blur and dim the entire workspace while What’s new is open, keeping the
  highlights sharp. Use dimming alone when graphics settings turn blur off.
- Speed up sounding profile recalculation with native pressure interpolation
  in the render worker. Preserve SHARPpy’s endpoint and missing-value behavior,
  and use its original routine for inputs outside the native path.
- Refresh the README gallery with Playwright captures of the 3.6.0 interface
  at 1920 × 1080, including native box selection and its generated sounding.
  Preserve the previous screenshot assets.
- Shorten the box-sounding inspector and move detailed guidance into a disclosure.
  Use a compact, specific size-limit warning with a redraw action, and keep
  connection/download recovery actions without repeated backend provenance.
- Use the same compact failure notices across forecast and live layers,
  soundings, station search, imports and exports, storage, graphics, updates
  and service status. Name the failed operation and offer the relevant recovery
  beside it; keep full diagnostics in a closed disclosure and Logs. Preserve
  unavailable-history warnings, request inputs, cached charts and update checks.
  Recover radar site and elevation checks in place instead of leaving controls
  loading, and show missing forecast downloads with the same warning design.
  Keep inline notice backgrounds transparent and display sounding render errors
  directly in the viewer without an extra card or shadow.
  Present map-layer and graphics recovery as a compact horizontal glass bar,
  with actions beside the message and diagnostics that expand below.
- Align Sounding controls with the shared interface: contained selection tracks
  for interaction mode, parcel, edit variable and view fit; consistent labels,
  buttons, dropdowns, zoom controls and panel spacing. Keep sources and controls
  at the same width, and group export actions beneath the view settings.
  Shorten the temperature edit-variable selector to "Temp".
- Pick Model sounding run dates with a custom UTC calendar, month/year navigation
  and previous/next-day controls. Choose scheduled cycles separately, retain the
  cycle when changing dates, and respect each cycle's forecast-hour limit.
- Remove the selected-station toggle from Model soundings. Always show and use
  latitude and longitude, including coordinates filled from the map.
- Keep Model sounding latitude and longitude exactly as entered, with
  north/south and east/west labels that follow each coordinate's sign.
  Remove the model grid description, archive hint and separate valid-time line
  from the form; keep forecast valid times in the forecast picker.

### Fixed

- Widen native grid dimensions consistently for Windows and Linux when
  validating the ecCodes mesh, preserving rectangular-grid rejection without
  platform-dependent conversion warnings.
- Keep native-only catalogue checks optional when collecting the Python
  fallback lane. Align browser checks with the compact scale, signed model
  coordinates, concise failure notices and completed control animations.
- Preserve the committed box when a draw, move or corner resize is interrupted.
  Restore map panning after pointer capture is lost, ignore additional touches
  during a drag, and cancel corner edits on Escape or lost window focus without
  accepting a late drag result. Leave browser arrow shortcuts unchanged.
- Restore parameter-list reload after a frontend/backend contract mismatch;
  keep validating the replacement catalogue before making its fields available.
- Keep sounding source input focus rings fully visible at the form's scroll
  edges, including the station field and both coordinate fields.
- Remove the empty feedback gap between the Logs filters and event table; only
  allocate feedback space while a copy/export message is present.
- Keep unavailable effective-layer wind values masked instead of converting
  missing numeric placeholders into enormous vectors. Match the native verified
  ground merge to the existing saturated-surface rounding tolerance.

- Preserve compatible Windows release dependencies when the desktop v2 cache
  misses by restoring the legacy cache with its original path identity and
  rebuilding both first-party desktop crates. Retain the populated v2 cache
  namespace and skip dependency-cache cleanup on exact hits, which do not
  upload another archive. Keep all release artifact and acceptance checks.

## [v3.5.5] - 2026-11-07

### Changed

- Reduce Windows release collection with maintained scientific package hooks
  and retain warm freezer analysis. Cache Cargo downloads once and compatible
  scientific and desktop dependencies, rebuilding first-party crates. Key pip
  downloads to Python dependency inputs and install frontend dependencies
  outside the updater signing environment. Avoid reoptimizing the application
  library for the staged-installer signature test while retaining release-mode
  updater dependencies and production artifact settings.
- Reuse the decoded forecast column for repeated requests at the same point
  in a large GRIB file. The native cache checks the file contents and keeps
  the same pressure levels, surface merge, and selected coordinates.
- Prepare a forecast column from complete GRIB messages while a large range
  download is still running. Reuse the existing bounded downloader and point
  cache, serialize ecCodes calls, and verify the final bytes and any appended
  surface or terrain companion before reusing the result. Keep ordinary
  decoding for ineligible downloads or unavailable streaming preparation.
- Consolidate repeated decoder, release highlights, and version metadata tests.
  Keep the generated NPZ round trip, real browser upgrade and layout checks,
  installer validation, and supported and retired model checks.
- Check the exact hazard label for a bundled sounding and retain randomized
  classification and missing-input coverage without repeatedly promoting
  generated soundings.
- Keep the current sounding guide and move old interface screenshots and
  migration records to the historical documentation linked from the README.

### Fixed

- Let Maturin configure PyO3 extension linking, so native Rust tests and
  benchmarks can link Python normally on Linux. Require Maturin 1.9.4 or newer
  for its automatic extension-build configuration.
- Honor cancellation received after range assembly while native point
  preparation is still finishing, without returning a late prepared result.
  Remove its duplicate range fragments after readers close, retaining the
  validated complete file for reuse and incomplete fragments for resume.
- Read MCS maintenance probability from the analyzed profile's existing
  validated calculation, avoiding the upstream oracle's unfilled shear cells.
  Keep the existing MCS predictor and probability formula.

### Added

- Add native overlap, fragment-order, cancellation and source-change tests,
  plus opt-in real-GRIB correctness and complete HTTP-to-point benchmarks.

## [v3.5.4] - 2026-11-06

### Added

- Add a separate, default-off Isobars layer to Model Viewer with smooth paths and numeric
  pressure labels, opacity and draw-order controls, saved per panel. Use the
  published mean-sea-level records for HRRR, GFS and ECMWF when available, with
  4 hPa spacing and the selected model, run and forecast hour. Keep pressure
  independent of the coloured product and never substitute surface pressure.

### Fixed

- Keep dense forecast contours within the existing 100,000-segment limit using
  bounded native display extraction at the same requested interval. Retry the
  display geometry with larger cells instead of rejecting the combined contour
  and wind response. Preserve missing-data holes and original grid coordinates;
  small spatial features can be omitted at the reduced display resolution.
- Carry sparse numeric contour labels through both desktop and browser
  contracts while continuing to accept existing unlabelled frames.
- Keep lightweight bridge startup and cache inspection independent of the
  optional map-provider extension, so the handshake, station catalogue and
  Storage remain available without it. Keep the existing non-native product
  catalogue available for metadata inspection and Python-only test collection.
- Join pressure segments at the same level and round the display corners within
  half a grid sample, keeping open endpoints, closed loops and masked gaps.
  Place labels on the rendered paths, preserve original pressure values and
  bound the total number of path vertices. Refresh only old isobar geometry.

### Changed

- Move wgrib2 inventory parsing, shared-message range grouping and default
  map-field download scheduling into Rust. Reuse the existing pooled HTTP
  transport and its retries, cancellation and byte budgets; keep four parallel
  transfers by default, bounded at eight, and stop outstanding work on failure.
  Retain custom-opener compatibility without silently falling back on native
  errors.

## [v3.5.3] - 2026-11-05

### Fixed

- Explicitly request the pressure-level archive for ECMWF IFS 9 km and the
  surface archive for its companion. Newer Herbie templates otherwise default
  the split feed to surface fields, causing sounding retrieval to fail with
  a missing pressure-coordinate error. Verify the reported Southern Brazil
  point with a real F012 pressure/surface file and a native regression.
- Keep the Effective Layer STP title and conditional-probability text compact
  and reserve complete glyph height for every row on Linux and Windows.
  Measure the emphasized header when fitting its box to the panel.

### Performance

- Reuse consecutive 1-hPa parcel integration endpoints and retain a bounded
  cache of verified GRIB grid-point lookups. Continue reading field values from
  the current file and preserve existing cache-disable and clear controls.
  Local Windows release measurements on bundled profiles reduced parcel and
  thermodynamic kernel time by about 15–22%; a small repeated HRRR extraction
  sample decreased from an 8.217 s median to 7.616 s. Initial grid lookups and
  weather-field unpacking remain required. Native diagnostic/trace and decoded
  field comparisons retained identical results.

## [v3.5.2] - 2026-11-05

### Fixed

- Initialize the map behind Overview at app startup, without requiring a visit
  to Model Viewer or Live Tracking. Keep the same map when changing workspaces.
- Correct saturated-surface LCL/LFC interpolation, independently mask temperature
  and moisture in mixed-layer parcel averages, and retain the last usable CAPE
  layer when the requested top temperature is missing. Add native regressions
  against the pinned SHARPpy conventions.
- Keep pending sounding edits protected across navigation and reject stale
  completions that would replace newer profile work or chart selections.
- Validate model byte-range offsets and lengths before decoding, preserve the
  original model provider when every mirror probe fails, and read bounded NWS
  observation pagination before choosing the nearest observation.
- Check Level II radar history against the actual cut time, including cached
  cuts, through Rust. Stop automatic alert-history requests when playback
  revisits a confirmed unavailable snapshot. Preserve the radar-window error
  wording used by existing callers.
- Await backend shutdown and session-cache cleanup before the Windows updater
  launches its installer and exits. Hand blocking shutdown back to Tokio so
  cleanup also finishes when the updater occupies the only runtime worker.

### Changed

- Retire NAM (including NAM 3km), SREF, HREF and the offered HiResW variants
  from the shared forecast and sounding model selectors following NWS SCN
  26-47. Preserve provider implementations and catalog definitions. Resolve
  stale retired choices to an active model before requesting map products.
  Keep download regressions on active RRFS/REFS choices and exercise the
  updater notice through its cleanup-aware native command.
- Refresh dependencies: Herbie 2026.10.0, netCDF4
  1.7.5.1.post1, certifi 2026.10.23 and Ruff 0.17.3. Keep the installation
  reference aligned with the quality-tool pin.
- Advance application version to 3.5.2 so existing 3.5.1 installations can detect
  these fixes through the updater. Keep published release notes unchanged.
- Preserve published releases and tags. Stage new uploads as drafts and publish
  only after upload completion; failed new uploads can resume their draft.
  Remove published-release replacement and choose the highest stable version
  below each candidate for installed-upgrade checks, including existing tags.

## [v3.5.1] - 2026-10-30

### Added

- Add Storm reports to Live Tracking with the existing hazard filters, event
  windows, hover details, legend and layer controls. Follow the live or selected
  playback time, share requests across matching panels, and include reports in
  past-hour caching and refresh. Keep cached status in sync with filter and
  event-window changes, while preserving the Model Viewer report layer.

### Performance

- Move ECAPE's reference thermodynamics, parcel ascent, CAPE/NCAPE and
  storm-relative inflow workspace to Rust. Avoid importing MetPy's unit and
  array stack on the default sounding-render path while preserving the
  portable Python reference, missing-value behavior and SHARPpy CAPE bound.
  Alternating local UHD runs measured a 5.15 s to 3.37 s first-render median
  with identical pixels and about 160 MiB less initial peak working set;
  repeated-render timings were essentially unchanged.

### Fixed

- Correct NEXRAD Level III supplemental-scan timestamps in Rust so SAILS cut
  times and MRLE's published sequence start do not receive the volume offset
  twice and fail freshness checks. Keep MRLE's stated sequence time instead of
  inferring individual later-cut times. Retain site, product, elevation and
  requested-time validation.
  Show unavailable alert history and missing radar scans as availability warnings
  with appropriate recovery, including Return to Live for past frames. Stop
  refetching confirmed missing alert snapshots when controls reopen or playback
  loops, and include safe availability guidance in copied diagnostics.
- Confirm the existing install review in the public-updater acceptance test.
  Bind that opt-in check to the published version's tag so test-only maintenance
  can verify released installers; candidate checks still require the exact checkout.

### Changed

- Align application versions and release metadata with v3.5.1.
- Keep release-highlights layout checks valid for patch releases with a single
  highlight while retaining the multi-column checks for larger releases.
- Support explicitly rebuilding a mutable release after all existing gates pass,
  preserving the preceding stable upgrade baseline and keeping replacement
  artifacts unpublished until their upload completes. Verify Live Tracking's
  storm-report controls and rendered layer in the browser checks.

## [v3.5.0] - 2026-10-29

### Added

- Add 67 Australian radar sites from the supplied MRRL catalogue to Live
  Tracking, with searchable site names, Base Reflectivity and Doppler Velocity
  at the lowest available elevation. Use the existing velocity colour table
  and unit preferences, keeping missing gates and range folding distinct.
  Fetch, decode, WGS84 sampling and calibrated PNG generation run in Rust.
  Preserve actual scan times, missing sectors and exact source gate values;
  unsupported products and elevations remain unavailable, and feed delays do
  not substitute an old scan for the requested time.
- Add 1-hour and 3-hour maximum updraft helicity for the 2-5 km AGL layer
  to HRRR and supporting convection-allowing models, using the supplied
  0-400 m²/s² colour table. The three-hour field takes the cell-wise maximum
  of three native hourly maxima from the same run and requires the full interval.

### Removed

- Remove the introductory subtitle beneath the Settings sidebar heading.
- Remove the sounding sidebar Info panel and its unused docking styles. Keep
  multi-profile time selection in Sounding controls and retain accessible
  profile identity, valid time and level-count context on the chart region.

### Fixed

- Improve sounding-sidebar helper text, placeholders, unit labels and profile
  details on glass. Give the sidebar more contrast over bright maps and keep
  disabled-control labels readable without enabling their actions.
- Use the same temperature, dewpoint and wind styling for fresh and stale
  surface observations. Replace the oversized yellow warning ring with a small
  neutral dashed ring, retaining observation times, stale warnings on hover,
  missing-wind symbols and unavailable-report states.
- Show full hazard names in storm-report legends instead of internal category
  codes. Distinguish significant hail and wind reports while preserving report
  details, symbols, colours and the selected time window.
- Let fixture map probes report an unavailable projection while a style is
  being replaced. Keep browser projection polling active through theme changes
  instead of throwing before the selected projection is restored.
- Wait for the visible station catalogue in Overview browser checks instead of
  map-render signals, and verify that Overview does not create a WebGL canvas.
  Keep map rendering and hover checks in workspaces that actually show the map.
- Let cache inspection include a run's early hours without treating them as
  field requests. Skip incomplete updraft-helicity intervals when listing saved
  frames and loading forecast hours, so the 3-hour product can finish caching
  all supported hours without reporting F000-F002 as failed downloads.

### Changed

- Align Python, Rust, desktop and frontend versions and contract fixtures with
  v3.5.0. Refresh the README and its original-size 1920 × 1080 screenshots.
  Keep radar-capability and playback tests in their existing focused modules,
  move binary frame assembly into the existing conversion layer, and trim stale
  bridge documentation so the module-size checks pass without raising limits.
  Use fixed-size radar pixel rows to satisfy current stable Rust lint rules
  while retaining Rust 1.88 compatibility.
- Open sounding Model, Run, Forecast and observed Launch selectors in compact
  glass popups beside the sidebar. Add model search and grouped UTC cycle/hour
  tiles with concise Pending/Latest labels, preserving sounding availability,
  exact run times and cycle limits.
- Group sounding edit targets into one pressure-level choice with separate
  variable buttons and previous/next navigation. Open the first editable level
  immediately, retain the variable when moving between levels, and keep duplicate
  pressures and storm-motion targets distinct. Show concise range errors in the
  selected units and keep original-value comparison, precise edits, chart dragging
  and undo/redo. Move level-selection UI and styles into a focused module.
- Simplify display-unit controls to unit symbols, a short chart-units note and
  a Reset action. Remove repeated names and examples while preserving accessible
  labels, saved choices and conversion behavior. Target those accessible labels
  in browser hover and persistence checks instead of removed explanatory text.
- Restyle sounding sources, controls and the chart frame with the workspace glass,
  translucent fields and shared transparency fallbacks, without stacking blur.
  Keep rendered sounding images and exported PNGs unchanged.
  Use Height chart and Diagnostic panel dropdowns without checkmarks or radio
  buttons. Keep All height charts in the height selector and allow direct
  switching to an individual chart or diagnostic. Keep parcel selection beside
  profile controls and export in a separate section.
- Use the shared soft hover fill for quiet buttons, sounding dropdown options
  and parcel controls without adding an outline on pointer hover. Remove square
  corner overrides from profile and parcel controls and round fallback station
  rows; preserve selected-state indicators, accent actions and keyboard focus.
- Restore OpenStreetMap roads and road names in the online basemap. Keep the
  provider's road widths, zoom rules and label placement, use muted road colours
  and land-coloured casings in dark mode, and keep road artwork beneath weather
  layers without adding border halos to it. Add a saved Road networks toggle
  under Map details for each panel, independent of the basemap and place names.
- Collect coverage in the complete offline release gate when it runs, skipping
  the overlapping deterministic job while retaining the coverage threshold,
  timing budgets, Python compatibility and full scientific-property lanes.
  Keep Rust MSRV validation with the existing release/manual compatibility
  checks; routine PRs retain stable native tests and Python/Rust equivalence.
  Consolidate duplicate worker-distribution assertions into the existing lane
  command tests while retaining the actual xdist grouping regression.
  Remove the unused KLOT VWP CSV fixture after checking explicit and directory
  consumers; preserve scientific reference fixtures and historical measurements.
  Remove stale category-reporting and historical timing claims from the
  contributor guide; keep reviewed baselines in the timing budget file.
- Remove the custom test-category reporter and its tests while retaining pytest
  logs, JUnit, coverage, and enforced timing budgets. Keep weekly live-provider
  contracts and dependency audits without repeating the deterministic test matrix;
  retain correctness and release gates on their existing push, pull-request,
  manual, and release paths. Type-check the frontend through
  its existing production build once per job, move the SHRF timing benchmark out
  of routine discovery, and keep map label-cache assertions without repeated
  timing samples or benchmark output.
- Defer Settings, Soundings, Overview and Logs code until each workspace opens.
  Initialize the WebGL map only when Model Viewer or Live Tracking is first
  visited, then retain it across workspace changes. Keep an accessible loading
  message while a workspace's code loads.
- Allow the existing browser-check job 12 minutes so slow software-rendering
  runners can finish the playback check and cleanup without a full rerun.
  Keep the same test set, jobs and four shards.
- Replace Maximum Updraft Velocity with the requested 1-hour 2-5 km updraft
  helicity product. Hide hourly maxima before F001 and three-hour maxima before
  F003; retain the distinct 0-3 km UH layer with an accurate hourly label.
- Simplify routine pull-request checks: report test categories inside the fast
  job instead of nine separate jobs, and reserve Python compatibility/property
  and Rust NumPy/wheel matrices for full validation runs. Retain core tests,
  coverage, frontend unit/type/build checks, desktop/Rust checks, static analysis
  and dependency audits on routine PRs. Run the full browser matrix after merge,
  on manual runs and on release PRs. Keep the frontend gate and require
  a browser success for full runs or an intentional skip for an ordinary PR;
  failures, cancellations and unexpected skips still fail the gate.
- Build map cell-colour tables with packed RGBA copies, avoiding per-cell byte
  copies and temporary array views while preserving palette and no-data output.
- Cache the pinned cargo-audit executable while continuing both lockfile audits
  with current advisory data.
- Run staged updater verification with the release Cargo profile, and use the
  workflow working directory directly for the native-wheel build.

## [v3.4.2] - Rust migration baseline

Included in v3.5.0; no separate v3.4.2 binary release was published.

### Changed

- Move resumable GRIB range scheduling, retries, fragment identity checks,
  progress, cancellation and atomic file assembly into focused Rust modules.
  Preserve the existing Python call interface and injected-session compatibility;
  native HTTP streams enforce identity encoding and bounded workers.
- Race model-download mirrors and maintain their bounded exact-object cache in
  Rust, removing the Python HTTP probe, worker-pool, selection, and cache loops.
  Preserve the four-probe ceiling, 2.5-second connection and 6-second read
  deadlines, single-attempt 64 KiB ranges, reference-file size matching,
  deterministic tie-breaking, six-hour/256-entry cache, revalidation, and source
  failover. Measure new connections for each race to match the current download
  sessions; warm probe connections must not bias selection toward a slower full
  transfer. Keep the public Herbie source fields; retire private Python probe
  helpers and four duplicate Python policy tests now covered in Rust.
- Acquire ensemble members through a shared four-worker Rust scheduler instead
  of a sequential Python loop. Preserve requested member order, GEFS/CFS member
  arguments, exact source profiles, individual failure reasons and temporary-file
  cleanup after started transfers join. Retain serial acquisition when xarray
  decoding is explicitly selected and restore the existing warning-filter scope
  after overlapping native requests. Remove the replaced Python acquisition loop
  and error-formatting helper; model extraction and collection APIs stay shared.
- Project sounding-locator borders and build their Qt paths in Rust, reusing
  immutable paths across paint passes. Bound reuse by both entry and vertex
  counts and distinguish linework, view bounds, pixel geometry and Qt path type.
  Preserve individual path order, clipping, colours, cosmetic pens, dateline
  copies and county boundaries; remove the Python projection and path loop.
- Fetch IEM sounding catalogues and profiles through the pooled Rust HTTP
  client, retaining single-attempt status handling and timeouts while enforcing
  an 8 MiB response limit. Assemble the six sounding columns in Rust and remove the
  Python HTTP/TLS/body handling and numeric row loops. Preserve standard JSON
  object decoding, custom loaders, station aliases, exact station/time selection,
  missing values, provider errors and provenance.
- Prepare sounding wind interpolation once in Rust and reuse pressure-weighted
  layer means for the right/left storm-relative winds and endpoint shears.
  Retain one-hPa sampling, fractional layer bounds, duplicate-pressure order, component
  masks, missing-wind guards, public profile fields and storm-motion edits.
  Keep the existing storm-motion, helicity and critical-angle formulas at the
  compatibility boundary; source environments without Rust retain SHARPpy.
- Fetch GOES listings and imagery through the existing pooled Rust HTTP client,
  retaining response byte limits and custom openers while adding cancellation
  during pending requests and retry waits. Remove the replaced Python requests
  and response-body loops; keep scan-time selection and image rendering in
  their existing provider. Parse ECMWF regular-grid and 9 km JSON-line inventories
  in Rust, preserving record line numbers, byte addresses, pressure levels,
  accumulated-precipitation intervals and the most-unstable CAPE layer label.
  Remove the Python JSON loop and duplicated parameter maps.
- Search for convective temperatures and compute the default 100 hPa mean
  mixing ratio in Rust, sharing prepared interpolation fields and the existing
  thermodynamic lift routines. Preserve the stripped CAPE/CIN calculation's
  dry sampling, reported moist levels, truncated/fractional final layer,
  25-degree screening and 0.5/2-degree heating increments. Route accelerated
  thermodynamic profiles through the native search, retaining the remaining
  SHARPpy index formulas and source-only compatibility.
- Integrate storm-relative parcel trajectories in Rust, preparing interpolation
  series once instead of rebuilding them on every 25-second step. Route profile
  preparation and Storm Slinky parcel, preference and left/right-motion updates
  through the same routine. Preserve the 5 m/s nudge, wind conversion, endpoint
  tolerance, AGL heights, masked coordinates and public trajectory fields.
  Bound nonconvergent traces and retain source-only SHARPpy compatibility when
  the native operation cannot be imported.
- Match SARS hail and supercell analogues in Rust and reuse parsed databases
  while their files are unchanged. Route accelerated sounding profiles through
  the native matcher, retaining the existing SHIP calculation, thresholds,
  signed helicity, database order, probabilities, public tuple/array types,
  hemisphere selection, empty-match behavior and 15-result hail display limit.
  Retain the existing SHARPpy compatibility call when the native operation
  cannot be imported, including source WRF/bridge environments without Rust.
- Decode IGRA sounding headers, fixed-width levels and humidity-derived
  dewpoints in Rust, scanning canonical archives without a Python list of every
  line. Remove the replaced parsing and column-assembly loops. Keep the
  existing sounding objects, units, missing sentinels, decreasing-pressure
  filtering, source codes and counts of dropped or reconstructed levels.
- Compute maximum parcel levels in Rust using the existing thermodynamic lift
  and pressure interpolation routines. Remove the Python energy/refinement
  loops used when constructing native sounding parcels. Preserve reported
  levels, the 1 hPa refinement, AGL heights, independently missing pressure
  and height values, unavailable-EL masks and public SHARPpy parcel fields.
- Reuse the existing parcel backend for DCP downdraft energy and the surface/
  most-unstable CAPE fallbacks used by EHI, VGP and normalized CAPE/CIN.
  Remove duplicate Python SHARPpy profile construction and parcel-oracle calls.
  Keep cached workspaces, finite/missing guards, independent layer depths and
  explicitly selected Python-science compatibility.
- Interpolate terrain-relative model-grid heights in Rust for the
  0–3 km lapse-rate and derived 0–1 km shear maps. Remove the Python layer loop
  and full-grid stack copies, interpolation masks and weights; retain the first
  finite bracket, missing-data gaps, CAPE screen, float32/float64 arithmetic and
  logical cell order for row-major, Fortran and strided inputs.
  Snapshot bounded batches before releasing the interpreter.
- Route forecast-map inventory and GRIB byte-range HTTP downloads through Rust.
  Reuse up to 32 idle connections per host, retain two transient retries and
  Retry-After handling, enforce byte budgets, and cancel pending headers, reads
  and retry waits. Preserve per-read timeouts and the distinction between
  unpublished data, offline failures and HTTP errors. Remove the Python HTTP
  session, TLS fallback and streaming read loop; retain range scheduling and
  decoded-field/cache ownership.
- Resample Level II/III radar gates in parallel Rust, retaining native codes,
  gate edges, missing sectors, range-folded velocity, echo-top flags and PNG
  hover calibration. Remove the Python sampling loop; keep the existing WGS84
  lookup, sort order, palettes and lossless image encoding.
- Move NWS surface-station discovery, bounded observation downloads, parsing,
  unit conversion, distance ordering and nearest-time matching into Rust.
  Keep the existing station limit and six-request concurrency ceiling; retain
  actual observation times, calm/missing distinctions, partial station failures,
  cancellation and the public objects used by maps, locators and saved exports.
  Remove the replaced Python parser, HTTP and thread-pool orchestration.
- Move wind-barb sampling, Lambert rotation and speed/direction packing into
  parallel Rust processing, copying only displayed samples. Preserve calm,
  missing and masked cells, true-north directions, the five-knot speed encoding
  and the existing binary map format.
- Parse IEM storm-report CSV rows and fetch their data in Rust with a reused
  HTTPS client and a bounded response. Remove the Python CSV/date/numeric parser
  and HTTP implementation while preserving report objects, units, filtering,
  cache ownership and locator/map callers.
- Extract map contours and project their vertices to longitude/latitude in
  Rust, retaining the existing marching-squares pairing, output order and
  five-decimal coordinates. Remove the Python extraction and projection loops.
- Move NWS warning/watch downloads, official colour parsing, polygon validation,
  duplicate merging and all-clear checks into the shared Rust weather core.
  Fetch independent source requests concurrently, reuse the HTTP client and
  parsed styles, and release the Python interpreter during native work. Remove
  the replaced Python provider; retain session-cached history and the public DTO.
- Fetch NOAA Level III velocity-tilt availability directly in the desktop Rust
  backend and browser extension, with a reused HTTP client, bounded requests
  and 45-second directory caching. Preserve all seven cuts, historical matching and the distinction
  between missing scans and failed checks. Reflectivity/correlation checks and
  radar image decoding keep their existing providers. Embed the shared 155-site
  catalogue in Rust and remove the replaced Python inventory implementation.

## [v3.4.1] - 2026-10-28

### Fixed

- Check current SPC Day 1, Day 2 and Day 3 outlook payloads against their valid
  forecast windows, including morning issuances before 12Z, so an older Day 2
  outlook does not replace the outlook for the selected time.
- Keep valid SPC outlooks with no risk areas, clearing older risk polygons
  instead of falling back to a previous issuance.
- Request SPC outlooks for the exact selected time instead of reusing an
  overlapping forecast window that can contain a different issuance.
- Refresh enabled SPC layers every five minutes in Model Viewer, replacing a
  Live Tracking-only refresh path where SPC layers are disabled.
- Retry missing recent SPC products within five minutes instead of retaining
  a six-hour negative cache entry; keep longer caching for historical misses.
- Align Python, Rust, frontend and desktop version metadata, lockfiles,
  health/hello fixtures and updater tests with v3.4.1.
- Keep missing threshold-fixture values exact under pytest 9.2 while retaining
  the existing tolerances for numeric values.
- Keep test tooling below pytest 9.2 while the released pytest-xdist 3.8 cannot
  preserve shared Qt worker groups ([upstream issue #1386](https://github.com/pytest-dev/pytest-xdist/issues/1386)).
- Restore the README's release-download, desktop and analysis badges and its
  screenshot tour, while keeping the description focused on the current version.
  Check visible version text without rejecting existing screenshot paths.
- Allow `python -m sharpmod.tools.model_extract` to use the same command-line
  entry point as `model-extract`, avoiding a circular import during startup.
  Cover help, model listing, invalid arguments and the canonical library facade.

## [v3.4.0] - 2026-10-27

### Added

- Add all 20 ECMWF-style map parameters to GFS using its own 0.25-degree
  fields and native units, precipitation-type flags, snow depth and CAPE.
  Filter products against the selected run/hour, including hiding total
  precipitation at F000. Select the native run-total precipitation record
  rather than a preceding interval, and support GFS's full 209-hour forecast
  selection: hourly through F120, then three-hourly through F384. Retain GFS
  sounding support and extend cache reporting across the full run.
- Expose the existing GDPS 15 km point-sounding provider in the Global group
  of both model selectors. Retain its native 00Z/12Z cycles and three-hour
  steps through F240. Add AIGFS to Global for map analysis only, with up to
  nine supported products on its native 0.25-degree grid and six-hour steps
  through F384. Check the selected run/hour's published ingredients, hide
  precipitation at F000, preserve cumulative precipitation, and exclude AIGFS
  from sounding selectors and point-sounding actions. Its feed lacks the
  surface pressure, terrain and 2 m moisture needed for a complete sounding.
  Cap contour sampling at native grid dimensions and use consistent nearest-cell
  ties on global grids to avoid duplicated columns and excess contour segments.
  Accept the full range through F384 in frontend, desktop and bridge contour
  and cache contracts.
- Add hand and cursor controls for Navigate and Inspect before playback in Model Viewer
  and Live Tracking. Navigate clears all map hover cards and numeric readouts
  while Inspect restores the existing readouts. Share the
  choice across panels and both timelines for the current session.
- Add up to 28 HRRR-style map products to HRW WRF-ARW, WRF-NSSL and FV3,
  using their native 5 km grids, winds and 00Z/12Z cycles. Check every ingredient
  against the selected run/hour's inventory; omit unsupported products and hide
  updraft helicity and maximum updraft velocity at F000. WRF members stop at
  F048 and FV3 at F060; interpolate 1 km shear from the model's pressure levels.
- Add 20 supported map products to both ECMWF choices using the direct 0.25-
  and 0.1-degree global grids. Reuse the existing palettes for height/wind,
  surface conditions, precipitation, winter weather, MUCAPE and mid-level
  lapse rates. Filter the picker against the selected run/hour's published
  ingredients, preserve native forecast steps, convert snow water equivalent
  with snow density, and retain ECMWF's own gust and parcel definitions.
- Add 34 published NAM 12 km map parameters from the NAM 3km catalogue,
  using NAM's own surface and pressure-level files, projection, coverage,
  wind rotation and three-hour steps through F084. Omit updraft helicity
  and maximum updraft velocity, which NAM does not publish, and sum native
  precipitation intervals to preserve run totals after accumulation resets.
- Add ECMWF 9km alongside the existing ECMWF choice, using ECMWF's direct
  0.1-degree open-data feed. Join all published pressure levels with surface
  fields and same-run analysis terrain, retain cycle-specific forecast limits,
  and allow for its two-hour publication delay relative to the 0.25-degree feed.
- Add a one-click diagnostic summary beside warnings and failures in Logs,
  containing the failed operation, provider, UTC time, error category and
  suggested recovery. Copy only allowlisted metadata and fixed recovery text,
  excluding raw errors, credentials, URLs, file paths and request details.
- Add direct display-unit controls to the sounding view tools,
  reusing the saved temperature and wind choices from Settings. Keep the
  navigation bar dedicated to its existing workspaces.
- Add edited-level annotations to copied and exported sounding PNGs in the
  selected display units, retaining the original chart and its scientific axes.
  Preserve the prepared PNG bytes when no annotations are needed.

### Changed

- Derive installed Windows acceptance from the candidate source version and the
  newest preceding stable release. Verify the selected candidate artifact and
  preserve saved preferences through installation and repeated restarts. Require
  these installed-app checks before release attestation and publication.
- Present release highlights in a wider, compact layout with concise descriptions,
  keeping the full technical detail in this changelog.
- Align the Python package, scientific extension, frontend, desktop manifests
  and lockfiles with v3.4.0, and use v3.4.0 as the release workflow's default
  target.
- Simplify the README around v3.4.0's capabilities, setup and documentation,
  removing older-version summaries, the old screenshot tour and download counts.
- Update browser acceptance checks for model-region selection, converted radar
  scales, plain Point headings and independent parameter descriptions. Verify
  the release popup fits without scrolling at 1280 × 800 and 1920 × 1080.
- Remove the model name from forecast playback while keeping the selected
  forecast hour visible. The forecast toolbar still identifies the model.
- Keep every parameter category visible in the left column, with Winter Weather
  last. Give the description a separate glass card below the main picker;
  size it to its text and available screen space. Both cards move and close
  together in toolbar and multi-panel selectors. Reserve room for descriptions
  so preview changes preserve the main list's height, position and scroll offset.
- Remove the decorative pins beside the Point panel title and above its
  empty-state message, keeping its Layers and close controls.
- Keep the projection setting compact, with equal-width Flat map and Globe
  choices, single-line labels and the all-panels scope under its heading.
- Separate the forecast model picker into always-visible CONUS, Global and
  Regional controls. Group NAM and RAP under Regional in both map and sounding
  selectors; keep NAM 3km CONUS under CONUS. Open the selected model's region,
  search across regions, align grid spacing in clearer rows, and keep the current selection visible
  with readable glass and the original drag/close icons. Preserve the chosen run and hour
  when reselecting the current model. Keep regional grouping in the sounding selector.
- Simplify the sounding sidebar with one integrated level editor beside the
  profile controls, side-by-side original/new values and a compact Apply action.
  Group zoom, fit and unit controls, move image quality into Export and hide
  empty undo controls until edits create history. Fold View while editing to
  reduce scrolling. Combine PNG dimensions and size, and replace repeated
  instructions and success paragraphs with one status.
- Show Automatic, Low, Balanced and High as selectable buttons in one row,
  with an always-visible comparison table for density, smoothing, labels,
  memory and blur. Show the active profile, selection reason and automatic
  quality reduction in one summary, and keep map-recovery guidance visible.
- Review app-update installation before downloading, with an explicit account
  of saved preferences and disk caches retained and the open soundings, edits,
  chart changes and undo/redo history lost. Allow a return to Soundings to
  export a picture, explaining that PNGs cannot restore editable work. Require
  another review when local sounding work changes during the download.

### Fixed

- Keep active forecast downloads and individual retries running while another
  hour's product availability is checked. Cancel work when its model, run or
  verified product selection changes, keep Stop Download available during checks,
  and clear stopped jobs before returning to an earlier selection.
  Keep the download-control test focused on its four required hour states to
  avoid full-run rendering causing timeouts on hosted test machines.
- Reuse readable saved frames to verify product availability when provider
  inventories fail, keeping previously downloaded maps accessible after restart
  without offering unsaved or corrupt fields.
- Keep transported map bounds stable across projection-library platforms, and
  update release checks for mandatory installed Windows acceptance and completed
  popup animations before measuring highlight layout.
- Keep Units settings within the 1280 × 800 desktop viewport by tightening the
  two unit cards' vertical padding, retaining all controls and descriptions.
- Require another update review for unapplied sounding inputs, drag edits and
  recalculations made during the download. Keep the editor mounted when cancelling
  installation, and stop installation if preferences cannot be saved to disk.
- Handle browser disconnects during response headers and bodies, including Windows
  connection-aborted errors, without logging an internal provider failure or
  attempting a second response to a closed connection.
- Use theme-aware, full-opacity text for the parameter and model search
  placeholders so the prompts remain readable on glass in dark and light modes.
- Center sounding-render errors in an empty chart area and use a compact card
  near the bottom when a chart is retained. Remove their decorative error icon,
  explain lost connections plainly and offer Retry instead of a dead-end message.
  Preserve the current chart and pending edit after a failed recalculation.
- Use the same glass fill and blur for the forecast model, run and hour pickers,
  removing the model picker's extra opaque tint.
- Render scientific unit exponents as superscripts in parameter badges,
  descriptions, scales, hover values and point readouts, including m²/s².
  Retain source units for calculations and preserve the palette's native ticks.
- Allow ten hours after an ECMWF 9km cycle before recommending it, replacing
  the seven-hour estimate that selected runs before their split files arrived.
  Keep exact-run availability checks and advise choosing an earlier run when files are missing.
  Accept ECMWF cache queries through F360 in desktop and browser paths while
  validating each model's native forecast steps and cycle limits.
- Show parameter-load failures in a centered, dismissible popup with a retry
  action and selected forecast context. Remove the retry overlay from the toolbar;
  its Parameter control reopens a dismissed failure.
- Reduce the vertical inset around forecast toolbar buttons so the orange
  highlight sits closer to the toolbar's top and bottom edges.
- Keep Skew-T and hodograph readouts glass in light mode, with a stronger white
  tint that preserves readable labels and values over the chart.
- Apply selected wind units consistently to radar velocity hover values and
  numeric scale labels while retaining native calibration and color thresholds.
- Give each instance of the unit controls an independent radio-group name so
  the shortcut and Settings remain synchronized when both are mounted.

### Security

- Update Vite to 8.3.5 and the development dependency lock to Undici 7.30.1
  and Zod 4.6.7 to clear the reported frontend advisories. Retain the supported
  Node.js range and existing runtime dependencies.
- Require Tokio 1.53.3 in the desktop to include the upstream I/O-safety fix.

### Removed

- Remove the display-units shortcut and popup from the Model Viewer and Live
  Tracking toolbars. Keep unit preferences in Settings and sounding view tools.
- Remove the download-history graph, snapshots, collector, associated tests and
  branch-backed publishing workflow, allowing `main` to remain the only branch.

## [v3.3.0] - 2026-10-25

### Added

- Add a minimal Download History graph to the README, with measured UTC dates
  and one application-download series. Start with the verified 1,849-download
  baseline; collect daily measurements on a separate statistics branch. Exclude
  updater metadata and support assets, retain auditable executable/ZIP counts,
  and explain that earlier history and unique-user counts cannot be inferred.
- Explain model-sounding download, decoding and calculation stages using real
  backend progress, with a separate rendering message for the image. Retain
  received-byte totals and show transfer speed only while downloading.
- Add inline coordinate and model-coverage validation messages, plus a clear
  cancellation confirmation that keeps request inputs and open soundings.
- Add searchable radar-site IDs in a separate Radar sites section of station
  search. Enable it only in Live Tracking; keep it disabled in Model Viewer and
  return to Stations when leaving Live Tracking. Selecting a radar site pins it
  in the active live panel and centers the map on its coordinates, preserving
  the selected sounding point and existing single-site product choices.
- Add a Hide all weather layers action that retains opacity and order.
  Add a legend view with enabled layers' color keys in the matching stack order,
  aligned warning/watch labels, source palettes, SPC hatching, report symbols
  and scan times. Keep map details and legends in separate views and save the
  selected view.
- Add a Radar scans picker before Site Tilt, matching the forecast-hour popup's
  movable layout and time-card grid. Show per-frame availability, distinguishing
  loaded scans, downloads, confirmed provider gaps, delayed scans and load failures.
  Keep unrequested frames marked Not loaded. Show actual scan times on hover or
  focus, combine the visible radar panels, and select a frame to load or retry it.
- Show simultaneous transparent glass readouts beside the Skew-T and hodograph,
  with chart-specific values. Link the native profile levels and chart coordinates
  in both directions at every zoom, support keyboard inspection, and show
  missing values explicitly.
- Add an All height charts diagnostic-panel option. Replace the Effective Layer
  STP panel with the three other native height charts, beside the selected chart.
  Disable the height selector in this mode and restore it when another diagnostic
  panel is chosen. Reuse the native charts and refresh all four after edits.
- Guide an empty sounding-controls sidebar with source selection, inspection,
  editing and export steps, plus a Choose a source action that focuses the
  selected source.
- Show original before values beside editable after values in the sounding
  editor, in the selected display units. Mark edited levels on the chart and
  in the level picker. Add a full-width undo-history selector to jump between
  retained edits, including reset, while keeping the existing undo/redo actions.
- Select a failed forecast hour to retry its field and wind/contour data without
  closing the forecast-hour picker. Reuse successful requests and stop retries
  on forecast changes.

### Changed

- Integrate dependency PRs #94–#99 into the 3.3.0 release branch: memmap2
  0.9.11 → 0.9.12, setuptools 84.0.0 → 84.2.1, pip 26.2.1 → 26.2.2,
  ecCodes 2.49.0 → 2.50.0, certifi 2026.7.22 → 2026.10.19 and numcodecs
  0.16.5 → 0.16.6. Retain the existing dependency ranges and constrain release
  builds to the updated versions.
- Permit Pillow 13 and pin release builds to 13.0.0, updating the installation
  reference and dependency contract together to clear the image-library audit.
- Avoid starting an xdist worker subprocess for single-worker test lanes,
  retaining their selection, coverage and performance checks.
- Run the existing complete offline release gate on release pull requests,
  alongside the normal hosted checks, avoiding a separate workflow dispatch
  that repeats the other lanes. Keep release-dispatch validation unchanged.
- Update browser and desktop test selectors for movable Layers controls,
  sidebar sounding details and the separate legend view, retaining the existing
  rendering, map-picking and metadata assertions. Reopen Layers before checking
  a paused forecast, and wait for popup animations before measuring the fixed
  footer, keeping its exact position assertion.
- Limit automatic update checks to the UTC windows starting at 00:00 and 12:00.
  Persist attempted checks across restarts, including failed checks. Catch up
  once after an offline start or resume, and keep manual checks available anytime.
- Group coordinate validation below the latitude/longitude pair in one compact
  notice with aligned allowed ranges, degree-unit labels and a short sign hint.
- Use Cancel request throughout model-sounding retrieval and profile preparation,
  replacing the download-only action label.
- Align the application, native-backend and desktop metadata for version 3.3.0
  and finalize its dated release documentation, retaining published 3.2.1
  downloads and historical release highlights.
- Lighten map hover cards in dark and light themes with a shared 32% glass tint
  and a softer shadow. Replace the nearly opaque alert/report-card fill while
  retaining full text opacity and the low-graphics/reduced-transparency fallbacks.
- Replace the small station-search dropdown with a centered, movable glass popup.
  Show sounding-station results immediately.
- Redesign Layers as a centered, movable glass popup, with keyboard movement,
  remembered position and independent scrolling for active and available layers.
  Use compact rows with visibility/add buttons and draw-order arrows. Keep 1%
  opacity adjustments and provider options inside each row's settings disclosure.
- Show HD/UHD PNG size, dimensions and a plain Ready to export label in a compact
  sounding Export section. Align size beside resolution and make Export PNG the
  primary action, with Copy beside it. Reuse completed native views, including
  concurrent requests and resolved drag edits, with a bounded session cache for
  recent images.
- Swap the sounding sidebar between source forms and image controls. Keep
  profile information at the bottom of the sidebar and the level editor beside
  the chart. Group profile, view and export controls with readable action labels.
  Default to fitting the image's width and retain whole-image fit. Preserve
  source inputs and draft edits when switching.
- Move radar scan status, loading and refresh controls from the playback bar
  into the Radar scans picker.
- Merge forecast-download status and controls into the top-bar forecast-hour
  picker. Outline cached hours in green, downloading hours in blue and failed
  downloads in red.

### Fixed

- Update the desktop certificate dependencies to rustls-webpki 0.103.16 and
  webpki-root-certs 1.0.10, addressing RUSTSEC-2026-0382 and RUSTSEC-2026-0383
  without suppressing the dependency audit.
- Reject non-decimal or out-of-range sounding coordinates and points outside
  published model bounds before sending a model request. Choose an offered
  forecast hour when the selected cycle cannot supply the default hour.
- Keep cancellation ownership with the current sounding request, and discard a
  model profile cancelled during calculations before it enters the open cache.
- Keep sounding Copy and Export unavailable while a new image is rendering or
  an edit has failed.
- Move weather overlays past only the active workspace's visible layers, so saved
  layers from another workspace cannot intercept the draw-order arrows. Keep
  provider menus usable inside the Layers popup and retain keyboard focus when
  a visibility switch moves between its active and available lists.
- Center incomplete-layer and map-rendering recovery notices in the affected map
  panel, keeping their retry actions clear of the bottom playback controls.
- Remove the duplicate yellow FRZ annotation from the Skew-T on every panel,
  including Winter. Retain the blue 0 °C freezing-level marker, wet-bulb zero,
  growth zone and lapse-rate annotations.
- Keep the linked hodograph inspection marker moving through valid wind levels
  above the visible 12 km trace, using native wind coordinates independently of
  editable points. Keep both chart popups visible above that height. Retain
  missing-wind and out-of-chart handling.
- Use the circular hodograph marker for keyboard focus instead of drawing the
  global rectangular focus outline around the wind inspection control.
- Save the exact current map centre and zoom before rebuilding the map, including
  workspace and projection changes during a gesture or before the camera snapshot
  delay expires. Keep the inspector's source disclosure expanded or collapsed
  through model-catalogue loading and workspace changes. Verify that model,
  parameter, layout and workspace changes retain the selected point and inspector
  visibility, alongside the existing synchronized camera.
- Use the normal WebView profile for public-updater acceptance on its disposable
  Windows runner. Seed preferences in the same profile the installer relaunches,
  rather than a process-only override the Windows shell does not preserve.
  Keep isolated profiles for the other installed acceptance modes. Capture
  WebView2 evidence by process ownership in either mode and fail if it is missing.
  Record verified public v3.2.1 downloads, provenance and interactive-updater
  results in the performance report and continuation checkpoint.

### Removed

- Remove the stacked sounding chart toolbars, bottom readout strip and repeated
  interaction hint in the Info footer, plus the export-readiness checkmark.
- Remove the separate forecast-download popup and timeline button.

## [v3.2.1] - 2026-10-20

### Fixed

- Release deck.gl's default canvas observers after map overlay removal, including
  failed cleanup. Stop display-scaling listeners retaining detached maps when
  changing projection or switching between Model Viewer and Live Tracking.
- Recover forecast requests that return to a field while its previous download
  is stopping. Replace fully abandoned acquisitions and preserve shared work
  while another consumer needs it; old cleanup cannot remove a new acquisition.
- Stop sibling and queued model-field range transfers after a provider failure,
  retain the original failure, and check cancellation before opening another
  connection. Preserve source order, weather values and existing timeouts.
- Stop automatic forecast playback preparation and prefetch outside Model Viewer,
  preserving the retained map, cached frames and explicit bulk-download ownership.
- Identify intentional cancellations separately from genuine backend failures.
  Correlate native errors and timeouts with request tokens, wire IDs, methods
  and bridge generations; retain real failures and unexpected replies in logs.
- Report renderer startup and later draw failures for every map panel, with
  recovery after a successful draw and an explicit reload action. Show imagery
  decode and missing wind/contour errors with layer retry controls; stale image
  fallbacks retain their original timestamp. Keep an initialized primary map
  mounted through a recoverable overlay error so its next draw can clear the
  notice; retain reduced rendering for failed startup.
- Preserve the entered observed station when source tabs or workspaces remount;
  update it on an explicit station selection. Keep all workspace UI settings
  usable in memory if browser storage fails, with one warning per session.
- Select every profile time in multi-time sounding files. Keep chart calculations,
  edit/undo histories and PNG exports tied to the selected time; preserve edits
  on other times when switching, and include them in discard protection.
- Inspect arbitrary forecast points with the keyboard: pan a map with arrow keys
  and press Enter to select its centre through the existing point inspector.
- Keep release-highlight close controls visible in smaller windows while long
  notes scroll. Exercise all sounding times and the current highlights in the
  existing browser/desktop acceptance checks.

### Changed

- Replace grey hover fills with the orange accent across shared controls,
  navigation, Settings, lists, calendars, map controls and scrollbars in both
  light and dark themes. Keep primary-action text readable and disabled controls
  inactive.
- Remove native transport linework and road labels from the map, including the
  thick black road network. Keep coastlines, political borders, rivers, place
  labels and weather overlays, including after theme changes and style reloads.
- Combine forecast-hour loading and download details into one Forecast Hours
  control, with saved-on-device and memory counts, progress, cache checks and
  a full-width load/stop/retry action in one panel. Put memory readiness beneath
  the saved-hour progress and make missing/failed hours expandable, with orange
  hover/focus feedback and native expand/collapse animation that keeps the panel
  anchored above its trigger.
  Use Title Case for its text, and place the icon-only Fast/Smooth playback
  toggle beside Loop. Browser checks wait for hover transitions to settle before
  comparing colors, retaining the animation and playback assertions.
- Add opt-in installed Windows acceptance for preference retention, repeated
  restarts and signed interactive updates, with a separately opted-in 15-minute
  heap diagnostic, process sampling and native presentation traces on disposable
  runners.
  Keep hardware identity and incomplete measurements explicit in the evidence.
  Emit each progress update once and mark unavailable presentation measurements
  as unverified. Remove the two-hour stability workload and its acceptance gate;
  exclude it from v3.2.1 release requirements.
  Give the existing four-panel fixture download its bounded 60-second readiness
  wait on hosted software rendering, retaining every cache/playback assertion,
  the overall test deadline and all scientific/performance timing gates.
  Pause its simulated clock before creating auxiliary renderers so the one-hour
  clock jump cannot falsely fire their existing 15-second startup deadlines.
- Reclaim unreachable Qt chart buffers between serial sounding renders, including
  failed renders. Fifteen paired worker requests preserve exact PNGs and view
  metadata; measured peak working set falls from 683.3 to 448.4 MiB in that
  sequence. Keep chart dimensions, calibration, profile edits and lossless exports.
- Retain HTTP connections for the existing bounded field-download concurrency,
  avoiding repeated connection churn across concurrent products without adding
  workers or blocking cancellation on connection-pool admission.
- Add focused cancellation, provider-failure, connection-reuse, workspace and
  renderer cleanup regressions, real browser interaction checks, and
  patch-specific measurements and continuation checkpoints.
- Allow the requested 20% headroom on the local serial-release NPZ timing ceiling
  (14.0 to 16.8 seconds), retaining its measured baseline, hosted limits,
  scientific tolerances and output assertions.
- Reuse unchanged station and observation label layouts across forecast contour
  frames, invalidating on camera, selection, label visibility or source changes.
  Four panels over 30 frames reduce station projections from 111,960 to 3,732;
  this work-count result does not establish a desktop FPS speedup.
- Require real browser/Python lifecycle and native sidecar cleanup checks in CI,
  and audit the locked npm/Cargo and release-constrained Python dependencies.
  Add a resolved Windows runtime CycloneDX SBOM to release artifacts, checksums
  and provenance, including dependency edges, available licenses and graph limits.
- Require the final staged updater signature and signed version to verify through
  the real updater library, including tampering rejection; add a disposable-runner
  in-place installer upgrade and frozen rendering check. Record the verified
  candidate's hosted test, installed-upgrade, SBOM and provenance evidence in
  the performance report and recoverable checkpoint.

### Security

- Build the Windows bundle with CPython 3.13.16 and its OpenSSL 3.5.9 runtime,
  replacing the old CPython 3.11.9/OpenSSL 3.0.13 binaries found in the candidate.
  Include both runtime license notices and verify the actual TLS version.
  Update the existing NetCDF4 dependency to 1.7.5 so its official Windows wheel
  supplies OpenSSL 3.6.5 and curl 8.23.0 instead of 3.6.0 and 8.17.0.
  Inventory every shipped file, PE version/import and external Windows/WebView2
  requirement in the SBOM, including wheel-mangled native-library aliases.
  Preserve unresolved optional compression imports and static-library limits.
  Retain the Linux GTK RustSec warnings with explicit
  Windows non-applicability evidence and a guard against affected Windows edges.
- Remove unused legacy ZIP updater extraction and its three reported RustSec
  advisories while retaining signed NSIS updates, TLS and system proxy support.
  Constrain aiohttp to 3.14.5 to address three reported Python advisories.

## [v3.2.0] - 2026-10-19

### Fixed

- Release a cancelled request's queued worker slot immediately, including
  cancellation received before submission. Keep running downloads cooperative
  and send one cancellation reply without waiting for busy workers to finish.
- Retry temporary sounding calculation failures on later renders instead of
  retaining failed diagnostics in the prepared input cache.
- Select above-ground pressure levels separately for each point's fallback
  surface-vorticity stencil, including its neighboring wind cells. Filter the
  compatibility path by surface pressure and original common wind levels,
  leave unusable stencils missing, preserve direct-vorticity precedence, and
  invalidate derived model soundings with the previous fallback values (E04).
- Align sounding-file imports at 5 MiB in the UI, Rust and Python, reserving
  space for base64, UTF-8 names and JSON metadata. Reject oversized serialized
  requests locally before they can disrupt other bridge replies (E05).
- Carry forecast-download and model-sounding cancellation through the frontend,
  desktop or browser transport, worker queue and provider. Stop unused transfers
  between chunks, cancel obsolete preloads after selection changes, and preserve
  shared work while another preload or visible panel still needs it. Keep
  cancellation and progress available outside the bounded 24-request work
  admission limit; request cancellation after bridge timeouts (E06).
- Remove a failed model sounding's generated files and raw-download directory
  after extraction or decoding unwinds, preserving concurrent successful opens.
  Report malformed portable inputs as sounding errors (E07).
- Preserve old cache leases owned by live processes. Record process birth
  identities to reject reused PIDs; use Windows process-query APIs and retain
  protection when ownership metadata cannot be read (E08).

### Changed

- Refresh the README tour with current 1920 × 1080 app screenshots, release
  highlights and v3.2.0 downloads. Ignore generated release staging folders
  and TypeScript compiler state. Keep agent and release instructions local
  and excluded from Git.
- Require AI agents to maintain the changelog and user-facing release
  highlights through repository release instructions, preserving the
  unreleased status until publication is explicitly authorized.
- Redesign Overview around three clear workspace choices for Model Viewer,
  Live Tracking and Soundings. Remove decorative icons and nested cards,
  keep model availability and session activity in expandable rows, and retain
  direct sounding-source navigation and saved forecast selections.
- Prepare upcoming model-field images before playback advances, yielding
  between packing tasks. Share prepared Sharp and Smooth data across panels,
  cancel obsolete preparation, and preserve full field values and palettes.
- Reuse one pristine decoded sounding in the serial render worker, cloning it
  for each request and retaining only independently calculated diagnostics.
  Invalidate reuse when source files, sidecars, science configuration or profile
  inputs change; preserve exact chart pixels, edits, metadata and export quality.
- Reuse one model-hour source across repeated forecast sounding requests,
  retaining independent point profiles, exact model/run/hour/member identity
  and point-provider boundaries. Share downloads without letting one Stop
  cancel another consumer; bound background producers and protect active
  sources during storage clearing and shutdown.
- Decode model, radar and satellite base64 bodies directly into their final
  native map frame and remove redundant frontend PNG copies, preserving all
  binary contracts, data validation and immutable image bytes.
- Reduce HD and UHD sounding PNG encoding effort while preserving every
  decoded pixel, chart dimension and lossless export. Keep original-size
  compression and explicit compression overrides available.
- Enforce configured persistent batch-cache limits at startup and after cached
  datasets close and release their directory leases, including long runs (E09).
- Bound forecast map files to 2 GiB and 48 hours after use. Evict old frames
  before retaining new ones, preserve active partial writes and skip symlinks,
  junctions and unmanaged files. Reconcile concurrent backend writes after
  publishing. Keep rendering usable when the disk is full or
  protected files prevent retaining another frame (E09).
- Acquire a cold model product once for its raster, winds and contours, sharing
  the compact results across simultaneous requests and releasing raw arrays.
  Keep usable raster data when auxiliary geometry fails, and allow retry (E10).
- Distinguish forecast hours saved to disk from frames ready in memory. Add
  download details with both counts, missing and failed hours, cache checking,
  and retry. Reconcile counts after memory eviction and cache clearing while
  retaining bounded memory and rolling playback prefetch (E11).

### Added

- Show concise release highlights once after an installed version changes,
  with a permanent summary and a View highlights action in Settings → Updates.
  Share version-specific notes with the updater feed, while fresh installs
  continue to open Overview.
- Add a Stop download action beside a model sounding's transfer progress (E06).

## [v3.1.0] - 2026-10-18

### Added

- Show measured values when hovering over native radar in Live Tracking,
  following each panel's product, site, tilt and scan. Preserve missing data,
  range folding and lower-bound echo-top heights without extra network requests.
- Open Overview by default at startup. Give Model Viewer and Live Tracking
  dedicated entry cards, group the four sounding sources together, and defer
  provider checks until Model availability is expanded.
- Add Correlation Coefficient from the native Level II RHO moment, sharing
  reflectivity downloads across products and panels. Add single-site Enhanced
  Echo Tops from NEXRAD Level III product 135, with an interactive height scale
  in thousands of feet. Check correlation tilts automatically; Echo Tops uses
  the full volume. Include both in history playback and the radar session cache.
- Capitalize radar product titles consistently, including Base Reflectivity,
  Velocity, Correlation Coefficient and Enhanced Echo Tops.
- Use native NEXRAD Level II volumes for single-site base reflectivity, preserving
  250 m gates and half-degree radials where the radar supplies them. Keep the
  BR HiRes colour table, actual sweep times, missing sectors and range folding.
  Share one download across panels, tilt checks and elevation changes; retain
  two compact decoded volumes and bound raw session downloads to 512 MiB.
- Show radar data, satellite imagery, surface observations and warnings/watches
  separately in Settings → Storage, with real disk usage and individual Clear
  actions. Include raw Level II volumes in radar usage, keep forecast images
  separate, and remove live caches with app-session cleanup, including forced
  Windows browser-preview shutdown.
- Optimize Live Tracking's past-hour downloads with two independent download
  slots, stable five-minute history addresses and a byte-bounded compressed
  frame cache. Reuse loaded frames across panels and minute-clock updates,
  prepare playback images before advancing, and retain recent imagery during
  refresh decoding. Bound decoded bitmap reuse separately by graphics profile.
  Render native radar as lossless indexed PNGs, preserving full
  resolution, colour tables, missing data and range folding with smaller transfers.
- Automatically check published radar tilts for the selected site, product and
  viewing time. Offer verified elevations in both pickers, select an available
  cut when needed, and skip unavailable cuts during background preloading.
  Reuse Level II reflectivity volumes and briefly cached Level III velocity
  directory metadata for the checks.
- Show radar site IDs in Live Tracking with a Radar site labels toggle under
  Layers → Map details, using the same rounded label design as sounding stations.
  Remember the choice independently for each panel and
  space labels to avoid crowding as the map moves or zooms.
- Apply the BR HiRes base-reflectivity colour table to single-site radar imagery
  and its interactive dBZ scale, preserving all 18 stops from 0 to 95 dBZ.
- Preload reflectivity and velocity tilts in Live Tracking after the
  displayed scans, with two background requests at a time and shared panel caches.
  Reuse a bounded WGS84 projection lookup across products, tilts and scans, and
  retain a recent scan of the same tilt while its next update loads.
- Add a separate Live Tracking workspace below Model Viewer. Move radar,
  GOES satellite and surface observations into
  its own map with independent layers and a live clock. Keep search, Layers,
  Point and fullscreen controls; preserve forecast panels when switching back.
- Add separate NWS warning and watch layers to Live Tracking, with official
  hazard colours, storm and zone polygons, and issue/expiry times on hover.
  Keep SPC outlooks and storm reports in Model Viewer. Retain warning/watch
  snapshots in the temporary session cache; report unavailable history instead
  of substituting current alerts for a past time.
  Cross-check empty map responses against the NWS alert feed so a service update
  cannot be mistaken for an all-clear.
- Browse the previous 60 minutes, refresh enabled sources, or cache the past
  hour at five-minute steps where history is available. Keep source imagery
  at its existing resolution, report missing scans, bound image memory, and
  store live downloads only in the temporary app-session cache.
- Reuse the compact map player for live playback, with stepping, speed and loop
  controls. Support one, two or four synchronized live panels with independent
  radar products, sites, satellite channels and layer settings. Show the app title
  and slim radar scales matching Model Viewer, with numeric dBZ and mph hover
  readouts and the source's labelled legends for other radar products.
- Add centered Site, Site Product and Site Tilt controls to Live Tracking,
  synchronized with the active panel and Layers. Load tilt-specific numeric
  NEXRAD reflectivity and velocity, show the scan's actual elevation, and keep
  each tilt separate in playback, saved panel settings and the session cache.
- Render numeric NEXRAD base velocity with the reference colour table from
  -200 to +200 mph and a matching vertical scale. Preserve missing gates and
  range-folded returns, and retain each frame's actual radar scan time.

### Fixed

- Initialize each map's saved or default camera before attaching the weather
  overlay, so station hover and click picking use the displayed geography from
  startup instead of selecting a station elsewhere in the world.
- Keep the preceding radar request visible during a minute refresh when the
  provider's latest scan is delayed, while rejecting a different site, product,
  tilt, or history direction and scans beyond the provider window.
- Include actual scan times in radar-scale details and flag scans more than
  ten minutes behind the selected time.
- Reset live-history readiness when the selected data sources change, and stop
  queuing downloads for the old selection. Keep cached data reusable when
  returning to that selection and preserve readiness during opacity changes.
- Refine Live Tracking's hour-cache and Live controls with the player's rounded
  glass styling, orange accents, a separated frame count, and clear loading,
  ready, retry and resume labels.
- Replace the coarse coastline overlay with an outline from the detailed basemap
  above weather layers, use a thicker 2.4 px shoreline, and hide offshore maritime
  borders around islands.
- Keep Live Tracking on a flat map and disable its Globe option, while retaining
  the saved projection for Model Viewer.
- Remove the −0.2° and 0.0° / 0.2° radar tilt choices from the controls and
  background preload; restore saved selections of either to the default 0.5° cut.
- Use orange highlights for top-bar dropdown buttons and options on hover and
  keyboard focus in Model Viewer and Live Tracking.
- Stop map clicks from placing points in Live Tracking and hide its Point buttons.
  Hide the Model Viewer point there while preserving it when returning, and keep live
  surface observations centered on the map or selected station.
- Convert grid-relative model winds to true north before assembling surface
  and pressure-level soundings. Use the GRIB wind-reference and projection
  metadata in both Python and Rust, preserve earth-relative winds and missing
  values, and apply the corresponding correction to the cfgrib fallback and
  HRRR Zarr paths. Invalidate derived model caches and batch resume identities
  that could otherwise reuse the previous wind directions.
- Stage and validate portable NPZ/JSON sounding pairs before publishing them.
  Restore an existing pair after write failures or cancellation, remove new
  partial outputs, and retain recovery files if restoring the old pair fails.
  Apply the same safeguards to model, ERA5, WRF, IFS, Open-Meteo, GeoMet,
  observed and box-mean output writers. Match new output-pair identities during
  validation so data and metadata from different writes cannot be reused as a
  valid cached pair; retain compatibility with complete legacy pairs.
- Protect local sounding changes and undo/redo history when closing soundings
  or opening more than twelve. Evict an unmodified sounding first; require an
  explicit discard decision if local work would be lost. Cancel and Escape
  keep the work, and late edit responses cannot recreate a closed view.
  Show the station and launch details in a wider confirmation with clearer
  wording and separate cancel and discard actions.

## [v3.0.3] - 2026-10-17

### Added

- Add Load hours beside Loop in the forecast timeline, with a ready-hour count,
  progress strip, stop and retry states. Download every forecast hour for the
  visible panels, including wind barbs and contours, and retain compressed
  frames in the map cache without bypassing the memory budget. Storage settings
  include these downloaded frames in map-cache usage and cleanup.
- Add a saved Fast / Smooth playback button. Fast switches frames instantly;
  Smooth briefly blends forecast colours while preserving the actual hourly
  values. Honour reduced motion and stop the blend immediately when paused.
- Refine the playback bar with consistent control spacing, a distinct play
  action, compact progress badges and accent highlights for active controls.
- Add a saved Flat (Mercator) / Curved (Globe) choice in Layers → Map details,
  shared by every panel. Draw NAM 3 km, RRFS and REFS domains from their actual
  CONUS grid perimeter, matching HRRR, in either projection. Reset layers also
  restores the flat projection.
- Add 2 m AGL Theta-e in kelvin with the supplied 1 K colour bands and 10 m
  wind barbs in knots to HRRR, NAM 3 km, RRFS and REFS. Derive theta-e using
  MetPy's Bolton formulation, 2 m temperature/dewpoint and surface pressure.
- Remember the map layout, active panel, layer order, station labels, radar,
  satellite and storm-report options, layer category and selected model between
  sessions. Reopen the model on its latest suggested run. Add a Layers reset
  for all panels and a Workspace settings reset that keeps open work and data.
- Show a download strip while fetching or importing a sounding, with an
  accessible request status and reduced-motion support. Point-model soundings
  show live received bytes and transfer speed, followed by a processing state.
- Add Storage settings with cache usage, per-category cleanup and clear-all
  controls. Keep open soundings, saved files, pinned data and active downloads.
- Add Surface-Based Lifted Index to HRRR, RRFS and NAM 3 km, shown in Celsius
  with the supplied colour bands. Keep its values in Celsius when temperature
  preferences change, and normalize the Kelvin offset in NAM/RRFS data.
- Add 11 other HRRR map products: total precipitation, effective storm-relative
  helicity, gusts, maximum updraft velocity, precipitation rate, precipitable
  water, snow depth, and 10 m wind speed, plus liquid-equivalent snow, sleet and
  freezing-rain rates with the supplied colour tables. Show total precipitation,
  precipitable water and snow depth in inches and general precipitation rate in
  inches per hour with the supplied inch scales. Keep the winter-type rates in
  liquid-equivalent mm/h; they do not represent snow depth or ice accretion per
  hour. Include units and descriptions.
- Extend the supported HRRR weather products to NAM 3 km, RRFS and REFS members,
  using each model's available fields and accumulation periods. NAM omits
  lightning and effective-layer helicity. REFS adds total precipitation, gusts,
  10 m wind, precipitable water and maximum updraft velocity; its reduced stream
  omits effective-layer helicity, surface lifted index, instantaneous
  precipitation rates and snow depth. Sum NAM's non-overlapping precipitation
  intervals from the run start, accounting for its three-hour resets. Run totals
  start at zero at F000; NAM/RRFS/REFS hourly maximum updraft velocity starts at
  F001.

### Fixed

- Include interrupted map and outlook cache files in Storage usage and reclaim
  partial files older than an hour, keeping recent writes protected.
- Restore real weather providers after bridge-map tests, including failures,
  so fixture data cannot leak into later GRIB, precipitation or radar checks.
- Buffer multi-panel playback across the upcoming frame window in parallel,
  including wind and contour data. Keep the loaded hour visible until every
  panel's next frame has loaded or reported an error, overlap loading with the
  playback interval, and avoid showing background prefetches as a loading
  current frame.
- Simplify the map view and saved-settings wording, with balanced spacing,
  separated notes and a clearly placed reset action in Workspace settings.
- Keep labels and wind/report symbols above curved-map geometry so outlook
  fills and the globe surface do not slice through their text or icons.
- Load wind and storm-report symbols through the browser's image loader so the
  app's content-security policy does not block their SVG atlases.
- Shorten the Settings section names to Playback and Device Info.
- Show map panel titles only in Model Viewer, hiding them in Overview, Logs,
  Soundings and Settings while keeping the selected map layout and products.
- Fit all eight Settings sections and the save hint at 1280 × 800, with browser
  checks for every heading and clipping. Load manifest-derived versions correctly
  in browser and desktop end-to-end test runners.
- Use orange hover and keyboard-focus feedback throughout the Layers panel,
  with outlined selected tabs and enabled layers so their states stay clear.
- Match the Point panel's buttons and Station & source disclosure to the orange
  hover and keyboard-focus feedback used by Layers.
- Keep parameter previews compact at a steady height so hovering STP, updraft helicity,
  effective storm-relative helicity and EHI does not shift the scrolled list
  beneath the pointer in toolbar and map-panel pickers. Longer descriptions
  scroll inside the keyboard-accessible preview.
- Close HTTP error responses in browser-boundary tests and assert they are
  closed, avoiding deferred resource cleanup under warnings-as-errors.
- Check station availability automatically for the observed launch, with live
  checking, available and not-reported states, the checked time and retry controls.
  Keep station details, hover tooltips and map markers on the same result.
- Separate map panel numbers from parameter titles with a bullet.
- Name the failed operation in all backend error notices, including storage,
  model availability and sounding download progress, with a compile-time check
  that every frontend command has an error title.
- Balance sounding toolbar groups and dropdown padding, and use highlighted
  selections without checkmarks in sounding and map-layer dropdowns.
- Show map catalogue errors with a retry action instead of incorrectly
  labelling models as "Soundings only" when their parameter catalogue fails.
- Give open soundings their own scrollbar, keeping the source controls visible.
- Remember dragged popup positions separately for each forecast picker and map
  panel, while keeping new popups centered and saved positions on screen.
- Keep maximum updraft velocity in its scientific units when wind preferences
  change.
- Use rounded scale labels after converting display units, and apply selected
  units to storm-report magnitudes and observation tooltip temperatures.
- Read observation temperatures from numeric fields so display values remain
  available when descriptive wording changes.
- Derive version expectations in release checks from the app manifests instead
  of repeating version numbers in tests.
- Give queued model availability checks their full network timeout, preventing
  other checks from making available models appear unavailable.
- Keep forecast-model GRIB downloads and their metadata inside the desktop
  session cache, including ensemble members. Remove them when the app closes,
  even when a busy backend must be stopped after the shutdown timeout.
- Remove each sounding's GRIB directory and metadata when it leaves the
  bounded cache. Saved files and persistent model caches keep their existing
  retention rules.

### Performance

- Reuse directory metadata and the initial model-entry scan during cache
  cleanup, retaining link checks, active-download protection and a fresh usage
  scan after deletion.
- Skip linked directories while finding model-cache metadata instead of
  resolving every entry's full path repeatedly.
- Reuse sounding-point tooltip text during chart interactions and share
  converted surface observations between map panels.
- Remove desktop session caches asynchronously so cleanup does not block the
  runtime thread during shutdown.

### Removed

- Remove Best Lifted Index from all map product catalogues.
- Remove eight unreferenced legacy import aliases, retaining their canonical
  scientific/provider implementations and the aliases still used in the repo.
- Retire the legacy Qt picker and viewer, GUI-only tests, import aliases and
  maintenance scripts from the v3 source tree. Remove `sharpmod-gui` and build
  only the Python backend for the Tauri desktop. Keep the shared scientific
  tools, headless sounding renderer, editing and export support. The published
  [v2.0.0 Legacy release](https://github.com/ShianMike/SHARPpy-Reimagined/releases/tag/v2.0.0)
  remains available for the old interface.
- Remove the remaining legacy Qt session/history, saved-location, recent-file,
  local-time and map-presentation helpers, their aliases and tests. Drop the
  unused export-settings migration and stale launcher references in current docs.
  Remove disconnected native save-dialog and picker/readout hooks from the
  headless renderer, and exclude the unused upstream GUI, progress and updater
  modules from frozen backend collection.
- Remove the unused ensemble summary API, desktop command, frontend client,
  contracts and fixtures. Retain member acquisition for threshold calculations
  and individual forecast-model members.
- Remove unused frontend controls and their stylesheets.

## [v3.0.2] - 2026-10-16

This patch brings together the workspace fixes and release build improvements
made after v3.0.0. It includes the updater, fullscreen control, 1280 × 800
minimum window size, and notice and tooltip improvements introduced in v3.0.1.
The app, installer, release page, tag, and update feed use v3.0.2.

### Added

- Add saved temperature (original, Celsius or Fahrenheit) and wind speed (knots,
  km/h, mph or m/s) preferences in Settings, with live examples and a reset action.
  Map scales, point readings, surface observations and profile editing use the
  chosen units; chart images, exports and wind barb markings retain their
  labelled scientific units.

### Fixed

- Show the app logo and title in the Overview header.
- Keep file import formats on one line and show the size limit in the upload box.
- Prevent deck.gl startup assertions by matching picking mode to each layer.
- Defer sounding layout measurements to an animation frame and ignore unchanged
  sizes, preventing ResizeObserver feedback loops.
- Open the existing parameter picker when a map panel title is clicked, applying
  the chosen parameter to that panel and restoring keyboard focus on close.
- Keep parameter category names on one line when selected.
- Give the parameter picker more room, separate category counts from labels,
  and clarify parameter names, units, descriptions, and caveats.
- Center forecast toolbar popups on first open, retain their saved dragged position,
  and let the Move handle's Home key return them to the screen center.
- Use the highlight alone for selected forecast models and parameters, removing
  checkmark columns so model details and parameter units align at the right edge.
- Center empty log results within the available space.
- Simplify Settings headings and the automatic-save hint by removing the marked
  decorative icons.

### Performance

- Check up to four model backends concurrently, allowing a completed or failed
  check to free a slot while other providers are still responding.
- Cache Windows build dependencies, reuse compiled release dependencies, and use
  faster installer compression. Larger downloads are an accepted tradeoff.
- Run the complete offline release test suite across parallel workers, keeping
  Qt tests together while retaining all tests in the release gate.

## [v3.0.1] - 2026-10-15

Patch for the v3.0.0 desktop interface. The release page retains the v3.0.0
title; the app, installer, tag, and update feed use v3.0.1.

### Added

- Check stable GitHub Releases on launch, hourly while open, and after
  reconnecting. Offer **Update now** and **Later**, with a manual check in
  **Settings → Updates**. Install only after a click, verify the updater
  signature, and save preferences before the installer restarts the app.
- Publish the signed installer, detached signature, and `latest.json` update
  feed alongside checksums and build provenance.
- Add a fullscreen button to the right of Point details, with F11 support
  and Escape to leave fullscreen in the desktop app.
- Set the minimum desktop window size to **1280 × 800**.

### Fixed

- Format SPC outlook hover details like the observation and storm-report
  tooltips, without repeating the risk label.
- Improve error and update notices with status icons, readable hints,
  consistent spacing, and separated actions. Simplify the Updates page.

The original v3.0.0 build needs one manual upgrade to this installer to gain
in-app updates. Subsequent higher versions can update the existing install.

## [v3.0.0] - 2026-10-15

v3.0.0 introduces the React/Tauri desktop interface with the existing
Python/Rust scientific engine. Windows downloads include an installer and a
portable ZIP; v2.0.0 Legacy remains available for the previous Qt interface.

### Release transition

- Introduce a React and TypeScript interface with a Tauri 2 desktop shell,
  MapLibre GL JS maps, and deck.gl weather layers. The existing `sharpmod`
  scientific engine and `sharpmod-rs` numerical backend remain authoritative.
- Designate **v2.0.0 Legacy** as the final release of the old PySide6/Qt GUI.
  Keep its existing `v2.0.0` tag, Windows ZIP, portable executable, checksums,
  dependency manifest, and Rust wheel available on the
  [legacy release page](https://github.com/ShianMike/SHARPpy-Reimagined/releases/tag/v2.0.0).
- Keep the legacy download linked from the README and subsequent release
  notes so users can choose the old GUI after the new interface is released.
  Legacy assets retain their original versioned filenames and download URLs.
- Keep `sharpmod-gui` available for legacy workflows during the migration.
- Rewrite the README and desktop usage guide around the v3 interface. Add a
  six-screen tour captured from the live v3 preview: the point inspector, two-
  and four-panel maps, imported sounding, Overview, and Settings. Keep the old
  tour linked as v2.0.0 Legacy documentation.
- Align the development Python package, native Rust package, frontend, Tauri
  shell, lockfiles, and default release tag at **v3.0.0**.
- Update Ruff to **0.16.10**, ecCodes to **2.49.0**, and all artifact-download
  workflow steps to **download-artifact 8.0.2**, pinned to its immutable commit.
  Include the upgrades proposed in dependency PRs #70, #71, and #72 in the
  v3.0.0 release preparation.
- Make bridge fixture checks portable across scientific backends and PNG
  encoders while retaining exact metadata, missing-data, and classification
  checks. Keep numeric differences below one hundredth of each displayed
  metric step. Test the native Skew-T independently of the retired window
  layout, and prevent renderer font settings from leaking into Qt chrome.
- Exclude Qt 6.12 from source installs after the Linux/Python 3.11 gate exposed
  a native reference-count abort in repeated Skew-T drawing. The Windows
  release keeps its existing Qt 6.11.2 pin.
- Return browser-preview rejection responses reliably on Windows by consuming
  bounded POST bodies before rejecting an origin or request path.
- Close process-local soundings and discard their cached images, analyses,
  and edit history when the backend restarts. Detect the replacement through
  status events or health polling, and retain the user's source-form inputs.

### Added

#### Interface and navigation

- Add consistent 120–180 ms transitions for controls, menus, drawers, tabs,
  disclosures, hover cards and notices, with sliding layer switches and visible
  loading feedback. Respect reduced motion, preserve focus during interrupted
  menu transitions, and keep map positions and weather readouts immediate.
- Fade the outgoing workspace when returning to Model Viewer and replay the
  map controls' entrance on each visit. Preserve the map instance and camera,
  cancel stale cleanup during rapid navigation, and honor reduced motion.
- Crossfade between one, two, and four map panels in 180 ms on supporting
  browsers, keeping the toolbar interactive and existing panels mounted.
  Use a CSS fade when native transitions are unavailable. Respect reduced
  motion and apply the latest choice during rapid switching.
- Replace the plain map loading text with a centered, theme-aware glass card
  and subtle loading indicator. Keep it visible until the map first renders,
  respect reduced motion, and show recovery controls if startup fails.
- Start station labels off in every panel when the app opens, including with
  saved preferences. Preserve other settings and label choices made while
  switching between one, two, and four panels during the session.
- Reduce test startup overhead with isolated thread workers and bounded
  concurrency. Use fake time for catalogue loading and automatic retry checks,
  retaining all existing tests and checking the retry schedule explicitly.
- Add Overview, Model Viewer, Soundings, Logs, and Settings workspaces around
  a shared station or forecast-point selection.
- Add a map-first shell with a compact navigation rail, floating forecast
  controls, a shared timeline, and a right-side Layers or Point details drawer.
  Keep the map mounted while another workspace is open to retain its view.
- Add System, Light, and Dark appearance choices, shared design tokens,
  locally bundled fonts, keyboard focus states, and graphics profiles.
- Add custom dropdowns with keyboard navigation, type-to-select, selected-item
  indicators, scrollable choices, and popovers matched to the trigger width.
- Add custom UTC date pickers with month/year navigation and a latest-date
  action. Sounding calendars open beside their source controls when space
  permits, with viewport-aware positioning.
- Add a model-backend overview with All models, Available, and Needs attention
  filters; availability counts; expandable provider responses; checked cycle
  and forecast hour; last-check time; and individual or bulk refresh actions.

#### Forecast maps and weather layers

- Add backend-supplied HRRR field products, including reflectivity, surface
  temperature and dewpoint, instability, inhibition, lapse rates, shear,
  helicity, severe-weather composites, and upper-air fields and contours.
- Add **2 m AGL Relative Humidity** to the HRRR **Surface** category, using
  the native percentage field and the supplied 0-100% colour table for maps,
  legends, and numeric inspection.
- Add **Lightning Flash Density** to HRRR **Surface**, using the native hourly
  maximum and supplied colour thresholds, with **flashes** as the display unit.
  Preserve readings above 15 while displaying them with the final colour.
  Match the exact class boundaries in Sharp and Smooth, including the fine
  lightning bands below 0.1.
- Extend the same map categories, colour tables, numeric readouts, height
  contours, and wind barbs to RRFS CONUS (25 parameters) and NAM 3 km CONUS
  (24 parameters; Lightning Flash Density is unavailable). Use each model's
  own published grids and forecast limits (84 and 60 hours respectively).
  Interpolate NAM's 0-1 km bulk shear from its pressure-level winds above the
  model terrain, with that method stated in the parameter information.
- Add 16 supported map parameters to each REFS member, REFSm1-REFSm5. Omit
  products whose inputs are absent from the reduced member stream, including
  200 mb winds, mixed-layer CAPE/CIN, most-unstable CAPE, and related composites.
  Apply the members' 60-hour forecast limit. Keep field, contour, and playback
  caches distinct for each model and member.
- Decode NAM's multipart GRIB wind records as separate U and V components while
  sharing their byte-range download, preserving correct wind speeds and barbs.
- Add model, run, forecast-hour, and parameter selectors connected to the
  provider catalogue. Apply model- and cycle-specific forecast-hour limits
  consistently to the toolbar, sounding source controls, and timeline.
- Add one-, two-, and four-panel layouts with a synchronized camera, model,
  run, forecast time, and selection. Each panel retains its own parameter,
  layer visibility, opacity, and pixel-rendering choice across layout changes
  and app reloads, with station labels reset to off on launch. Label choices
  made during the session persist when switching layouts.
- Add an independent parameter scale at the right of each panel. Two-panel
  scales use the normal height; four-panel scales are 20% shorter when space
  permits and shrink further to fit smaller viewports.
- Add scale inspection with pointer and keyboard controls, keeping each
  scale tied to the product and units in its own panel.
- Add a cursor readout that samples the cached numeric model grid directly
  and shows the product, value, and units near the pointer. Preserve raw
  sampled values when display smoothing is enabled.
- Add station search, point selection, station availability, geographic
  labels, model-domain outlines, and point details with an Open sounding action.
- Add zoom-aware wind barbs to the 200, 300, 500, 700, and 850 mb Height/Wind
  maps. Rotate HRRR grid-relative directions to true north and retain winds
  below the colour table's 50 kt threshold. Share compact wind grids with the
  height-contour query across panels; sample only visible, spaced grid cells
  after a pan or zoom settles, and reuse a cached symbol atlas during interaction.
  Model and surface wind symbols share exact half-feathers (5 kt), full feathers
  (10 kt), and filled flags (50 kt), with complete-symbol rotation and separate
  outlines so font metrics cannot shrink or disconnect their shapes.
- Add categorical, tornado, wind, and hail SPC outlooks; storm reports;
  MRMS mosaic and single-site radar; GOES satellite imagery; and surface
  observations with their own controls, opacity, and provider timestamps.
- Add layer ordering and weather/map-detail controls in the Layers drawer.
  Use the shared custom dropdown design for layer-specific choices.
- Add shared playback, previous/next frame actions, forecast-hour scrubbing,
  speed selection, looping, cached frames, and upcoming-frame prefetch.
- Add a reduced-rendering station list and map retry action when WebGL or
  renderer startup is unavailable.

#### Soundings and profile editing

- Add observed, forecast-model, ERA5 reanalysis, and local-file sources in a
  compact source sidebar. Label the observed source tab **Obs.**.
- Add source-specific station, date, launch, provider, model, run, forecast,
  and coordinate controls, with a selected-station shortcut and UTC context.
- Add a custom file chooser for supported sounding formats, including SPC
  text, BUFKIT, UWyo text, and `.npz`, with file-size guidance and errors.
- Restore raw WRF NetCDF imports in the File tab. Read an existing local
  `wrfout` path, select an available forecast time and a point in its domain,
  and use the existing WRF extractor without uploading or modifying the dataset.
- Add an open-sounding list with source/time summaries, selection, and close
  actions. Collapse the source sidebar to give the chart more space.
- Display the existing SHARPpy Skew-T, hodograph, and diagnostic rendering as
  a lossless PNG. Provide UHD and HD choices, fit-to-view, actual-pixel viewing,
  zoom controls, and drag-to-pan.
- Omit the legacy locator map from the new sounding viewer and its PNG exports,
  freeing the hodograph corner and its height markers for the sounding data.
- Restore temperature and dewpoint level editing on the sounding and wind
  editing on the hodograph. Show selectable handles and a profile-level picker
  for direct numeric edits, with changes applied through the backend renderer.
- Add Inspect and Edit profile modes, Undo, Redo, Reset profile, and keyboard
  undo/redo. Retain the original profile while previewing and applying edits.
- Add a Chart panels popover containing parcel choices SFC, ML, FCST, MU, and
  EFF, plus the backend's available height-chart and diagnostic-panel choices.
  Restore access to streamwiseness, theta-e, and STP-related chart selections.
- Add custom dropdowns for image resolution, profile level, height chart, and
  diagnostic panel, matching the source controls.
- Add Export PNG and Copy sounding image actions for the rendered view,
  including the chosen chart options and applied profile edits.

#### Backend integration and development

- Add a typed Rust command bridge and supervised Python sidecar for station,
  forecast, map, sounding, and diagnostic operations. Keep scientific
  calculations in the existing backend rather than duplicating them in React.
- Add a local live-browser preview that calls the real backend, alongside a
  separate deterministic fixture mode for automated interface checks.
- Add compact binary map frames carrying numeric cells, validity, scale,
  offset, geographic bounds, and provenance; colour model fields in the client.
- Add backend-rendered interactive sounding metadata and a dedicated render
  worker, with cached profiles and image variants scoped to the backend session.
- Add fixed REFS member sources REFSm1 through REFSm5 through NOAA NOMADS,
  sharing the RRFS pressure-level and surface-field retrieval path.
- Add the Open-Meteo Single Runs ECMWF IFS 0.25-degree sounding source using
  verified pressure levels and cycle-specific forecast coverage. Keep sources
  without usable pressure-level soundings unavailable rather than inventing data.
- Add frontend, binary-frame, bridge-contract, process-supervision, map,
  sounding, and provider regression coverage, plus a dedicated frontend and
  desktop-bridge CI workflow and migration documentation.

### Changed

#### Layout and readability

- Replace the interface's blue accents with orange for active controls,
  selected items, links, timeline highlights, and keyboard focus in both themes.
- Reduce glass blur and tint opacity in High and Balanced graphics profiles so
  floating controls retain more backdrop detail. Keep opaque surfaces for Low
  graphics and reduced-transparency preferences.
- Remove the redundant Soundings workspace header and consolidate profile
  identity, source/time, image dimensions, quality, and interaction hints in
  a compact horizontal chart header.
- Move parcel selection into Chart panels and remove the separate image footer
  so the chart uses more of the available height.
- Align sidebar inputs and dropdown menus; replace native-looking select and
  date widgets in the new sounding and layer controls with shared custom controls.
- Space the forecast toolbar controls evenly and reduce repeated field/time
  information. Loaded multi-panel title chips show the panel number and product;
  shared run, forecast hour, and valid time remain in the toolbar and timeline.
- Move multi-panel title chips to the upper-left of their own maps, below the
  shared toolbar in the top row. Give the lower row its own spacing and keep
  titles clear of the navigation rail on shorter windows.
- Keep parameter scales compact without repeated product/unit headings; retain
  their product context and units in accessible descriptions and scale readouts.
- Present surface observations with colour-distinguished temperature/dewpoint,
  readable outlined glyphs, spaced station models, and multiline provider/time
  details. Reveal more observations as the map is zoomed in.
- Structure storm-report popovers into a hazard and location heading, event
  facts, separate remarks paragraphs, and an attribution footer. Avoid repeating
  a magnitude already shown in the heading, and wrap long provider text.
- Apply the same readable popover layout to mesonet observations, separating
  station identity, observation time and offset, temperature, dewpoint, wind,
  and source instead of combining readings in one paragraph.
- Simplify cursor and point-inspector value messages while preserving numeric
  values, units, missing-data states, and coverage information.
- Remove the extra location icon from the forecast-point header. Align the
  Forecast & source labels and values, allow long source names to wrap, and
  distinguish hover, keyboard focus, and expanded states on its disclosure.

#### Colour tables and rendering

- Replace the model reflectivity colour table with the supplied blue, green,
  yellow, orange, red, purple, and grey reference bands.
- Replace surface temperature and dewpoint colour tables with the supplied
  Fahrenheit references, retaining their distinct cold/dry and warm/moist bands.
- Replace all Height and Wind pressure levels with the supplied 50–170 kt
  colour table, retaining geopotential height contours over the wind shading.
- Replace CAPE, CIN, lapse-rate, bulk-shear, storm-relative-helicity,
  supercell-composite, significant-tornado-parameter, and updraft-helicity
  colour tables with the supplied references. Keep the printed reference
  thresholds, including the CAPE 8,500 label, rather than normalizing them.
- Use the same backend palette definitions for field images, interactive
  scales, and legacy field rendering so colours and units remain consistent.
- Make **Smooth** the default model-field rendering mode. Retain **Sharp** as
  an explicit per-panel choice and preserve an explicitly saved preference.
- Smooth numeric cells before applying the colour table, with interpolation
  constrained to the local valid range and a missing-cell fallback. Use narrow
  screen-space antialiasing at colour-band boundaries instead of blurring the
  completed coloured image. Sharp mode retains discrete source-cell colours.
- Preserve more GOES source-image detail when zoomed, subject to the existing
  texture budget, instead of applying the former fixed 1024-by-768 ceiling.
- Improve the dark basemap with slate land, blue water, geographic context,
  and clearer boundaries. Keep coastlines and political borders above weather
  overlays, with rivers and inland-water outlines underneath and no heavy road
  outlines; retain the light-map appearance.
- Reduce stacked SPC outlook fills and draw categorical, tornado, wind, and
  hail labels with theme-aware text halos. Try alternate positions inside each
  area to avoid overlapping outlook labels and viewport edges.
- Draw CIG 1 with broken diagonal hatching, CIG 2 with continuous diagonals,
  and CIG 3 with crosshatching. Keep hatch spacing fixed in screen pixels,
  clip it to polygon boundaries and holes, and reuse the outlook geometry.
- Replace font-dependent storm-report symbols with shared geometric icons
  using contrasting outlines. Show spaced, outlined magnitude captions at
  closer zoom levels while retaining report details on hover.

#### Responsiveness and resource use

- Let large sounding-analysis batches use all CPUs available to the process,
  replacing the four-worker ceiling. Share one native pool across concurrent
  callers, respect Windows process affinity, and retain serial execution for
  small or nested batches with unchanged result ordering. Honour explicit
  lower worker limits and clamp requests to the available CPU capacity.
- Move batch missing-value cleanup into Rust's existing input copy and avoid
  unnecessary masked-array wrappers when preparing sounding columns, retaining
  actual masks and validation without modifying the source arrays.
- Reuse interpolated wind endpoints in the MMP calculation, reducing repeated
  shear work while preserving missing-data handling and the published formula.
  Use NumPy vector operations with memory proportional to the upper-layer
  endpoint count, avoiding a complete pairwise array.
- Coalesce camera synchronization so following panels do not repeatedly
  propagate unchanged camera updates or perform duplicate end-of-gesture work.
- Share reusable field conversions across panels and generate Sharp-mode
  colour images only when needed, reducing duplicate CPU work and allocations.
- Account for raw and rendered field buffers in the cache budget, protect
  visible frames, and reserve capacity for incoming frames before caching them.
- Prefetch visible-panel products concurrently for each upcoming forecast hour
  while keeping the prefetch window bounded.
- Limit map-pointer work to the latest event per animation frame. Sample
  model values from the existing in-memory frame without a request per hover
  or rebuilding map layers for cursor movement.
- Reuse observation and glyph data between map updates. Recompute visible
  station spacing after a settled camera change or new observation data.
- Separate reusable metric-control metadata from Qt widgets so backend and
  legacy interfaces share definitions without importing UI code for headless work.

### Fixed

- Import saved UWyo HTML through the current decoder, including CRLF files
  and pages containing multiple preformatted blocks. Enforce the decoded
  upload limit and remove failed imports from the session cache.
- Treat undefined storm motion as missing data before sounding widgets use it,
  preventing flat-wind WRF profiles from crashing the renderer.
- Retire tests of the old Qt picker's maps, overlay controls, menus, dialogs,
  and settings from every lane, including the serial release gate. Preserve
  shared Qt renderer/font tests, NetCDF runtime checks, scientific properties,
  import validation, and the new interface's regression suite. The serial gate
  still runs the complete remaining offline suite without parallel workers.
- Point the Windows WRF lane at the new sounding import bridge and the retained
  raw NetCDF extraction/runtime checks. Exercise edit/reset renders at HD and
  check UHD output once per workflow.

- Restore hover and click handling for live maps using interleaved MapLibre
  overlays, including forecast-point selection on map areas without a picked
  feature. Cancel pending pointer work when the map is left, moved, or disposed.
- Keep cursor values scoped to the hovered panel and prevent stale readouts
  from appearing over another panel or a hidden/unavailable model field.
- Give surface-observation hover details enough space to show their individual
  lines; place model-value readouts above the cursor to avoid covering them.
- Select a surface station's actual coordinates when its plotted label is
  clicked rather than using the label's screen offset as the sounding point.
- Rebuild surface-observation presentation when new reports arrive and
  prioritize available, recent reports during spacing selection.
- Keep multi-panel labels clear of the navigation rail and maintain separate
  product scales when the active panel or a sibling panel's parameter changes.
- Centre each four-panel colour scale vertically within its own panel using
  equal top and bottom insets, rather than inheriting space reserved for the
  full-window toolbar and timeline.
- Retain lossless sounding-image detail at zoom and account for display pixel
  density instead of stretching a small preview as the only available image.
- Recompute sounding diagnostics after profile edits using the existing engine;
  release temporary Qt render windows so repeated images do not accumulate roots.
- Correct RRFS and REFS availability checks to inspect both NOAA pressure-level
  and ground/surface inventories through the real retrieval route, distinguishing
  incomplete, unavailable, and unconfirmed results.
- Recognize configured model keys directly, pass fixed REFS member identity
  through retrieval, and apply the correct HRW member and forecast configuration.
- Serialize ecCodes message decoding around its shared definition parser to
  avoid unsafe concurrent access from multiple fields or browser sessions.
- Close provider responses when a probe exceeds its deadline or is cancelled.
- Correct the accelerated-profile MMP calculation to reuse the complete
  shear-pair calculation rather than upstream uninitialized shear cells.
- Normalize batch input sentinels before calculating derived quantities, so
  valid computed results are not mistaken for missing input values.

### Local compute validation — 2026-10-15

- Record the measurements, research sources, environment, and raw samples in
  the [compute optimization report](benchmarks/results/2026-10-15-compute-optimization.md).
  On the tested 12-logical-CPU Windows machine, increasing the native pool from
  four to twelve workers reduced the HRRR and observed-input batch times by
  36.4% and 39.5%, respectively.
- In a separate comparison with twelve workers already enabled, Rust input
  cleanup, Python array preparation, and MMP endpoint reuse reduced batch time
  by 22.9–39.9%, MMP calculation time by 85.9–96.3%, and complete
  convective-profile construction time by 11.9–21.8%. These percentages describe
  separate comparisons and must not be added together. Timings use copies of
  bundled soundings and exclude network downloads and image rendering.
- Pass 340 focused Python tests and 79 Rust tests covering backend equivalence,
  ordered parallel results, concurrent pool reuse, Windows CPU affinity,
  sentinel and mask handling, MMP equivalence, and sounding/ensemble integration.
  Also pass Ruff, Clippy, Rust formatting, and forced Rust backend selection;
  confirm that the local preview loads the rebuilt native extension.
- Packaged desktop execution and release CI remain unverified by this local
  compute pass. Additional CPU use can increase power consumption; changing
  process affinity after the shared pool is initialized requires a restart.

### Migration notes

- The new interface currently focuses on Overview, Model Viewer, Soundings,
  Logs, and Settings. Legacy Analysis, Compare, Ensemble, and Animation workflows
  are not exposed as equivalent workspaces in this interface; their legacy
  application and scientific APIs remain available.
- Map-field availability is product/provider-specific. A model selectable for
  a point sounding does not automatically supply gridded map fields.
- ERA5 requires the existing CDS configuration and dataset access. Provider
  checks report the cycle/hour checked and do not guarantee later availability.
- Open soundings and rendered images are backend-session data; restarting the
  backend clears those sessions. Preferences do not turn that cache into a
  persistent sounding archive.
- Desktop packaging, supported-platform runtime checks, GPU stress testing,
  and the protected release gates still need to pass before v3.0.0 is published.

## [v2.0.0 Legacy] - 2026-09-26

**Final legacy PySide6/Qt GUI release.** This release remains downloadable
after v3.0.0 is published. The tag is still `v2.0.0`; only its display label
changes to Legacy. Use the
[Windows ZIP](https://github.com/ShianMike/SHARPpy-Reimagined/releases/download/v2.0.0/SHARPpy-Reimagined-v2.0.0-windows-x64.zip)
or the
[portable executable](https://github.com/ShianMike/SHARPpy-Reimagined/releases/download/v2.0.0/SHARPpy-Reimagined-v2.0.0-windows-x64-portable.exe).
The original v2.0.0 changes follow.

### Added

- Text and spacing: Choose larger text or compact controls.
- Action search: Find commands with Ctrl+K.
- Searchable choices: Find names or aliases and save favorites with Ctrl+Space.
- Coordinate paste: Preview coordinates and correct ambiguous axis order.
- Recent destinations: Search history and recover missing files.
- Profile organization: Search, group, and sort loaded soundings.
- Pinned reference: Keep a stable comparison baseline.
- Closed profiles: Reopen retained data without retrieval.
- Interaction modes: Inspect safely or arm undoable edits.
- Linked readouts: Inspect one shared level across both plots.
- Edit feedback: See the original value, the proposed value, and the change while dragging.
- Original overlay: Show the unedited sounding as dashed reference curves with edited levels ringed.
- Edit history: List recorded changes and move to any point with Ctrl+Alt+H.
- Analysis focus: Expand analysis across the main window.
- Separate analysis: Move the same workspace into a second-monitor window.
- Workspace layouts: Save, restore, remove, or reset named arrangements.
- Analysis recovery: Explain missing inputs and open the right loader.
- Comparison slots: Choose stable panel profiles without shifting missing data.
- Difference axes: Read temperature and wind differences on separate labeled scales.
- Fixed ranges: Lock comparison axes so slots and valid times stay comparable.
- Comparison columns: Choose which diagnostics appear as columns, and their order.
- Comparison charts: Compare full Skew-T and hodograph charts drawn by the sounding renderer.
- Chart arrangement: Show each profile in its own chart or overlay them on one.
- Linked chart axes: Hold every comparison chart on one scale, or unlink them deliberately.
- Comparison chart export: Save comparison charts at a chosen image size.
- Ensemble thresholds: Remember units, precision, ranges, and values for every metric.
- Ensemble members: Filter, inspect, and retry exact member groups.
- Job feedback: Identify inputs, progress, cancellation, retained data, and outcomes.
- Threshold jobs: Cancel evaluation and retry only failed or unfinished members.
- Export jobs: Cancel GIF rendering, then retry the saved capture.
- Timeline jobs: Cancel diagnostics and retry only failed or unfinished times.
- Comparison jobs: Cancel diagnostics and retry only failed or unfinished rows.
- Ensemble jobs: Cancel summaries and retry only failed or unfinished members.
- Forecast acquisition: Cancel hour queues and retry saved unfinished downloads.
- Comparison acquisition: Cancel and retry saved unfinished soundings.
- Member acquisition: Recover saved downloads without replacing working profiles.
- Expanded sounding locator: Inspect geographic context without moving the selected sounding and export the same captured view as PNG.
- Sounding image preview: Choose exact pixel/aspect presets or custom dimensions, caption and frame theme without resizing the application; the saved PNG uses the preview snapshot.
- Animation export preview: Choose an inclusive frame range, duration, and explicit missing/time-gap policy; view an output frame and exact frame count before a GIF is written.
- Export discovery: Safe source/time filenames, bounded collision handling, complete-file recent history, and open/copy/folder actions for PNG/GIF outputs.
- Map figure export: Capture standalone, two/four-panel, box-field, and locator maps without refetching; preview and save exact chosen pixels with complete time, extent, layer, scale, selection, source, and attribution context.
- GUI diagnostics: Record application errors and unhandled Qt exceptions in a small rotating log whose folder can be opened from Help.

### Changed

- Release dependencies: Pin herbie-data 2026.9.1 and PyInstaller 6.22.3; use Ruff 0.16.8 for quality checks.
- Selection controls: Resize or hide controls without losing summaries and actions.
- Picker layout: Consolidate Sounding source, Selected station, and Runtime in that order; give Forecast, Field Panels, ERA5, and WRF focused setup cards so their maps keep more of the window.
- WRF setup: Stretch Paste coordinates and Center map evenly across the available control width.
- Station catalogue: Replace long station sentences with sortable ID, name, latitude, and longitude columns, a bounded search, in-rail availability, and a nearby Load sounding action; keep content clear of the resize handle.
- Field Panels: Put Load sounding in Field setup, compress repeated panel controls, and let the map grid use the freed bottom space.
- Field activity: Move each panel's loading status, Cancel/Retry actions, and displayed valid time from its footer into Field setup so the maps gain height.
- Forecast map details: Show source and scale information in the Field setup and Model rails; list shared field resolution and source once for matching comparison panels, while keeping each panel's color scale separate; remove duplicate time chips and extra legend prose from both map views.
- Forecast coverage guidance: Place the warning and Change point action together in the Model card, remove the duplicate point warning, and keep the map free of the page-wide alert.
- Forecast download status: Keep progress and recovery actions in a compact card below the map; expand Details for the exact request, outcome, and full failure reason without repeating the job panel.
- Station selection: Keep the missing-station warning and chooser inside the
  Selected station card, ahead of optional map-layer controls.
- Keyboard access: Navigate trends and inspect numeric values.
- Overlay visibility: Hide profiles without removing their data.
- Undo labels: Name the quantity a level edit changed instead of one generic label.
- Analysis sections: Group the analysis pages and reach any of them from one chooser.
- Analysis labels: Spell out Animation.
- Analysis workspace: Keep Trends, Compare, and Ensemble actions in short rows, collapse successful job details, and give Animation more room for its frame list and preview.
- Analysis layout: Give the pages consistent edge spacing and bounded, aligned fields and actions while charts, previews, and tables continue to use the available space.
- Version preparation: Align the Python package, Rust crate, and release-workflow tag default at v2.0.0.
- Hide controls: Reach it from the View menu instead of a button in every source.
- Selection context: Read it beside the top-bar clock instead of under the controls.
- Map zoom: Scroll at the cursor with proportional wheel and trackpad steps, clamped before degenerate or world-wrapping extents.
- Map views: Step back and forward through bounded previous/next history from the rail, View menu, Alt+Left/Right, or right-click.
- Map region search: Type a named region to jump the active map; every Region combo shares one searchable control.
- Map fit and centre: Return to the region or centre on the sounding point or station without moving the selection.
- Map projection: Keep the selected point and extent across flat/curved switches, with the drawn fallback named on the scale bar and for assistive text.
- Map gestures: Right-click for navigation without moving the point; middle/right-drag always pans and a pan never selects.
- Map shortcuts: Find every navigation action in the View menu and Ctrl+K palette; bare keys work with map focus only so text fields keep their input.
- Map tools: Choose Select, Inspect, or Draw box per map with cursors, hints, and V/I/B keys; the box tool and sticky box mode stay one state and Shift-drag draws in any tool.
- Map lock: Lock the sounding point so clicks cannot move it, with a ringed marker and readout note; inspect, pan, zoom, history, and box keep working.
- Map recent point: Return to the previous sounding point from the rail or U without touching view history.
- Map inspection: Hover to read the numeric field without moving anything; click to pin a card that survives hover and pan, cleared by Escape or unpin.
- Map sampled point: Read requested and sampled coordinates with distance and grid context; copy coordinates or the value with units; save the sampled point as a named location.
- Map field values: Sample the depicted field's own numeric grid in display units with run/valid provenance; imagery-only and outside-domain states name their limitation instead of a colour-derived number.
- Map layers: Keep switches and status in compact rows with only one layer's Edit
  settings open at a time. Put the preset above evenly sized Apply, Hide all, and
  Restore actions; use the same card for a distinct status/order ledger whose rows
  separate visibility, opacity, actual time, and failure details with Retry.
- Forecast map location: Place it below Map layers in the rail; keep its navigation
  and point controls available without crowding the layer choices.
- Map layer presets: Apply a named compatible set at readable opacities; opacities persist per drag and across relaunch.
- Map layer order: See which colour field covers which, on the list and the legend, with the mitigation stated.
- Map layer scope: Tell main-map layers from sounding-locator inset layers at a glance; storm reports stay gated on the outlook that anticipated them.
- Active layer list: Keep the always-drawn geography row compact so one housekeeping row cannot set the width of every control rail.
- Map time: Distinguish requested and displayed valid time, run/lead, observation time, retrieval time, and mixed-age layers in maps and exports.
- Map frame coverage: Scrub or play the shared ready/loading/missing/failed timeline without creating a second acquisition clock.
- Map history: Pin time-addressed historical frames, retain prior labelled data while refreshing, and suspend latest-only radar until Live mode is selected.
- Map legend placement: Keep the key stable while the pointer moves, avoid the
  selected point and inspection card, or pin it to a corner; collapse it to one
  line on small windows.
- Map legend identity: Keep product, units, and scale readable when compacted; wrapped categories, banded-vs-categorical tags, and no repeated titles.
- Map color scale: Lock one stated range for comparisons across panels and times, with changes labelled and out-of-range ticks dropped.
- Map hover link: See the hovered value marked on the color bar with its native grid resolution beside the rendered smoothness.
- Station labels: Progress from protected markers to station IDs and local names while selected, hovered, and pinned labels remain visible.
- Overlapping markers: Choose any coincident station, report, observation, or loaded profile instead of receiving only the topmost point.
- Storm reports: Filter tornado, hail, wind, or significant reports over ±1/3/6/12-hour event windows with source time, units, report source, and supplied office preserved. Keep hazard symbols small and fixed in screen pixels; show only a few compact values at close zoom while clicks retain full details.
- Surface observations: Distinguish calm, missing speed, missing direction, stale, checked-no-observation, query-failed, and not-queried coverage.
- Loaded profile map: Show every open geolocated profile with observed, model/reanalysis, or imported shapes, a marker key, valid time, and synchronized focus.
- Field crosshair: Hover one field panel to read the same location in every panel, each with its own value, units, valid time, and unavailable state.
- Crosshair painting: Draw cursor guides in a lightweight overlay and reuse the unchanged map frame so pointer movement does not redraw four full panels.
- Field selection: Search every field by name, abbreviation, or alias; category switches return to the last product used in that group; swap or reorder panels without repacking slots.
- Field maximise: Fill the grid with one panel while hidden panels keep their fields without fetching; restore returns the same comparison, extent, and locks.
- Field presets: Apply named storm, tornado, hail, wind, or surface combinations; loading panels keep their slot with the field plus the pinned run/hour.
- Field sessions: Restore count, products, preset, and per-category memory without replaying fetched frames.
- Sounding locator: Choose Follow main map or a pinned Local, Regional, selected-area, or custom extent, with requested/sampled points, scale, attribution, and actual overlay provenance kept consistent across inset, inspection, session, and export.
- Map responsiveness: Reuse numeric hover grids without a full-frame cast, bound and share expensive reprojection maps, coalesce identical panel field work, and cap superseded field workers while keeping only the latest request eligible to publish.
- Map pan and zoom performance: Reuse cached basemap and imagery during gesture previews, then render the settled view; avoid rebuilding labels and boundaries on cursor-only updates.
- Python source layout: Split large production modules into focused analysis, maps, models, providers, state, rendering, and UI packages; retain established import paths through compatibility modules.
- Field recovery: Keep the prior run/valid-labelled image through refresh, offline, no-data, failure, and cancellation; distinguish every condition from outside-domain and provide panel-local Cancel/Retry actions without disturbing sibling fields or map context.
- Collapsed summaries: Read a collapsed card's summary on its header tooltip as well as its summary line.
- Timeline playback: Choose a speed, loop part of a run, and jump to an exact valid time.
- Timeline coverage: See every hour you asked for, and what happened to each one.
- Trend tracks: Stack several diagnostics, each with its own units and scale.
- Trend ranges: Fix the value ranges so successive updates stay comparable.
- Local time: Read the local equivalent beside UTC, with zone, offset, and daylight saving.
- Newer runs: Be told when a newer run publishes, and load it only when you choose.
- Ensemble coverage: Reconcile requested, loaded, usable, qualifying, and excluded counts.
- Threshold controls: Fit stacked fields and actions in narrow enlarged-text panels.
- Acquisition scope: Read exact cycles and members in scrolling controls.

### Removed

- Analysis workspace: Remove the Scenarios, Verification, Observed winds, Case replay, and Notes pages, their dedicated implementations, and their saved workspace state. Older tab selections restore to a remaining page.
- Report export: Removed the HTML/PDF generator, Report page, saved report state,
  report-specific tests and validation, and its future roadmap work. Fixed-scale
  GIF export remains available on the Animation page.

### Fixed

- Storm report loading: Keep request failures distinct from quiet report windows, and filter fetched hazards locally so an unreliable provider-side type filter cannot hide available reports.
- Map time clutter: Show the live UTC clock once, combine identical run and
  valid times, omit repeated same-day dates from observation/retrieval details,
  and reserve legend match prose for offsets and warnings instead of repeating
  exact coverage dates.
- Station-map zoom: Spread town names across the whole viewport instead of
  exhausting the label cap along the top and bottom edges, and index only the
  visible place cells so zooming and hovering no longer rescan the full Census
  catalogue.
- Map label overlap: Reserve complete town and protected-station text bounds,
  rather than only their anchor points, before placing another label; separate
  clustered selected, hovered, and pinned station names with short leader lines.
- Map legend hover: Keep a selected bottom-right overlay key fixed on pointer
  movement, migrate the old overlapping top-left preference, and draw a quiet
  backing card so map lines and labels cannot run through its text.
- Map color bars: Fit tick labels to the available bar width across field palettes so ranges remain readable without overlapping labels.
- Enlarged map text: Measure legend and header rows from the active font,
  collapse keys that would consume the map, keep coordinate, time, and
  inspection cards apart, and remove the stray horizontal job scrollbar below
  Load sounding.
- Controls guide: Name Inspect/Edit and their shortcuts before describing any
  mutation gesture, so Help no longer implies that a drag edits in safe Inspect
  mode.
- Ordinary soundings: Keep unnamed upstream profiles out of ensemble accounting.
- Layout fixes: Keep controls readable at large text sizes and in small windows.
- Hidden map layers: Restore the scale bar and label layout on the first layer-free frame instead of reusing the previous legend box for one paint.
- Missing winds: Exclude missing measurements from sounding calculations.
- Load checks: Stop loads with missing forecast times or future ERA5 dates.
- Polar points: Preserve selected latitudes at the poles.
- Reference identity: Keep the same baseline after profile removal.
- Resized edits: Grab the temperature curve at the level it appears after a resize.
- Restored wind edits: Keep comparing wind after an undo or redo.
- Analysis width: Stop the analysis tab row from holding its dock open at full width.
- Layout action: Keep its title-bar label readable at large text sizes.
- Chart slot labels: Shorten long slot titles and legends instead of cutting them off or overlapping.
- Chart height: Keep comparison charts readable when interface text is enlarged.
- Empty comparison slots: Collapse them to their explanation instead of reserving a chart's height.
- Off-screen windows: Recover floating analysis after monitor or scale changes.
- Mixed-unit scales: Stop a large wind difference from flattening a temperature difference.
- Comparison labels: Thin out height ticks and elide slot titles instead of clipping them.
- Comparison axes: Keep enlarged labels apart and traces inside their plot.
- Empty differences: State why two profiles produced no comparable levels.
- Ensemble refresh: Clear threshold results when the source ensemble changes.
- Threshold tables: Keep result rows visible at enlarged text sizes.
- Member retries: Fill missing valid-time profiles without overwriting working data.
- Threshold cancel races: Ignore complete results queued before cancellation.
- Observed cancel races: Ignore reports queued after cancellation is requested.
- Reanalysis cancel races: Ignore ERA5 and WRF reports queued after cancellation.
- Box cancel races: Ignore box results queued after cancellation is requested.
- Cache search and sorting: Find cached hours by model, run, member, or scope, and sort sizes, hours, and dates by value.
- Location sorting: Sort saved locations by name or true coordinate value.
- Cache cleanup previews: State entry size and total count with bytes before deleting.
- Cache storage summary: Show total cached hours with bytes and per-entry reuse detail.
- Batch cache delete: Remove every highlighted entry after one count-with-bytes check.
- Session save state: Show unsaved changes, save path, and save time in the viewer.
- Location favorites: Star frequently used points and filter to favorites only.
- Location groups: Organize, search, filter, sort, import, and export named points without losing legacy files.
- Recovery snapshots: Keep bounded automatic workspace copies under rendered_soundings/recovery and restore one only after an explicit intelligible summary.
- Map navigation click contract: End a pan over a station or point without selecting it; open the context menu only on a genuine right-click.
- Map hovers: Name the pan, zoom, history, and context-menu gestures on the map and marker tooltips.
- Map tool/inspect states: Keep sticky box mode and the Draw-box tool in agreement when toggled from either side; keep rail tool and history buttons refreshing together on one repaint hook; keep panel maps flat while still answering tool choices.
- Map layer states: Paint vector overlays in a determined order (surface, reports, outlook); re-wrap attached frames when a remembered opacity is applied; keep per-half satellite/surface session slots beside the legacy context slot.

## [1.3.0] - 2026-09-15

### Added

- **Saved sounding-sensitivity scenarios.** The Analysis Workspace can now
  create, rename, duplicate, reset, save, reopen, and export named hypothetical
  scenarios from an immutable baseline. Perturbations cover surface temperature
  and dewpoint, moisture-layer depth, localized cap-temperature changes, and
  explicit storm motion. Baseline deltas and bounded, cancellable temperature /
  dewpoint grids reuse the existing calculation backend and retain completed
  cells when cancelled.

- **Fixed-scale animation exports.** The *Animation* workspace provides
  forecast-timeline and exact-valid-time run-to-run GIFs with frame selection,
  fixed scales, playback speed, progress, cancellation, visible timestamps, and
  explicit missing-frame cards.

- **Forecast verification and observed-wind workflows.** *Verify* strictly pairs
  forecasts and observations by station/location, valid time, initialization,
  lead, terrain, coverage, and as-of availability; it reports conservative
  vertical temperature, dewpoint, and wind errors plus supported aggregate bias
  and error summaries. *Observed Winds* imports or retrieves wind-only NEXRAD
  product-48 VAD/VWP profiles, steps through observation times, overlays model
  hodographs, exposes quality and vertical coverage, and computes only
  coverage-supported shear or explicitly sourced storm-relative diagnostics.

- **Ensemble threshold exploration and synchronized visual comparison.** Single
  and joint ingredient conditions are evaluated member by member over their
  common valid subset, with qualifying/nonqualifying soundings and separate
  numerator, usable-member denominator, and requested-member coverage. Compare
  now offers synchronized two- and four-panel soundings, shared cursor heights
  and axes, visible T/Td/U/V gaps, selectable references, and session-restored
  layouts.

- **Historical replay and portable case packages.** The *Replay* workspace groups
  soundings, analyses, notes, observed winds, and archived context under an exact
  replay clock with pause, step, playback, and optional availability-time
  training mode. Data-only `.sharpmod-case` packages carry a versioned manifest,
  provenance, SHA-256 integrity metadata, explicit missing assets, bounded
  cancellable downloads, and no extracted or executable payloads.

- **Optional time-matched environmental map context.** Station and forecast maps
  can display georeferenced NOAA GOES visible or infrared imagery and nearby NWS
  surface dewpoint/wind observations. The overlays disclose actual selected
  timestamps, resolution, coverage, freshness, units, source attribution, and
  decluttering, remain optional when providers fail, and can travel into
  portable cases.

- **Synchronized HRRR field panels.** A new *Field Panels* source shows two or
  four maps side by side, each choosing a field by group and name, sharing one
  view: panning or zooming any panel moves them all. Its own date, cycle, and
  forecast-hour controls set the run every panel draws, clicking any panel places
  the sounding point on all of them, and *Get sounding here* extracts that point
  through the existing model path. The outlook, storm-report, radar, satellite,
  and surface-observation overlays are available here too, drawn on every panel
  from one request so the panels differ only by field. The panel count and every
  panel's field are remembered between sessions, including fields chosen for
  panels a two-panel layout hides.

### Changed

- **The picker gives the map more room.** *Load From* is now a compact dropdown
  in the top menu bar beside File, Locations, View, and Help. Source-specific
  controls use consistently styled, icon-bearing collapsible rail sections in
  place of the permanent source navigation and traditional stacked dropdowns.

- **Redesigned the picker's top bar and control sidebar.** *Load From* matches
  the menus beside it, the bar is shorter, and sidebar cards group their controls
  under clearer headings with consistent spacing.

- **Every control sidebar presents its cards in the same order.** What is being
  looked at comes first, then its run, then the map overlays, then region and
  point — which arrive collapsed, since both are set once and the point is usually
  chosen by clicking the map. The three sidebars previously carried overlapping
  cards in three different orders.

- **Run and forecast times explain themselves.** Dates show the weekday, the
  cycle list marks the freshest run, and each forecast hour carries its valid time.

- **The mouse wheel no longer changes a control's value.** Scrolling over a model,
  region, cycle, forecast hour, or coordinate scrolls the panel instead.

- **Every dropdown now opens like the menus in the top bar.** Popups drop from the
  bottom of their field instead of covering it, and carry the menus' rows and
  corners. Their height is bounded at both ends, so a long list — the 209-entry
  forecast hours among them — scrolls rather than running past the bottom of the
  screen, and a one-entry list is still a comfortable target.

- **Surface observation plots read like a station model.** Each plot now shows
  temperature over dewpoint in the conventional warm/cool colours, and the
  reported gust reaches the hover description.

- **Ensemble and comparison provenance is explicit.** Ensemble acquisition now
  retains requested, loaded, failed, cancelled, and per-diagnostic usable-member
  counts through retry, session restore, and CSV export; retry fetches only
  unavailable members and useful single-member results remain inspectable.
  Comparisons now disclose requested/selected coordinates, grid spacing,
  terrain, run/lead, parcel and storm-motion conventions, profile edits, and
  intentional spatial differences without substituting a nearby valid time.

- **All new persistence and export actions follow the existing application-local
  folder contract.** Scenario, verification, observed-wind, ensemble,
  comparison, animation, and case dialogs default to
  `rendered_soundings`; temporary files remain managed separately, explicit
  one-off destinations do not change the next default, and write failures name
  the actual destination.

### Fixed

- **Storm-report markers on the forecast-point map can be inspected without
  moving the sounding point.** Marker hit-testing now takes priority over point
  selection and shows the report description, while clicks outside a marker
  retain the normal sounding-location behavior.

- **Box sounding mode no longer needs a second toggle cycle to exit.** Completing,
  cancelling, or failing a box request—and pressing Escape before or after a
  rectangle is drawn—now disarms both the map gesture and its toolbar toggle.

## [1.2.0] - 2026-09-12

This release turns the sounding viewer into a broader analysis workspace while
making the release path faster and more exact. Forecast trends, aligned model
comparisons, ensemble distributions, locator overlays, storm reports, and
portable session state now work together; exports share one predictable home,
and the Python and Rust compute paths reuse substantially more work.

### Added

- **One analysis workspace for trends, exact-time comparisons, ensembles, and
  notes.** Open it from *View → Analysis Workspace* (`Ctrl+Shift+A`). Forecast
  timelines plot one parameter for every loaded sounding on shared axes, with
  explicit missing-hour gaps, and let a point activate that valid time in the
  sounding it belongs to; the plotted series export to CSV.
  Multi-sounding views compare MLCAPE, MLCIN, 0–6 km shear, 0–1 km SRH, and
  effective-layer STP against a selectable reference only when valid times
  align exactly, including value deltas and CSV export. Ensemble views report
  the number of available members, p10/median/p90 parameter distributions, and
  pressure-level temperature/dewpoint p10–p90 envelopes. The thermodynamic
  envelope uses a fixed -50 to +50 °C axis with a visible zero guide so one
  warm or cold member cannot tilt the visual scale.

- **Aligned model, run, and ensemble acquisition from the forecast picker.**
  *Workspace…* plans several models, successive runs, or all published members
  at one point and valid time, fetches them through the bounded persistent
  cache, and opens the corresponding Compare or Ensemble tab. Partial failures
  remain visible instead of discarding successful soundings.

- **Complete workspace state in portable analysis sessions.** Version 2 adds
  analysis notes and selected tab/metric/reference, visible panel, fit or exact
  zoom, picker map extent, all loaded times and overlays, and lightweight
  locator-overlay provenance that can be refetched without embedding raster or
  polygon payloads. Version 1 sessions still migrate on read.

- **Choose what the sounding's locator inset shows.** `sharpmod-render
  --locator-overlay` takes `risk[:hazard]`, `hrrr[:product]`, `radar-site`,
  `radar-mosaic`, or a comma-separated combination, and the picker offers the
  same choice in *Map overlays* on both map tabs. The rules live in one module,
  `sharpmod.locator_overlay`, so the command line and the interface cannot
  disagree about them:

  - A risk area and a model field coexist; radar replaces both, because two
    reflectivity ramps are not twice the information and radar over a risk area
    buries it.
  - Radar is offered only within an hour of the sounding's valid time. There is
    no archive behind those frames.
  - The nearest WSR-88D is preferred at 0.38 km/px against the mosaic's 1.51,
    but an extent wider than one antenna's box falls back to the mosaic.

  The risk area also carries its own hazard choice, beside the switch that turns
  it on. It defaults to *Match the map*, which follows whichever outlook the
  picker map is showing, so the inset stays context for the map the sounding came
  from without being told twice. Naming a hazard there instead pins the inset to
  it, and outranks the map — the same precedence `--locator-overlay risk:torn`
  already had, which the control previously had no way to express.

  Selecting nothing is the default and reaches for no network. The selection now
  gates what the sounding window fetches; the gridded field and the outlook were
  previously requested unconditionally. Only the *choice* persists between
  sessions, never whether it was switched on.

- **Storm reports overlay.** Tornado, wind and hail reports draw as ranked
  markers on the picker map (*Map overlays → Show storm reports*, both tabs) and
  on the sounding's inset. Clicking one gives the location, time, magnitude,
  source, remark and issuing office; where markers overlap the tornado stays on
  top and is what a click reports. The switch requires the convective outlook on
  the same map and turns itself off if the outlook does — reports with no risk
  areas behind them cannot answer whether the forecast verified.

  The map request is narrowed to the visible extent and re-asked once panning
  settles, debounced so scrubbing a date is one fetch, with late results
  discarded. An empty result and a failed feed each say so, since a blank map
  otherwise reads as a day on which nothing happened.

  Source is NWS Local Storm Reports via the Iowa Environmental Mesonet query
  service, not SPC's own file — that concatenates three CSV tables with the
  hazard implied by the header block, carries bare `HHMM` times over a 12Z day,
  reports hail in hundredths of an inch, and cannot be filtered. Reports reach
  back to at least 2015, so archived soundings get them; the outlook beside them
  only archives to 2020.

  Two service quirks are pinned by measurement. `type=` answers 200 OK with zero
  rows for every code, including ones present in the response's own `TYPECODE`
  column, so hazards are selected from the response instead; the bounding box
  does work, narrowing 190 reports to the 115 genuinely inside. And `sts` is
  accepted only with a trailing `Z`, so past windows use the numeric date
  fields. Responses are cached in memory and on disk like model fields, and live
  windows are never stored.

- **Click a coloured area on the picker map to identify it.** A wash of colour
  is not self-describing: a probability band reads `5%` without naming its
  hazard, and two products put the same red in the same place. A click now names
  the product, the category at that point, and the category's own description.
  The graded band is reported before the hatched qualifier drawn over it, so
  answering with the hatch alone cannot discard the probability underneath.
  Describing runs after station and radar-site hit-testing, so it never costs a
  selection, and a hidden overlay is never described.

### Fixed

- Official Windows freezes now resolve native dependencies from a hermetic
  Python/Windows DLL search path. Unrelated tools on the build host can no
  longer inject a same-named ICU or C-runtime library that lets PyInstaller
  finish but makes the packaged GUI fail while importing `PySide6.QtCore`.

- **Exports now have one predictable application-local home.** Every image,
  sounding-text, CSV, GeoJSON, saved-location, and analysis-session save dialog
  starts in the existing `rendered_soundings` directory beside the source
  project or installed application; the upstream save actions and **Open Export
  Folder** use the same path. Stale Desktop or other user-folder settings are
  ignored and removed, one-off destinations are not remembered, and launches
  from another working directory still resolve the application location. The
  directory is created when needed, while creation or write failures report the
  actual path instead of silently falling back to a user folder. The
  `sharpmod-render`, extractor sounding pairs, and extractor `--render`
  defaults follow the same rule and still honor an explicit output path.

- **The sounding's locator inset drew the categorical outlook whichever hazard
  was selected.** Opening a sounding while looking at the tornado, wind, or hail
  probability — for Day 1 or Day 2, where SPC issues them — silently reverted the
  inset to the categorical risk. The selected hazard was resolved and then
  dropped: it was only read on a code path the interface never takes, because a
  picker offering a locator selection always states one, and the reconciliation
  meant to merge the two was unreachable. The hazard now travels with the
  selection from every entry point — sounding window, model comparison, reopened
  session, and `sharpmod-render`.

  A hazard SPC does not publish for the sounding's own outlook day still falls
  back to the categorical outlook rather than leaving the inset empty. That is
  asked as a general question of the outlook archive rather than encoded as a
  rule here, since which product covers which day is not fixed: the hazard
  probabilities stop after Day 2, the combined total-severe probability is Day 3
  only, and nothing is published beyond Day 3 or before 2020.

- **A forecast hour streamed after an edit no longer disappears on undo.**
  Timeline insertion now preserves modification and interpolation state by
  valid time, while history snapshots merge later additive hours before
  undo/redo. The live collection object and selected valid time are retained,
  so toolbar callbacks do not point at an obsolete pre-undo collection.

- **Closing the picker no longer force-terminates Qt workers.** Cooperative
  workers receive bounded cancellation and can finish under a retained owner;
  long multi-hour/model/box batches run behind a killable child-process
  boundary. Cancellation reaps that child promptly, while validated manifests
  and cache hits remain resumable.

- **The HRRR domain was outlined as a box, so the outline and the data were
  never the same shape.** On the flat map the model field drew as a curved fan
  inside a straight dashed rectangle; switch to the curved map and the field
  straightened while the rectangle bowed. The two swapping places between
  projections reads as though the projections themselves were swapped.

  They were not. Both renders were correct, and measurement says so: the field
  raster tracks the vector path that draws the coastlines and graticule to
  within 0.4 px in either projection. HRRR runs on a Lambert conformal grid,
  which is a rectangle in *its own* projection plane, so its geographic boundary
  genuinely is a fan on a flat map and genuinely does straighten on a conic one.
  The outline was the part that was wrong: it traced `(-130, -60, 20, 55)`, a
  hand-rounded longitude/latitude box that is not the grid and did not even
  agree with the field's own coverage bounds.

  HRRR now publishes its real perimeter, walked around the grid edge in Lambert
  metres and converted back, so the dashed line follows the data to within 2 px
  in both projections. The envelope is measured off that same perimeter rather
  than rounded — `(-134.10, -60.92, 21.14, 52.62)`, which differs from the old
  box by 4.1 degrees of longitude at the west edge and 2.4 of latitude at the
  north — and a point is now accepted or refused on the grid itself. That
  matters beyond drawing: the southern boundary reaches 24.36N over Kansas and
  only 21.14N at its own corners, so a box either claims ground the model does
  not carry or, tightened to stop that, refuses ground it does.

  The transform is a new pure-Python module rather than a call into pyproj,
  because the picker's import path is kept free of NumPy so the interface opens
  promptly. It is checked against pyproj at the grid corners to 1e-13 degrees,
  and its south-west corner reproduces the `21.138123N 237.280472E` that HRRR's
  own GRIB header publishes as its first grid point. The other CONUS models
  still fall back to the shared box; each runs on a different grid and needs its
  own.

- **The scrollbar handle sat on the content it was scrolling.** It filled the
  whole 12 px column a control rail reserves, butting against the card border
  beside it. The handle is now inset inside that reservation, so it gains a
  gutter without the content losing a pixel. Padding on the bar is the only
  spelling Qt applies — a margin or a transparent border on the handle both
  leave it at full width — so the regression test measures the rect the style
  paints rather than checking the declaration is present. The bar's width also
  interpolates `SCROLLBAR_W` directly instead of a token that happened to match
  it, and the handle's minimum length is declared per orientation rather than
  putting a 24 px floor across each bar's short axis.

- **Map overlays and coastlines were soft on any scaled display.** The gridded
  field, radar frame and basemap linework were rasterised in *logical* pixels
  and then stretched onto a backing store larger by the device pixel ratio; on a
  1.5x display a 1200x800 map drew its overlays at 1200x800 and enlarged them to
  1800x1200. Buffers now match the screen's real pixels and rebuild on a move to
  a different density.

  The same arithmetic inverted the rule that keeps published data cells crisp.
  It compared a logical destination against a source measured in image pixels,
  understating the destination by exactly the device pixel ratio, so it smoothed
  imagery it was in fact enlarging — inventing intermediate categories along
  every class boundary of a banded scale.

- **A dewpoint above the temperature no longer refuses the sounding.** The
  portable `.npz` loader and the Open-Meteo, ECCC GeoMet, ERA5 and model
  extraction paths all raised on it. It is a real reading, usually meaning
  contamination and turning up most often near the tropopause, so refusing the
  profile hid the problem instead of showing it. It now travels in the
  quality-control issue list and the sounding renders. Physically impossible
  data is still refused: a pressure column that does not decrease, or a negative
  wind speed, is unusable rather than contaminated.

- **The property lane ignored the grouping its own tests asked for.** Files
  sharing process-global Qt state are marked to stay on one worker, and three
  carry property tests, but the lane distributed individual tests — honouring
  neither the marker nor file cohesion. It now groups as intended, ungrouped
  tests still spread, and a contract test refuses any parallel lane that would
  scatter tests marked to stay together.

- **The release gate's timing budget could never fail.** The serial pass was
  allowed 4200 s in a job destroyed at 45 minutes, and its stated baseline of
  3000 s already exceeded that. Because the runner tears the step down no timing
  report is written either, so an overrun was indistinguishable from an
  infrastructure failure. The budget now fits inside the job with room for
  setup, and a contract test asserts every lane's budget can still fail before
  its job is killed.

### Changed

- **Sounding calculations, repeated GRIB points, and complete-profile analysis
  now reuse the work they actually share.** Parcel integration has distinct
  CAPE/CIN-only, diagnostics-only, and traced modes; kinematics prepares each
  interpolation series once; and the API-7 native boundary returns contiguous
  trace buffers with offsets while preserving the public tuple contract. One
  owned profile snapshot now feeds parcel and DCAPE preparation instead of
  being copied repeatedly.

  Direct GRIB decoding keeps an eight-entry, file-identity-invalidated message
  inventory and opens each selected message once for a native multipoint read.
  Atomic same-size replacements invalidate the cache, duplicate requests and
  mixed grids retain their order and semantics, model-cache leases are
  unchanged, and ecCodes remains serialized.

  Box fast-tier and built-in ensemble analysis now use a stable-order complete
  sounding batch. It stays serial below eight profiles, otherwise defaults to a
  process-wide Rayon pool capped at four available CPUs, and stays serial when
  nested in Rayon. Simultaneous default GUI callers share the same pool instead
  of multiplying its thread bound. Release measurements support that cutoff;
  the dated backend
  optimization report records the raw improvements, regressions, environment,
  and reproducible commands. Thin LTO and the release profile are unchanged.

- **The workspace's parameter trends plot every loaded sounding at once, on one
  graph.** The tab used to carry a sounding picker and draw one model at a time,
  so comparing runs meant switching between them and remembering the previous
  shape. It now draws one line per sounding on shared axes, with a colour per
  sounding named in a legend, so the disagreement between runs over the same
  hours is a single read. The sounding picker is gone, since the chart no longer
  shows a subset.

  Points carry the sounding they came from: hovering names it, and activating one
  opens that valid time in *its* sounding rather than in whichever was selected.
  A missing hour is marked in the colour of the series that is missing it. CSV
  export gains a leading `sounding` column when more than one is plotted, and
  keeps the previous columns when there is only one. The session records which
  sounding was last opened from the chart instead of which one was being filtered
  to.

- Renderer monkeypatches now have explicit panel ownership and a checked,
  ordered registry; the largest hodograph, winter, and fire implementations
  live in focused modules. Forecast timeline, comparison, locator, shutdown,
  and isolated-batch orchestration likewise live outside the picker window.
  Installer failures name the patch that failed instead of being swallowed.

- Analysis work uses a bounded shared worker pool and tiered metric cache, NPZ
  decoding leaves unrequested arrays lazy, and test lanes retain file/group
  cache locality. On the verified Windows environment the deterministic lane
  finishes in 66.4 s and full 100-example property coverage in 99.8 s; timing
  budgets remain enforced in CI.

- **The heavy test lanes now build the accelerated backend that ships.** Hosted
  runners tested only the pure-Python fallback, roughly 6.7x slower on the
  parcel and kinematics kernels, which made the complete serial pass 35 minutes
  of a 45-minute run. The deterministic, property and serial lanes install the
  Rust extension; the compatibility matrix stays on the fallback so that path
  keeps whole-suite coverage on Python 3.11 and 3.12, and the property contract
  runs once per backend. Worth noting: the backend-equivalence checks skip
  themselves when the extension is absent, so until now they had never run on a
  hosted runner at all.

- **The Windows release build no longer queues behind the test matrix.** It took
  8m34s while waiting on a 35-minute gate it does not depend on. Publishing
  still requires every lane to pass, so nothing unverified ships; the only cost
  is a discarded build when a test run fails.

- **The overlay-control tests spent 67 of their 73 seconds asleep.** They waited
  out the real debounce windows 102 times over. The controllers are driven
  directly under test, so the window is shortened there and the waits are
  expressed against it: 18 s, with the coalescing behaviour still proven.

## [1.1.0] - 2026-09-06

This cycle is about the step *before* the sounding. Previous releases sharpened
the Skew-T; this one builds the mesoanalysis around it, so you can read the
environment on the map, decide where the story is, and only then pull a profile.
Gridded HRRR fields, single-site radar, and whole-area sampling all serve that,
and the maps were rebuilt to carry them.

### Added

- **Mesoanalysis fields on the picker maps (HRRR).** *Map overlays → Show HRRR
  model field* paints any of 23 HRRR products across the map at the model's native
  3 km. The list is ordered the way a forecaster works down the scales:

  - **Pattern** — geopotential height and wind at 200, 300, 500, 700, and 850 mb
  - **Surface** — 2 m temperature and 2 m dewpoint
  - **Convection** — composite reflectivity, run-maximum 0–3 km updraft helicity
  - **Instability** — SB/ML/MU CAPE, ML CIN, 0–3 km and 700–500 mb lapse rates
  - **Kinematics** — 0–1 and 0–6 km bulk shear, 0–1 and 0–3 km storm-relative
    helicity
  - **Composites** — 0–1 and 0–3 km energy helicity index, supercell composite,
    significant tornado parameter

  One field shows at a time, so a second colour ramp never stacks over the first.
  The SPC convective outlook and the radar frame keep their own layers, so a risk
  area, an echo, and a field can be read together — with the field drawn *beneath*
  radar, because the field is the airmass and the echo is the storm sitting inside
  it, and a storm is far too small to survive being washed over by a
  continent-wide ramp. A colour bar comes with the field: a continuous quantity
  cannot be read off a row of categorical swatches.

  **Two things to know before you trust a number.** SCP and STP as SPC publishes
  them are built from *effective inflow layer* ingredients, which gridded 2-D
  output cannot supply — these use the fixed-layer forms HRRR's own fields
  support, and each says so in the panel and in its tooltip rather than leaving
  the difference unstated. And the updraft helicity is the **maximum over the
  forecast hour**, not a snapshot, which is why a track shows as a swath.

  Every product resolves to records HRRR actually publishes, checked against a
  live inventory, and only the records a product needs are transferred —
  composite reflectivity is 257 KiB out of a 135 MiB file. A field costs 0.3–4.8 s
  to fetch and about 0.2 s to draw, and panning with a field and radar attached
  runs 8.5 ms a frame.

- **The field you were reading follows the sounding.** Open a profile while a
  gridded product is on the picker map and that same field is now drawn under the
  locator thumbnail in the sounding window, cropped to the ground around the
  point. The inset previously showed county and state outlines only, so the
  environment you had just been looking at on the map vanished the moment you
  asked for the sounding it belonged to — and reading a supercell composite maximum
  and then a profile from inside it is one act, not two.

  It is   the *same* image, not a second request: the picker already fetched it to
  draw the map, so the sounding window is handed the frame that is in memory
  rather than spending another GRIB subset. The field is matched to the hour the
  profile depicts and withheld otherwise, because a field an hour away is a
  different forecast; and it is drawn beneath the risk areas and the boundary
  lines for the same reason it is on the map — the field is the airmass, the
  outlook is a judgement about it, and the geography has to stay readable through
  both.

  **The thumbnail says which field it is showing.** A chip in the lower-right
  corner names the product: `STP`, `0-3 km SRH`, `500 mb Wind`, `700-500 LR`. It
  needs one, because without it the inset is a wash of colour — a significant
  tornado parameter and a CAPE field are the same reds in the same places, and the
  picker's colour bar and legend are in a different window. The lower-*left* corner
  keeps the outlook category chip, so a risk area and a field can be named at the
  same time. Long names shorten rather than run over their neighbour, and each
  product's chip is spelled the way a forecaster writes it rather than the way the
  catalogue keys it — the height-and-wind products name the *wind*, since the wind
  is what the colours are and the height is contour lines.

- **You can choose which radar you are looking at.** The single-site scope grew
  an antenna list. It still defaults to the one nearest the map centre, which
  answers *what is happening where I am looking*, but that is not the only
  question: interrogating a storm means watching one radar, by name, and staying
  on it. Picking `KTLX` now gets KTLX whether or not a closer antenna exists and
  whether or not the map has been panned away from it.

  **Every antenna is on the map.** While a single site is showing, all 155
  WSR-88Ds are drawn as markers you can click — the same way you pick a sounding
  station — because pointing at the radar you want is a more direct answer than
  finding its identifier in a list. They are cyan diamonds rather than the
  stations' red circles, since on the station map both networks draw at once and
  one shape in one colour would read as one network. Identifiers appear as the
  view closes in, and the hovered and chosen antennas are always named. The
  markers come and go with the overlay: they are cleared for the national mosaic
  and whenever radar is switched off, so they never outlive the reason to show
  them.

  Where a radar shares a mast with a sounding site — Norman with KTLX, Dodge City
  with KDDC — the two markers land within a few pixels of each other, so a click
  resolves to whichever is *nearer* the cursor. Giving the radar an unconditional
  claim would have made those stations unselectable for as long as the layer was
  showing, and on the forecast-model map it would have moved the profile location
  at the same time as retargeting the radar: two answers to one gesture.

  The list itself is type-to-find, because four letters is how a radar is
  addressed and 155 identifiers is too many to scan. Each carries its antenna's
  coordinates, since the catalogue has no place names to sort by. A named radar is
  also filtered to the products it actually publishes — offering velocity from a
  site that does not carry it would fail with nothing the reader could act on —
  and if the frame lands outside the current view the panel says so, because an
  overlay that draws nothing off-screen otherwise looks broken rather than
  distant. The choice is remembered between sessions.

- **Area soundings: sample an airmass, not a point.** Shift-drag a rectangle on
  the Forecast Model map (or arm **Box…** and drag) and every model grid point
  inside it is extracted from a *single* download. By default the points are
  averaged into one composite profile that opens in the ordinary analysis window —
  same Skew-T, same hodograph, same parcel logic, same outlook overlay — because
  "what does the airmass over this area look like" is a question a sounding
  answers, not a dashboard.

  Averaging soundings is easy to do wrong, so four things are deliberate. Winds
  average as *u*/*v* components, never as speed and direction, because the mean of
  350° and 10° is 0°, not 180°. Moisture averages as **mixing ratio** and converts
  back, because dewpoint is nonlinear in vapour pressure and averaging it biases
  the column dry. The averaged dewpoint is then clamped to the averaged
  temperature and the clamps are counted, because saturation mixing ratio is
  convex in temperature, so several subsaturated points can average to implied
  saturation. And only the layer every point shares is averaged: terrain varies
  across a box, so the mean starts at the **highest ground in it** rather than
  blending a real column against nothing, with the levels dropped at each end
  reported. A box straddling too much relief to share two levels is refused rather
  than fudged.

  **The one caveat that cannot be engineered away** is stated in the dialog, the
  docs, and the file's own metadata: the indices of the mean sounding are *not*
  the mean of the individual points' indices. CAPE of the average column is not
  average CAPE. A mean describes the airmass; the field map below is what answers
  a question about the extreme.

  Every sampled point is a complete sounding — true surface pressure, terrain
  height, 2 m and 10 m values, below-ground levels removed — so no point is a
  pressure ladder standing on an invented ground row. Sample spacing is rounded
  **up** to a whole multiple of the product's published grid spacing, so two
  soundings can never come from one grid cell and no gradient is drawn between two
  copies of the same number. Points outside the model domain stay in the lattice
  and are left blank, so a partly-covered box shows real holes.

- **The parameter field: where inside the box something peaks.** One radio button
  away from the mean, the same sample becomes a field map over the real basemap,
  with area statistics that say *where* the significant extreme is and a ranked
  list of the twelve most significant grid points. Any cell opens as a full
  Skew-T. Ranking follows the parameter rather than the arithmetic, because the
  significant end of a field is not always the large end: CAPE and shear rank
  downward while CIN, LCL, and LFC rank upward.

  `BoxAnalysis.envelope()` reduces the area to a per-level band — minimum, 10th to
  90th percentile, median, maximum — for temperature or any raw column. A narrow
  ribbon is one airmass; a band that fans out at low levels is a **boundary inside
  the box**, which a single sounding from the middle cannot tell you. Levels below
  a point's own terrain do not contribute, so the sounding count thins toward the
  ground instead of the band quietly widening where there is no data.

  Instability, parcel-height, and kinematic fields resolve at about 2.3 ms a
  point, so a full 256-point box lands in under a second. The SPC composites need
  the upstream `ConvectiveProfile` at about 424 ms a point and are opt-in behind
  **Add SPC composites**, with the prompt quoting the wait. Both read the same
  cached parcel oracle the Skew-T does, so a field and a sounding opened from that
  cell cannot disagree.

- **Ingredient screens: where several thresholds hold at once.** One field answers
  "where is CAPE largest". Ingredients-based forecasting asks "where are all of
  these true together", and the **Ingredients** picker hatches exactly those grid
  points and reports the ground they cover — `34 of 90 points (38%), about
  59,160 km²` — in the same visual grammar as the SPC outlook, so the hatch
  qualifies the field underneath instead of hiding it.

  Seven screens ship: surface-based storms, organized convection, supercell,
  tornado ingredients, large hail, damaging wind, and elevated convection. They
  are **screening heuristics for narrowing attention — not official products and
  not a forecast.** Thresholds are deliberately permissive so a screen cannot hide
  a marginal signal, and all of them use fast-tier fields so a screen never forces
  the expensive tier. Custom thresholds are a `Criterion` away in the Python API.

  Thresholds are tri-state on purpose. A point missing one of the fields a screen
  needs is left **blank rather than shaded unfavourable**, and those points are
  counted, because "unread" and "ruled out" are different claims and an unread
  point must not be drawn as a verdict. A definite failure still outranks a
  missing field, so an incomplete ingredient cannot rescue a point that already
  failed another. Coverage divides by the points actually evaluated, so a box on
  the domain edge reports the fraction of the area it could read.

- **The same area through forecast time.** Tick **Step through forecast hours** and
  the box is sampled at up to twelve hours, with a slider, step buttons, looping
  playback, and **Jump to peak** — the most significant hour, or the hour with the
  largest qualifying area when a screen is active. A field can be watched building
  and decaying instead of being inferred from two static hours. Each hour is its
  own download, so the dialog states the hour count, the sounding count, and the
  transfer count before anything is fetched. The field list is the intersection
  across hours, so a selection cannot vanish as the slider moves.

- **Exporting an area.** **Export** writes the field map as a PNG exactly as drawn
  (legend and hatch included), every point's values as CSV, or the sampled cells
  as GeoJSON for GIS. The GeoJSON features are the **cells as polygons**, not bare
  markers, because what a model asserts is a value over an area of one grid
  spacing; antimeridian cells split per RFC 7946. A missing value is an empty CSV
  field and an explicit `null` in GeoJSON — never `0`, never `-9999`. A multi-hour
  box exports every hour into one file with an `fxx` column.

- **`box-extract` command.** The scriptable form of the same feature:
  `--dry-run` to price a box before fetching it, `--target-points` or
  `--spacing-km` for density, `--composites`, `--field` to print a field as a
  grid, `--csv`, `--geojson`, and `--list-fields`. `--screen` reports ingredient
  coverage and `--list-screens` prints every screen's thresholds; `--hours` and
  `--hour-step` walk forecast time using the model's own published cadence, so an
  unpublished hour is an argument error rather than a failed download. Unwrapped
  longitudes describe an antimeridian box, so `50 170 56 190` is 20 degrees wide,
  not 340.

- **A flat or curved map view.** **View → Map Projection** switches every map tab
  between the equirectangular view and a Lambert conformal conic whose standard
  parallels sit a sixth of the way in from the top and bottom of the extent.
  Parallels bow and meridians converge — the shape a regional forecast map
  normally has. The setting is remembered between sessions.

  Flat stays the default because it is the only view that stays correct at every
  extent the picker offers. A cone cannot represent an extent taller than 75° of
  latitude or one centred within 4° of the equator, so those views fall back to
  flat rather than draw a distorted cone. Every layer — outlines, imagery,
  markers, boxes, graticule labels, panning, and click-to-select — goes through
  one transform, so no layer can disagree with another about where a place is.

  **The cone follows the map.** A conic is cut along one meridian, and screen-up
  points at true north only there. So the cone is refitted whenever the view comes
  to rest, and the settled map always sits square to north. It has to be: the cone
  was previously fitted once when a region was picked and then held through every
  pan, which meant the map leaned further from north the further you travelled and
  never straightened up — 12° of lean after panning 20° west, 17° by the time you
  reached the west coast. A map that leans seventeen degrees is not one anybody
  asked for. During a drag the cone is still held, which is what keeps panning
  smooth rather than re-projecting the whole basemap on every mouse move; the
  refit lands when you let go, so a long pan visibly straightens as it settles.

- **Lake shorelines on every map.** The Great Lakes, Great Salt Lake, and other
  inland water were missing their outlines, which matters for a lake-effect or
  lake-breeze setup where the shore *is* the boundary you are looking for. The
  cause was not a bad source: `ne_50m_coastline` is strictly the ocean/land
  boundary and holds no inland shoreline at all, so lakes now ship as their own
  Natural Earth 1:50m layer. They draw in the coastline colour, slightly finer and
  just beneath it, because a lake shore *is* a coastline and a separate hue would
  imply a distinction that does not exist. Rings under 0.05 square degrees are
  dropped as specks; islands within a lake are kept.

- **Model grid spacing is published.** `ModelConfig.grid_spacing_km` and
  `model_extract.grid_spacing_km()` expose each product's nominal horizontal
  resolution — what lets area sampling refuse to invent detail the model does not
  have, and what now sizes every server-side subset request.

- **Every sounding panel is listed by name.** **View → Sounding Panel** in the
  sounding window offers all six swappable panels: sig-tor stats, the two
  EF-scale probability panels, sig-hail stats, **fire weather**, and **winter
  weather**. Each says what it is for, because the titles are abbreviations and
  two of them describe the same hazard from different angles.

  The fire and winter panels were already there, and already computed for every
  sounding whether or not anyone looked at them — but the only way to reach them
  was a right-click on one specific box, and not by design: the layout detaches
  the left-hand panel to make room for the index board, so the hit test can only
  land on the right-hand one. Nothing named the gesture, so two working panels
  read as absent features. The right-click still works; this adds a route you can
  find.

  Choosing a panel still carries what belongs with it. Fire weather marks the
  mixing height on the Skew-T and winter weather marks the dendritic growth zone,
  and switching away takes the marker with it rather than accumulating both. That
  pairing is the reason there is no separate "fire mode" or "winter mode": the
  mode would be a second name for something the panel choice already does.

- **The freezing level and wet-bulb zero are always on the Skew-T.** Both are
  labelled with their height, alongside the dendritic growth zone marked on the
  temperature trace — whichever panel happens to be showing.

  They used to trade places with other annotations. The Skew-T had a single
  either/or: with the winter panel selected you got the freezing level, the
  wet-bulb zero and the growth zone but *lost* the maximum lapse-rate layer and
  the parcel's 0, −20 and −30 °C levels; with any other panel you got those back
  and lost the first three. So picking a panel quietly changed which
  thermodynamic levels the Skew-T was willing to label, which is not something
  the physics has an opinion about — the freezing level is read for hail melting,
  precipitation type and icing no matter what else is on screen, and the wet-bulb
  zero is a hail-size predictor in its own right.

  Now all of it is drawn every time. Nothing was given up to do it: the two label
  families sit on opposite sides of their shared tick column, so they coexist
  without colliding. The freezing level and wet-bulb zero also now appear on
  soundings with no growth zone at all, which the old branch skipped entirely.

- **Ventilation rate on the fire panel.** Mixing height multiplied by transport
  wind, in m²/s — the number a prescribed burn or a smoke advisory turns on. Both
  factors were already computed and printed separately, and neither alone answers
  the question: a deep mixed layer with no wind ventilates as badly as a windy
  shallow one.

  It is built from the same two values printed two rows above it, so the three
  cannot disagree. No category is attached — poor, fair and good are set by
  whichever agency issues the forecast and differ between them, so the number is
  reported and you apply your own thresholds. It reads `M` when either factor is
  unavailable rather than showing a product of placeholders.

- **A snow-to-liquid ratio on the winter panel.** Neither SHARPpy nor this fork
  computed one anywhere, so the panel could describe the dendritic growth zone
  five different ways — depth, mean RH, mean precipitable water, mean mixing
  ratio, mean omega — without ever answering the question a snow forecast turns
  on: how much snow an inch of liquid will make. The fixed 10:1 rule of thumb
  that gap left people with is right about a quarter of the time.

  It uses **Kuchera's** method, and the row says so, because snow-ratio methods
  disagree widely and a bare number would not tell you which one you were
  reading. Kuchera keys the ratio to the *warmest* temperature in the column
  rather than to the surface, since it is the warmest layer the crystals fall
  through that decides whether they stay dendritic or rime and compact. Two
  straight lines meet at 12:1 at −2 °C: colder columns gain ratio one-for-one,
  warmer ones lose it twice as fast, which is why a column only a few degrees
  above freezing collapses to no accumulation at all.

  Zero and unavailable are kept distinct. A column whose warmest layer reaches
  about +4 °C accumulates nothing, and that is an answer, so it reads `0:1`; a
  profile the method cannot be applied to reads `M`. The warm branch runs
  negative without a floor, which is not a ratio, so it is clamped.

- **The growth zone is given in pressure as well as feet.** It was only ever
  reported as a depth in feet with its bounds in feet MSL, but the Skew-T's own
  axis is pressure and the band is drawn against it, so reading one off the
  other meant converting in your head. Both are now shown; nothing was traded
  away for the new row.

- **Observed soundings can come from NOAA's IGRA v2 archive.** The picker's
  *Sounding source* control is real now — it was a disabled label naming one
  fixed fallback chain — and it offers four choices: the established University
  of Wyoming → IEM fallback, either of those alone, and NOAA's **Integrated
  Global Radiosonde Archive**. The choice is remembered between sessions.

  IGRA is why this was worth doing: about 2,900 stations against the 933 in the
  bundled Wyoming catalogue, quality assured, and a record that at some sites
  reaches back over a century. If you want the sounding from a historic event,
  this is the source that has it.

  **It is chosen deliberately and never reached by fallback.** IGRA publishes one
  archive per *station*, not per sounding: 2.4 MB for the current year and
  **80 MB** for a long station's full record. Putting that in the automatic chain
  would mean an ordinary request quietly pulling tens of megabytes because the
  other two archives happened to be down. So the automatic setting still tries
  only UWyo then IEM, and a named source is never answered by a different
  archive.

  Each station archive is cached, so the first sounding for a station pays the
  download and the rest do not — a repeat fetch went from 3.6 s to 0.9 s. The
  smallest archive that can cover your date is used, so an ordinary recent
  request never touches the full record, and a date outside the station's
  published years is refused before anything is downloaded at all. The
  availability dot stays on the cheap archive too: for a date that would need the
  full record it reads *Not checked* rather than claiming there is no sounding.

  **The station map still works unchanged.** IGRA numbers the station the map
  calls `72357` as `USM00072357` — the third character is a network code, and for
  the WMO network the trailing five characters *are* the WMO number — so the
  identifier you already click resolves. Requests prefer an exact nominal hour but
  tolerate three, because IGRA carries special releases at 16–21Z and asking for
  18Z should find a 19Z ascent.

  Where the archive reports relative humidity but no dewpoint depression, common
  in the older record, the dewpoint is recovered from temperature and humidity and
  the number of levels that needed it is recorded with the sounding, so the
  substitution is never silent. Levels identified only by height carry no pressure
  and cannot be placed on a profile, so they are dropped and counted rather than
  guessed at. Checked against Wyoming for the same ascent, the two independent
  archives agree to **0.2 °C** at every mandatory level.

  On the command line: `observed-sounding fetch 72357 "2026-09-01 12:00"
  --provider igra2`. `observed-sounding providers` now also says which sources the
  automatic chain uses and which are select-by-name.

- **`StationMapWidget.set_extent()`** frames an arbitrary lon/lat extent,
  complementing `set_area()`'s named regions, and unrolls a wrapped extent.

### Changed

- **Radar is a single site now, and it follows the map.** The radar switch grew a
  scope — **Nearest single site** or **CONUS mosaic** — and defaults to the site.
  The mosaic spreads 70° of longitude over 4096 pixels, about 1.9 km each: the
  right trade for *where is the convection today*, and no use at all for *what is
  this storm doing*, because by then the echo is a handful of pixels. One radar
  covers ten degrees instead of seventy, so the same pixel budget lands near half
  a kilometre and structure inside a storm survives — a hook, an inflow notch, a
  bounded weak echo region. Base reflectivity, radial velocity, hydrometeor
  classification, and storm-total and one-hour accumulation are available per
  site.

  Which radar is not configured, it is derived: the antenna nearest the map
  centre, re-resolved as you pan, by **great-circle** distance rather than raw
  coordinate difference — a degree of longitude is 111 km at the equator and 57 km
  at 60°N, and comparing degrees picks the wrong Alaskan radar. A view with no
  antenna within about 460 km says so instead of quietly fetching a frame centred
  hundreds of kilometres away.

  The 155-site catalogue is built by asking each WSR-88D for its own capabilities
  (`python -m sharpmod.tools.build_radar_sites`), because NCEP's global
  capabilities document does not list the per-site workspaces. Each antenna
  position is read from its layer's own advertised bounding box and was checked
  against published coordinates for nine sites from Puerto Rico to Seattle,
  agreeing to about a kilometre.

- **Radar and model fields now draw on the curved map.** They used to be withheld
  there. The reason was sound — a conic has no rectangle to blit a flat image
  into, and an echo drawn a hundred kilometres from the storm is worse than no
  echo — but the conclusion was avoidable.

  A conic is smooth, so over a small enough patch it is indistinguishable from a
  scale, rotation, and shear. The window is cut into roughly two-degree cells,
  each cell's corners are projected exactly, and each is drawn through the affine
  transform carrying its source rectangle onto the resulting quadrilateral.
  Against projecting every pixel, the worst residual inside a cell stays under one
  pixel, and a test holds it there — so an echo lands on the storm. Dragging with
  a field and a radar frame attached measures 8.5 ms a frame curved against 8.3 ms
  flat.

- **An area opens as a sounding by default.** Drawing a box previously went
  straight to the parameter-field workspace. It now opens the averaged sounding,
  with the field map one radio button away, because the first question a box asks
  is about the airmass.

- **A box mean says so, everywhere it is shown.** An average that looks exactly
  like a point sounding is the one outcome worth engineering against — every
  parcel, index, and hodograph on the page belongs to an averaged column. The
  Skew-T title reads `HRRR box mean of 49`, the window title agrees, and the
  locator inset draws the sampled rectangle instead of a marker over a spot that
  was never sampled on its own. The inset widens until the whole rectangle fits,
  the one sanctioned exception to its fixed two-degree extent. The plain product
  name is kept alongside the decorated one so provenance stays machine-readable.

- **A box's forecast hour is choosable in the dialog.** It still opens on the hour
  selected in the sidebar, so a box follows the run already on screen, but the
  hour is now a picker listing every hour the product publishes — changing your
  mind no longer means cancelling, changing the sidebar, and drawing the rectangle
  again. A mean is one hour by definition; in the field workspace the optional
  hour sequence starts from whichever hour was picked, and the offer withdraws
  itself on the last published hour.

- **Image overlays have an explicit stacking order.** They used to paint in
  whatever order you happened to switch them on, which is not an order at all.

- **The two open Dependabot bumps are included here:** ruff 0.16.5 from
  [#52](https://github.com/ShianMike/SHARPpy-Reimagined/pull/52) and
  `softprops/action-gh-release` 3.0.3 from
  [#51](https://github.com/ShianMike/SHARPpy-Reimagined/pull/51). Both of CI's
  ruff invocations are clean on 0.16.5, including the focused
  `E,F,I,UP,B,SIM` pass, which is the one a version bump can actually break.
  The action stays pinned by commit SHA rather than by tag — `efb35369` —
  because a tag can be moved and a commit cannot.

### Fixed

- **The effective inflow layer drew its base label through its own top label.**
  The base label already moves *above* its line when the layer is surface based,
  because below it the label falls off the bottom of the plot. When the layer is
  also shallow, that flip puts it on the same line as the top label and in the
  same −33 °C column, so a layer of zero depth printed `SFC` straight over `0m`.
  A five-hPa-deep layer did the same over `45m`. The base label now steps
  sideways along its own line; the top bound and the helicity keep their column,
  since the base is the one label that already had somewhere to go.

  Those three rects were also being sized to 25 and 50 pixel floors inherited
  from upstream. The floors did nothing — the text is left-aligned with
  `TextDontClip`, so a rect's width never affected where a glyph landed — but
  they made every collision test up to 30 px pessimistic, which would have
  spread the labels much further apart than the ink needs. They are sized to
  their text now.

- **The maximum lapse rate is out of the crowded side of the Skew-T.** Its value
  was anchored five degrees warm of the temperature trace, which is where the
  parcel levels, the freezing level and wet-bulb zero, the significant-level
  ticks and the wind barbs all already are — measured at x 595–651 with the
  parcel-level labels occupying 662–746, so it collided by construction rather
  than by bad luck.

  The whole annotation now sits on the cold side, the way the effective inflow
  layer already did: a bracket in its own column with the value beside it. The
  bracket keeps the two pressures it marks, which is the part that carries
  meaning; only the column changed.

  **It gets a column of its own, right of the inflow annotation.** Sharing the
  left gutter with the inflow height labels does not work: those sit at whatever
  height the inflow layer happens to be, so they can come arbitrarily close to
  this one — near enough to read as a single smear without ever strictly
  overlapping, which no overlap test catches. Right of them there is real room,
  measured at 104 to 310 px across panel sizes against the 67 to 85 px the label
  needs.

  **The room is measured per sounding, not assumed.** It ends at whichever trace
  comes first, and a dry profile puts its dewpoint far further left than a
  saturated one, so the temperature and dewpoint are sampled across the layer's
  whole depth — the bracket spans it, not just its top. If that column will not
  fit, the annotation falls back to the gutter and steps sideways past the inflow
  labels there instead. It always slides along its own line rather than up or
  down, because the height is the pressure the number belongs to while the column
  is arbitrary.

  The inflow labels are held clear of the omega meter for the same reason, which
  matters on a narrow plot where their fixed −33 °C column can fall inside it.

  The meter's footprint is its *drawn* extent, not its nominal −49 to −41 °C
  bounds. It scales each bar by the reported value rather than clipping at the
  scale, so strong ascent is drawn well past the bound, and its `+10`/`−10`
  labels overhang both ends. A warm-tier lapse rate is red and so are the ascent
  bars, so had the nominal bounds been trusted the bracket would have landed
  among them and read as one of them.

  The height markers count as an obstacle too. The `0 km` through `15 km` labels
  down the left edge are drawn on *every* sounding, not just when there is a
  meter, and together they form a full-height column about 65 px wide. An
  observed sounding carries no vertical velocity and so has no meter, and with
  only the meter accounted for the value was placed against the left border and
  straight through those labels — visible on any radiosonde profile. The gutter
  now clears whichever of the two reaches further, which leaves the forecast case
  where it was and moves the observed one from 6 px inside the border to 71.

- **The winter panel drew its last rows below its own frame.** Row height came
  from font metrics with no reference to the height available, so the slot
  positions were byte-for-byte identical at every panel size. Measured on a real
  profile at 200×260, three rows were drawn past the bottom edge — the
  precipitation type itself among them, which is the one thing on that panel
  nobody can afford to lose. This is the same fault the fire panel had; the
  winter panel now sizes its rows by fitting them against its real frame walk
  rather than estimating.

  A second, quieter mismatch came out of adding a row to the growth-zone block:
  the frame reserved `row height + gap` per row while the row loops advanced
  `row height + gap + os_mod`. Three rows absorbed the difference and four did
  not, so the block's last row landed on top of the initial-phase line below it.
  Both now use the same figure.

- **The fire weather panel was unreadable.** Its rows were drawn wider than the
  columns holding them, and because the wind column is right-aligned the overflow
  ran *leftwards* across the moisture column, so the two interleaved: on a real
  sounding, up to twelve of twenty-one rows spilled, `0-1 km mean = 169/22`
  wanting 240 pixels of a 102-pixel column. The title overflowed too.

  A second fault was underneath it and had never been noticed. Row heights came
  from the font, and the font is scaled from the panel's height — so a taller
  panel grew its rows faster than it gained room for them, and the bottom rows
  were drawn below the frame where they simply vanished. The Haines row was off
  the panel at one common size and the whole derived block went under at another.

  Rows are now fitted to their column and the column widths use the panel's real
  padding, which also recovers the tenth of the width that was left empty on each
  side while the columns between them overflowed. Row height is capped by the
  space actually available, so all eleven rows are inside the panel at any size.
  This is the same repair the winter panel received earlier; the fire panel never
  got one, which is very likely why it did not read as a working feature.

- **The model domain outline was drawn in the wrong place on the curved map.**
  On the globe view the dashed boundary showing where a model has data was drawn
  as a straight-sided trapezoid, which is not the shape any of these domains are.
  A latitude line is only straight on the flat map; on a conic projection it bows,
  and the outline was drawn by joining the four corners of the domain box with
  straight lines, cutting straight across each bow. On a CONUS view that put the
  southern edge **118 pixels** from where the model actually ends and the northern
  edge 73 pixels, worst in the middle of the map — a fifth of the map's height, in
  the region you are most likely to be working in.

  That outline is the thing that tells you which ground you can pull a sounding
  from, so it is now walked along each edge and follows the projection: under a
  pixel of error at every zoom, on both views. The flat view is untouched, where
  the boundary genuinely is a rectangle and four corners were always right.

  The box-selection rectangle had the same treatment already but with a fixed
  number of steps, which thinned out across a wide drag; both now share one walk
  that follows the span, so a continent-wide box is as accurate as a county-wide
  one.

- **A model download no longer gives up because one mirror is having a bad day.**
  Every model file we fetch is hosted in several places — Amazon, Google,
  Microsoft, NOAA — and the download library tries them in turn so the others can
  answer when one cannot. Except it didn't: an error from *any single* mirror
  ended the whole search, and the run was reported as unavailable while the file
  sat there on the other three. On a corporate or campus network that blocks one
  host, that made models look permanently missing.

  It bit hardest through Microsoft, whose files need a short-lived access key
  requested before each download. When that service is busy it refuses the key,
  and the refusal arrives dressed as a success, so the library read a field that
  was not there and stopped. Several models list Microsoft *first*, so the mirror
  most likely to refuse was the one that took the working mirrors down with it.
  A third path: the key request had no time limit, so a service that accepted the
  connection and then went quiet stalled the fetch until you cancelled it.

  Each mirror is now tried on its own. One failing is logged with the reason and
  the search moves to the next; only when all of them fail is the run reported
  unavailable, exactly as before. Nothing changes when the mirrors are healthy.
  This is a local repair for a defect in the download library, sent upstream as
  [Herbie #554](https://github.com/blaylockbk/Herbie/pull/554) against the
  standing report [#246](https://github.com/blaylockbk/Herbie/issues/246); it
  removes itself automatically once a version carrying the real fix is installed.
  The indefinite wait is the one part that cannot be repaired from outside and
  needs that upstream release.

- **The field under the sounding thumbnail was misplaced near the edge of the
  model's domain.** For a profile anywhere within a degree or two of the HRRR
  boundary — the Pacific coast, southern Texas, the Canadian border, and the whole
  of the Gulf and Atlantic margins — the gridded field in the locator inset was
  drawn shifted, by as much as 0.84° of longitude, some seventy kilometres. The
  marker stayed in the middle of the inset, so the colours sitting under the point
  were not the colours at the point: you could read a CAPE gradient or a helicity
  maximum off the thumbnail and be looking at ground a county or two away.

  The inset asks the field for the small patch of ground around the sounding. Near
  the domain edge part of that patch is ground the model does not cover, and the
  request was being trimmed to the part that does exist while the area it was
  drawn into was left at full size — so the surviving strip was stretched across
  the whole inset and everything in it slid sideways. The patch and the area it is
  drawn into are now trimmed together, which keeps every pixel over the ground it
  describes and leaves the part of the inset beyond the model's edge empty. Empty
  is the honest answer there: the alternative is inventing a forecast for ground
  the model never ran on. Interior points are unaffected and still fill the inset.

- **Clicking a sounding site that shares a mast with a radar was a coin flip.**
  Forty-eight of the WSR-88Ds sit on top of a radiosonde site closely enough that
  at ordinary zooms the two markers are the same dot — KILX and Lincoln are six
  *thousandths* of a pixel apart, and Dodge City, Shreveport, Great Falls,
  Spokane, Brownsville, Nashville and Lake Charles are all inside a fiftieth of a
  pixel. A click went to whichever target was nearer, which at those separations
  is decided by floating-point noise. So clicking the one visible dot on the
  Station Map re-aimed the radar instead of picking the sounding site about half
  the time, and not the same way twice.

  The antenna now has to be *clearly* nearer — three pixels — before it takes a
  click, so the station keeps every shared mast. That is the right default on a
  map whose purpose is choosing a sounding site, and it costs the radar nothing
  reachable: an antenna standing on its own is still one click away, and every
  antenna including the co-located ones can still be chosen by name from the site
  list.

- **The single-site radar went blank when you moved the map.** Left on *nearest to
  map centre* — which is the default — the overlay kept the antenna that served
  the previous view. Pan from Oklahoma to New England and KINX's frame stayed
  attached: entirely off-screen, so the map showed no echoes at all, while the
  marker and the status line both still said KINX. Nothing indicated the map had
  outrun the data, and it stayed that way until the refresh cadence came round on
  its own, which for base reflectivity is two and a half minutes and for the
  accumulation products is five.

  Moving the map now re-aims the automatic choice as soon as the view settles, and
  the frame, the marker, and the status line arrive together. A pan that stays
  inside the serving antenna's range costs nothing, because the frame is still the
  right one. Panning somewhere no antenna reaches now says so instead of leaving
  the old frame sitting there looking current. A radar chosen *by name* is left
  alone — that choice is your answer to "which radar", and panning is not a
  retraction of it — and the national mosaic is unaffected, since a composite does
  not depend on where the map is looking.

- **The map legend was drawing on top of itself.** With a model field and an SPC
  outlook both showing, the colour bar's tick numbers, the outlook's category
  swatches, and the attribution prose all landed in the same few rows — the
  numbers under the bar and the `TSTM`/`MRGL`/`SLGT` boxes were painted over each
  other, so neither could be read.

  The colour bar is three stacked pieces: a caption, the bar, and a row of tick
  numbers. The legend reserved a single hard-coded height for it that had drifted
  five pixels short of what those three actually occupy, then advanced by the same
  wrong number — so everything below it started too high. Each block's height is
  now declared in one place and both the reserving and the drawing read it, with a
  gap between blocks so the tick numbers and the swatch boxes are not touching.
  The prose was also inset two pixels less than the bar and swatches above it, and
  now shares their margin.

  Tick labels no longer hang off the ends of the bar either, and the two end
  labels are placed before the middle ones so they cannot be dropped to make room:
  they are what tell you the scale's range. One scale was short of its own top —
  2 m temperature labelled up to 110 °F on a bar running to 120 — which is now
  checked for every product.

- **The model field on the map is now the same forecast as the sounding.** The
  gridded overlay ignored the cycle you had selected. It always drew the newest
  run at F000, so you could set the sidebar to the 12Z HRRR at F18, pull a
  profile valid 06Z tomorrow, and read it against a field valid *now* — a
  forecast eighteen hours away from the one in the window beside it. The overlay
  had the method to be told the time; nothing ever called it.

  It now follows the selection exactly. Choosing HRRR pins the field to that run
  and that forecast hour, which matters even when the valid time agrees: 12Z F18
  and 18Z F12 depict the same moment but are two different forecasts, and the six
  hours of extra data in the later one is the whole reason a forecaster looks at
  both. Selecting a different model instead matches the *valid time* with the
  freshest HRRR run that reaches it, because a GFS F120 does not name an HRRR
  forecast at all. The run, the forecast hour, and the valid time are all on the
  overlay's own caption either way, so the map cannot imply a currency it does
  not have.

  The observed tab follows its own sounding hour now too, and a past hour
  resolves to that hour's own analysis. Previously anything more than two days
  back fell through to a clamp and returned today's run — so a RAOB from last
  week sat under a field valid days later.

- **Colour scales were spending their range where the weather is not.** Measured
  against a real CONUS run, several products were mis-ranged badly enough to read
  as a rendering fault:

  - **Convective inhibition was the worst.** The scale stopped at −25 J/kg with
    nothing suppressed, so every point weaker than that — 83% of a summer
    domain, most of it not capped at all — was painted in the *same* colour as a
    genuine −25 cap, and the strong end clipped at −400 where the run reached
    −583. CIN is plotted negative, so its significant end is the bottom of the
    scale and the values to hide are the ones near zero; the scale had no way to
    express that. It now runs to −800 and draws only the ground that is actually
    capped, which on that run was 17% of the map instead of 100%.
  - **0–1 km bulk shear shared the 0–6 km scale**, whose floor is 20 kt. The
    shallow layer's median was 5 kt, so 98% of the field was below the floor and
    the map was blank. Shallow-layer shear now has its own scale, and 0–6 km
    reaches 100 kt rather than clipping at 85.
  - **0–1 km storm-relative helicity shared the 0–3 km scale** the same way, and
    lost 90% of itself under a 50 m²/s² floor.
  - **One isotach scale served every level**, so a colour meant one wind speed
    everywhere. That is a real virtue, but it cost more than it bought: on a
    20–180 kt scale the 850 mb map left 90% of the domain unpainted and used 4 of
    11 classes, because low-level winds do not reach jet speeds. Each level now
    gets the range its own winds occupy.
  - **Updraft helicity started at 15 m²/s²** — above where a rotating updraft
    first shows — and topped out at 275, which the 0–3 km layer does not reach.
  - **CAPE started at 250 J/kg**, hiding the weakly unstable ground where
    elevated convection forms. It starts at 100 now.
  - **Dewpoint clipped at 80 °F** on a run that reached 81.5, painting the
    moistest air the same colour as merely humid air. It reaches 85 now.
  - **2 m temperature and dewpoint are banded in 5 °F classes** rather than
    blended, with 32 °F kept as a class edge. A surface map is read for where a
    threshold lies, and a continuous wash makes every isotherm a judgement about
    shade.

  These are the ranges the fields actually occupy, checked by measurement rather
  than chosen by eye. They are not a copy of any commercial site's colour tables.

- **The picker could start on a Python it cannot survive.** The desktop GUI
  refuses to run on Python 3.14, which access-violates inside a worker thread's
  garbage collection with no catchable traceback, and it relaunches itself on the
  project's own 3.11 instead. A single environment variable disabled that guard
  outright — and because the guard sets that variable for the child it starts, a
  copy left behind in a shell disabled it for every later launch from that shell.
  The window then died mid-startup with a log that simply stopped: no exit code,
  no traceback, indistinguishable from the user closing it.

  An environment variable cannot overrule the interpreter's own version now. A
  stale flag is logged and ignored, and the relaunch target's version is verified
  from its `pyvenv.cfg` before it is used, so one relaunch attempt is provably the
  last. If no supported interpreter exists the window says so instead of
  crashing.

- **Soundings over saturated ground are no longer thrown away.** A model profile
  whose 2 m dewpoint came out a few hundredths of a degree above its 2 m
  temperature was refused outright — *"no verified surface merge"* — so fog, a
  marine layer, or a lake shore before sunrise could cost you the profile
  entirely. A point on the Lake Michigan shoreline at Milwaukee failed on the 06Z
  HRRR over an excess of 0.03 °C.

  That excess is not a data fault. Models publish 2 m temperature directly, but
  the 2 m dewpoint is derived here from specific or relative humidity, and that
  inversion does not use the model's own saturation formulation — so at RH near
  100% the derived dewpoint crosses the temperature by hundredths of a degree. The
  air is saturated, which is the physical reading, so the ground row is now
  clamped to saturation and kept. An excess large enough to mean a genuine decode
  error — half a degree, where a unit or level mix-up would be wrong by tens — is
  still refused, which is what the check existed for.

  HRRR and the Canadian RDPS both failed at the same point. The fix is in the
  shared surface contract, so ERA5, Open-Meteo, the ECCC models, and every GRIB
  product are covered together; the native decoder's stricter copy of the same
  test is now re-checked against that contract instead of ending the fetch.
  Verified against HRRR, RAP, NAM, NAM 3 km, HiResW ARW and FV3, RRFS-A, GFS, CFS,
  GEFS, ECMWF IFS, GDPS, RDPS, and ICON at a saturated lake shore, an inland
  plains point, and high terrain.

- **Coarse-resolution models could not return a sounding at all.** GFS, CFS, and
  GEFS failed with *"the point is out of the grid area"*. The server-side subset
  that keeps these downloads small asked for a fixed 0.15° box around the point —
  about 17 km, which is **narrower than one 0.25° GFS cell** and half a 0.5°
  CFS/GEFS cell. The filter returned a strip one grid row tall that the requested
  point was not actually inside, so the nearest-neighbour lookup had no cell to
  stand on. The box is now sized from each product's own grid spacing, two cells
  to a side, so the point is always bracketed on both axes — with the meridian
  convergence accounted for, since a degree of longitude buys less distance the
  further north you go. The 3–13 km models are unaffected: their requests were
  already wide enough and are unchanged.

- **Political boundaries ruled straight across the lakes.** Once the lakes were
  drawn, the borders stopped agreeing with them. Natural Earth publishes these as
  `boundary_lines_land`, but the data still bridges shore to shore with a single
  straight segment — the US/Canada line crossed Lake Superior as one 100 km chord,
  and state lines cut across Michigan and Erie. Over open water those chords read
  as a rendering fault rather than as geography.

  Segment length cannot be the test: real borders run dead straight for hundreds
  of kilometres, and this data has thousands of legitimate long runs (Australia's
  129°E line is a single 1239 km segment). Whether the segment lies *over water*
  is the test. The basemap build now samples each boundary segment against the
  lake rings and drops the ones crossing them, so a straight border over a prairie
  survives and a chord across a lake does not. 564 crossing segments went; every
  remaining segment of 150 km or more is a real border.

- **The inset panels only ever had three sides.** Storm Slinky, Theta-E v. Pres,
  SR Wind v. Height, Psbl Haz. Type, and the wind-speed strip each draw their own
  outline, but every one put its right-hand frame line one column past the last
  paintable pixel, where Qt clipped it away. Measured on a 170×180 panel: 161 lit
  pixels down the left edge, 2 down the right. Adjacent panels disguised it,
  because each one's left edge stood in for its neighbour's missing right edge —
  which left Psbl Haz. Type, last in the row, as the one that visibly refused to
  close. Every box now shuts.

  This was not the earlier border-thinning change: the clipped edge measures
  identically at a 2 px and a 1 px pen, so it had been there all along.

- **The skew-T was outlined twice as heavily as everything else.** The frame
  redraw that repairs the skew-T outline where in-plot label masks punch holes in
  it bypassed the proxy every other frame passes through, so its hardcoded 2 px
  width escaped the thinning. Every colour involved was already the same white,
  but a 2 px rule beside a hairline reads as a *brighter* white — which is how it
  surfaced, as a colour mismatch rather than a weight one. The page now carries
  one rule weight throughout, verified by pixel profile.

- **Box mode took the whole mouse.** Arming **Box…** made every left drag draw a
  rectangle, including the drag you wanted for panning — and because the mode
  stayed armed after a box was accepted, that pan became a *second* box on top of
  the extraction already running, which then reported "a box sounding is already
  in progress". The map still pans on a middle-drag or right-drag while the mode
  is on, and the mode releases itself once a box is accepted. A click without a
  drag is still a click, and a few pixels of hand jitter no longer commits an
  area.

- **Two soundings drew their titles on top of each other.** With more than one
  profile loaded at the same valid time, the Skew-T wrote the second title across
  the first: secondary titles were enumerated from zero, so the first of them
  landed on the focused title's own baseline, and both were drawn into a hardcoded
  150 px box with clipping disabled, so the real titles spilled through each
  other. Each sounding now gets its own line, the rects span the panel width, and
  an over-long title is elided.

- **A sounding opened from a box had no town name.** The box baked a synthetic
  grid-point label (`HRRR r009c000`) into every extracted file, specific enough to
  look deliberate, so the automatic town lookup treated it as a real label and
  left it alone. The averaged sounding now carries a coordinate label for its
  centre — the same thing a single-point fetch writes when no label is typed, and
  what invites the lookup to resolve a place name.

### Removed

- **The box workspace's cross-section and spread panels.** Both were vertical
  plots on a plain linear temperature axis, so beside this application's own
  Skew-T they read as broken rather than as a different view — and neither
  answered a question the field map and the averaged sounding do not answer
  better. The field map has the height back. Only the panels went:
  `BoxAnalysis.vertical_transect()` and `BoxAnalysis.envelope()` still return the
  slice and the per-level band, so a script can plot them its own way.

## [1.0.0-beta1] - 2026-09-01

First beta of 1.0.0. The scientific canvas is unchanged from 0.9.0; this release
is about the desktop application around it -- new data sources, map overlays, a
switchable chart slot, and a pass over the picker's layout.

### Added

- **The sounding window's streamwiseness slot is switchable.** Right-click it to
  choose between four charts instead of the one it always showed:

  | Chart | What it plots |
  | --- | --- |
  | Streamwiseness | unchanged, and still the default |
  | Storm-Relative Wind | storm-relative speed against height AGL |
  | θ / θe Profile | both traces, with the gap between them shaded |
  | Stepwise CIN & CAPE | CAPE and CIN for a parcel lifted from each level |

  The three new charts share one `HeightChartInset` base extracted from the
  streamwiseness chart's own drawing grammar -- title placement, dashed grid,
  rotated height axis, tinted fill, legend box, left border -- so they cannot
  drift apart from it or from each other. Each supplies only its data and its
  series. Axes scale to the sounding with rounded ticks rather than being fixed,
  because a chart that clips its own trace is worse than one with an unfamiliar
  axis.

  The slot is lazy. Setting a profile costs the visible chart only, so the
  stepwise CAPE chart -- which lifts a parcel per level and takes about
  three-quarters of a second -- is not computed unless it is actually opened,
  and is cached afterwards. It forwards the whole inset contract, so
  `sw.streamwiseness`, the deviant-vector toggle, and the profile refresh all
  keep addressing it as the single widget that column used to hold.

  Two upstream limitations had to be worked around to get the data. Upstream's
  `thermo.thetae` is scalar-only -- handed arrays it fails deep inside with
  `'float' object is not subscriptable` -- so it is applied per level. And
  `params.parcelx` needs virtual temperature, which this project's `Profile`
  does not publish, so every lift failed with `AttributeError: 'Profile' object
  has no attribute 'vtmp'`; the stepwise chart routes through the cached
  convective-oracle profile the derived module already builds, which also means
  its CAPE cannot disagree with the parcel values shown elsewhere in the window.

- **RRFS-A is selectable again, on a project-owned route.** All four domains had
  been withheld because no published file could complete the verified ground
  row. That was true of the file the previous adapter was looking at, and it is
  no longer the whole picture: RRFS splits each cycle into a pressure-level
  `prslev` product and a two-dimensional `2dfld` product, and the ground row
  lives in the second one. Pairing them produces a complete sounding, so the
  four domains are enabled and a fifth is added.

  Herbie cannot reach either file. Its `rrfs` template still points at the
  `noaa-rrfs-pds/rrfs_a/` prefix on AWS, which no longer carries operational
  output — the bucket now holds only retrospective, DESI, and sample
  collections, so `Herbie(...).grib` is `None` for every RRFS run — and its
  product list predates the split and rejects `2dfld` outright. RRFS is
  therefore the one product this project locates itself, in a new
  `sharpmod/rrfs_nomads.py`: it resolves the NOMADS release directory, parses
  the published wgrib2 `.idx` inventory, and pulls the selected GRIB messages
  over HTTP byte ranges through the existing shared transport. Nothing about
  decoding changes; only file location and inventory are project-owned, which is
  why these keys still require the GRIB runtime and still cache a grid-level
  dataset rather than becoming point providers.

  Every fact behind the route was measured against live inventories:

  | Domain | Grid | `prslev` file | Field plan | Ground file |
  | --- | --- | --- | --- | --- |
  | `rrfs-a` | 3 km CONUS | 596 MB | 338 MB | 14 MB |
  | `rrfs-a-alaska` | 3 km | 536 MB | ~305 MB | ~12 MB |
  | `rrfs-a-north-america` | 13 km | 312 MB | ~178 MB | ~6 MB |
  | `rrfs-a-puerto-rico` | 2.5 km | 51 MB | 29 MB | 1.2 MB |
  | `rrfs-a-hawaii` | 2.5 km | 21 MB | 13 MB | 0.4 MB |

  NOMADS publishes no spatial subsetting for RRFS: there is no `filter_*.pl`
  CGI, no OpenDAP dataset, and no pressure-level AWIPS subset, all three
  confirmed rather than assumed. A field plan therefore costs its full domain
  footprint. Three things make that acceptable. The payload is grid-level, not
  point-bound, so one transfer serves every point at that run and forecast hour.
  The transfer runs with eight range workers instead of the shared default of
  four, measured at 8.5 MB/s against 1.4 MB/s sequential, which puts a 3-km
  CONUS hour at about 35 seconds end to end. And the new 13-km
  `rrfs-a-north-america` domain covers CONUS for roughly half the bytes of the
  3-km domain, for callers who would rather trade resolution for time.

  Two smaller decisions are worth recording. The shared byte-range merge budget
  of a 2 MiB gap and 25 percent overhead is too loose here, because a field plan
  selects 270 of 675 messages and merging across those gaps re-reads whole
  unwanted ones: it cost 25 percent on a Hawaii plan and 24 MB on a CONUS plan.
  Tightening it to 512 KiB and 5 percent holds waste near one percent while
  still collapsing 270 messages into about 60 requests, comfortably more than
  the worker count. Separately, the two component subsets are deleted once they
  are concatenated, because keeping them would double a 3-km forecast hour to
  about 700 MB and let only four of them fill the default 3 GB cache budget,
  while buying nothing — pruning removes a whole model-hour entry, so a
  surviving component could never be reused alone. A small provenance sidecar
  beside the combined file records which fields were actually fetched, so a
  repeat request rebuilds its provenance truthfully and touches the network zero
  times instead of re-deriving a plan it would then have to re-download.

  The release directory is probed as `prod`, then `para`, then `v1.0`, and the
  winner is remembered for the process. RRFS reaches operational status at 12Z
  on 6 October 2026 and `prod` answers HTTP 403 until then, so this ordering
  migrates the route on implementation day with no code change, while a later
  removal of `para` still resolves because the full list stays available.

  **RRFS soundings have no vertical velocity.** It publishes DZDT and no VVEL,
  and although the shared field planner treats DZDT as a VVEL substitute, it is
  not one here: cfgrib decodes it as `wz`, geometric vertical velocity in m/s,
  while `Profile.omeg` is *pressure* vertical velocity in Pa/s with the opposite
  sign convention, and no decode path converts between them. Fetching it would
  add 45 messages — 37 MB on the 3-km domain — that no panel can read, and
  mapping it through unconverted would render inverted values two orders of
  magnitude too large. Those messages are not requested and omega reads as
  missing, the same call already made for Open-Meteo ICON. Absolute vorticity
  *is* fetched at all 45 levels, so NSTP computes; it was verified live at 2.17
  for Hilo and 2.46 for San Juan rather than reporting `--`.

- Added `rrfs-a-north-america`, the 13-km RRFS domain, aliased `rrfs-na`. It
  covers North America including all of CONUS for roughly half the transfer of
  the 3-km CONUS domain.

- Added map overlays: the picker maps can now host named, toggleable layers of
  geographic polygons above the basemap and below the station and point markers.
  Overlay geometry is decoded off the GUI thread into a frozen, Qt-free model
  with per-shape bounding boxes, so off-screen shapes are rejected without being
  projected, and one decoded layer can be shared between maps. Interior rings
  are honoured, which lets a category be filled exactly once instead of being
  blended with the categories stacked beneath it.
- Added **raster overlay support** to the picker maps, and with it the first
  image layer: a **live radar mosaic** from NOAA's MRMS products, on the Station
  Map and Forecast Model tabs. Composite reflectivity is the default, because
  the depth of a storm is the question a sounding is being drawn to
  investigate and base reflectivity would under-represent an elevated core;
  base reflectivity and enhanced echo tops are also selectable. Off by default,
  with an opacity slider.

  The imagery is served by NCEP's public GeoServer, which was chosen over the
  usual community NEXRAD mosaic for three reasons: it publishes true composite
  reflectivity rather than a mosaic of base reflectivity, it is the originating
  agency rather than a courtesy service that asks not to be leaned on, and it
  offers a plate-carrée projection that this application's own map transform can
  blit directly with no resampling. No credential is involved.

  Frames are requested at a **fixed continental extent** rather than at the
  map's current viewport. One request therefore serves every tab whichever way
  each is panned, panning and zooming cost nothing because only the image's
  corners are re-projected, and a frame stays locked to the basemap during the
  wheel-zoom preview. Only the visible portion of the frame is drawn, so zooming
  in does not scale the whole continent and then discard it.

  The frame is fetched at 1.9 km per pixel, against the source's own 1 km grid.
  An earlier draft asked for a quarter of those pixels and was visibly soft the
  moment the map was zoomed past a continental view. Magnification is
  nearest-neighbour rather than smoothed: interpolating a reflectivity field
  between data cells manufactures values the source never published, which is
  what reads as blur, so the overlay shows the cells that were actually
  measured. Shrinking is still smoothed, which keeps isolated cells from
  flickering as the map moves.

  Requests are made only while the overlay is switched on, at the source's own
  publication cadence of roughly two minutes and no faster, since polling ahead
  of publication returns the same pixels. A map looking somewhere outside the
  covered area says so instead of fetching a frame it could not draw. Changing
  opacity re-uses the frame already in hand and costs neither a request nor an
  image decode. A failed refresh leaves the previous frame on screen rather
  than blanking the map, and every frame is labelled with its own age and
  marked when it has outlived its refresh cycle, so an image that has quietly
  stopped updating cannot pass for a current one.

  Two failure modes specific to this kind of service are handled explicitly. A
  WMS reports errors as an XML document with a success status code, so payloads
  are identified by their own signature rather than by the response code, and
  the service's explanation is surfaced instead of the raw XML. And the WMS 1.3
  standard reversed the axis order of the usual latitude/longitude coordinate
  reference system, which would transpose the request and still return a
  plausible-looking image; the unambiguous longitude-first alternative is used
  instead.

  Overlay attribution is now drawn in the map legend. Every remote overlay has
  recorded its source since overlays were introduced, and none of them were
  crediting it on screen.
- Added the first overlay: the **time-aware SPC convective outlook**, available
  on the Station Map and Forecast Model tabs, with a selector for the
  categorical risk, the tornado, wind, and hail probabilities, or the Day 3
  total-severe probability. One hazard is shown at a time, as in SPC's own
  graphics, because the probability bands nest the way the categorical ones do
  and two hazards at once cannot be read. Areas that qualify the band beneath
  them are drawn hatched over it rather than as a solid wash that would hide it.
  Each product states which outlook days publish it, so a selection those days
  cannot reach reports that plainly instead of requesting products that do not
  exist.

  The overlay resolves the outlook that actually covers the selected valid time
  rather than simply fetching the latest one. SPC convective days run 12Z to
  12Z, so an overnight 06Z sounding is matched against the outlook issued the
  previous morning, and an 18Z sounding gets the 1630Z issuance in force at that
  hour rather than the later 2000Z update. Day 1 is preferred, falling back to
  Day 2 and Day 3 for forecast times whose Day 1 outlook has not been issued
  yet. The map legend names the product, states its validity window, and says so
  plainly when an attached outlook does not cover the selected time.

  The overlay is off by default and issues no network requests until enabled.
  Responses are size-bounded and fetched over verified HTTPS on a worker thread,
  never from the paint path.

  Request volume is bounded at four levels, so moving through times cannot turn
  into a request per selection: changes are debounced, so dragging a date field
  across forty days issues one request for the value it lands on rather than
  forty; a time already inside the loaded outlook's window issues none at all,
  which covers scrubbing forecast hours within a day; resolved outlooks and
  whole-day "nothing on file" verdicts are both cached, so revisiting a range
  already seen is free; and times before the service's 2020 GeoJSON archive or
  beyond Day 3 are answered locally without contacting SPC. A day's verdict is
  keyed by the set of products that existed when it was reached, so a newly
  issued outlook re-opens the question by itself. Transport and server errors
  are never cached as settled answers, so an outage does not suppress retries.
  Hiding the overlay keeps its geometry, making re-enabling free.

  Archived issuances are also cached on disk, so a case revisited in a later
  session costs nothing. Only archived products are stored, because those never
  change once published; the live endpoint advances through the day and a 404
  may become a real product later, so neither is persisted. The files are a few
  kilobytes each and the directory is capped by size and age. Set
  `SHARPMOD_OUTLOOK_CACHE=off` to disable it, or to a path to relocate it;
  `SHARPMOD_OUTLOOK_CACHE_MB` and `SHARPMOD_OUTLOOK_CACHE_DAYS` adjust the caps.
  A damaged or unwritable cache degrades to in-memory behaviour rather than
  failing.

  The outlook on screen is replaced whenever a different one now applies, which
  takes more than checking that the displayed product still covers the selected
  time — it almost always will. Every issuance of a convective day expires at
  the same 12Z, so the 1630Z outlook still covers 00Z the next morning even
  though the 2000Z update has superseded it for that hour; and a Day 3 outlook's
  window still contains the target long after the Day 1 for the same day has
  been issued. So each result records the ordered list of products that produced
  it, re-derived whenever the selection changes and every five minutes
  otherwise. Stepping forecast hours moves to the issuance in force at each
  hour, a target day advancing from Day 3 to Day 2 to Day 1 brings the overlay
  with it, and a hazard that publishes nothing for Day 3 appears by itself once
  the target becomes Day 2. Re-deriving the list is arithmetic, so hours that
  share an issuance still cost no request.

- Added the convective outlook to the **locator inset on the hodograph**, so an
  open sounding shows the risk at its own location and valid time without going
  back to the picker. The inset spans well under two degrees, so it is usually
  filled entirely by one category and a colour wash alone could not say which;
  a small chip names the category covering the sounding's exact point, resolved
  by an odd-even containment test that reads holes correctly and so reports the
  most severe area that actually applies.

  The inset is painted from inside a vendored widget's render pass, which
  receives nothing but the widget and must never touch the network — an
  unreachable service would otherwise stall a hodograph repaint, and that pass
  re-runs continuously while a window is resized. Overlays therefore travel with
  the sounding as profile-collection metadata: the viewer fetches on a worker
  thread when a sounding opens, attaches the result, and asks the hodographs to
  repaint. The paint path only ever reads what is already attached, and a
  regression test asserts it makes no network calls.

  Layers are matched to the sounding's own valid time, since one window can hold
  several profiles at different times and switch focus between them; a layer that
  does not cover the focused profile draws nothing rather than something wrong.
  Soundings outside the forecast area skip the request entirely.

  The inset follows the hazard selected in the picker, so opening a sounding
  while looking at the tornado probability keeps showing that hazard rather than
  reverting to the categorical outlook. Two tabs own an overlay, and the one in
  front decides: fetching from the Forecast Model tab uses that tab's hazard even
  when the Station Map tab also has an overlay switched on. Tabs that host no
  overlay of their own fall back to whichever is configured, preferring an
  enabled one.

  The seam is generic rather than outlook-specific: layers are keyed by product
  and replace only their own key, so a forecast-model product can be attached
  alongside the outlook later without touching the paint path.
- Labelled the hazard on the probability overlays. SPC publishes a probability
  as a bare decimal, so a legend that read `0.05` said neither that it was five
  percent nor whether it measured tornado, wind, or hail. Bands now read `5%`,
  the first legend swatch carries the hazard (`HAIL 5%`), and the locator badge
  — the only overlay text the inset has room for — names it in full, as in
  `TOR 15% CIG2`. A hatched area is reported as a qualifier on the band rather
  than in place of it: it deliberately outranks every band so that it paints on
  top, so answering with it alone would have dropped the probability the point
  actually sits in.
- Added SPC's **Conditional Intensity Groups**, which replaced the binary
  significant-severe area from the 1630Z Day 1 outlook on 3 March 2026. Where
  the old area only said "significant severe possible", these grade how strong
  the hazard could become if it occurs: tornado and wind publish three levels,
  hail and the Day 3 total severe two. Tornado CIG1 is a reasonable maximum of
  EF2, CIG2 of EF3, CIG3 of EF4+; wind runs 65, 73, and 82 knots; hail 2 and
  3.5 inches.

  SPC distinguishes the levels by pattern alone — every level publishes the same
  grey fill — so the pattern carries the data and is drawn as one family of
  increasing density: CIG1 a broken diagonal, CIG2 the same diagonal unbroken,
  CIG3 a diagonal cross. The map legend and the hodograph's locator inset use
  the same textures as the map, defined once so the two cannot drift, and the
  locator badge names the level rather than only the presence of a qualifier.

  The label is the only usable key for these areas. Colour cannot separate them,
  and `DN` collides with the probability scale, since CIG1 and the tornado 2%
  band are both `DN=2`. Levels rank above every probability band so a qualifier
  paints over the band it annotates, and above each other so a point inside CIG2
  reports CIG2 rather than the CIG1 area surrounding it.

  Outlooks issued before the change carry the old ungraded `SIGN` area instead.
  The archive read here reaches back to 2020, so both forms are decoded: `SIGN`
  keeps the single diagonal it was always drawn with, and is reported without a
  level, since claiming one would assert an intensity SPC never published for it.
- Added the **Day 3 total-severe probability** as its own product. Day 3 does not
  publish the individual tornado, wind, and hail probabilities; it publishes one
  combined probability with its own probability-to-category conversion, and it
  is where Day 3's intensity groups live. Without it a Day 3 selection could only
  show the categorical risk. It is offered as a separate entry rather than
  substituted for a hazard the day does not carry, because it measures a
  different quantity. Wind's 75% and 90% bands, added by SPC in the same change,
  are also recognised.
- Added **DWD ICON Global at 11 km through Open-Meteo** as a new forecast-model
  route, selectable as `icon`. ICON has never been reachable here: the installed
  Herbie has no loader for it, because DWD publishes split variables on native
  model levels and an icosahedral grid. This route needs no GRIB runtime at all,
  so `icon` now resolves instead of explaining why it cannot. Nothing resolved
  that name before, so no existing command or saved session changes meaning, and
  `ecmwf`, `ifs`, and `aifs` still point at the built-in routes they always did.

  Hours follow DWD's own cadence rather than the provider's: hourly to F078 and
  three-hourly after it, reaching F180 from 00Z and 12Z and F120 from 06Z and
  18Z. Open-Meteo will interpolate the later gaps back to hourly, but those
  values are not model output, so they are not offered.

  One sounding is one request. All 65 hourly variables — five fields across the
  twelve pressure levels from 1000 to 100 hPa that this model actually
  publishes, plus the five surface fields — travel together, because a request
  per level would multiply a user's metered calls twelvefold for no benefit. The
  level list is measured, not taken from the schema: Open-Meteo advertises the
  same twenty-six levels for every model and no model fills more than twelve, so
  asking for the rest would buy nothing and still be billed. Availability is
  answered from a static manifest rather than by probing, so changing a
  selection costs nothing; the run is confirmed when the sounding is fetched.

  The ground row is derived from the model's own geopotential-height profile at
  the reported surface pressure, not from the provider's terrain elevation. The
  two come from different datasets and can disagree: a reported 142 m sat above
  the 1000 hPa geopotential height of 110.9 m, which made height non-monotonic
  and failed quality control. Interpolating the model's own profile is
  self-consistent, and it interpolates between bracketing levels so high terrain
  stays accurate — a 700 hPa surface resolves to within a metre of the
  standard-atmosphere height.

  Vertical velocity is deliberately not carried. Open-Meteo publishes it as a
  geometric velocity in m/s while this format's `omeg` field is a pressure
  velocity, so passing one through as the other would be wrong; the field is left
  missing and one variable per level is saved.

  Requests are made from the user's own machine against their own allowance.
  There is no relay, no shared credential, and no key anywhere in the repository
  or package. Free access needs no key at all. A paid subscription is used by
  setting `SHARPMOD_OPENMETEO_API_KEY` locally, and that key is attached only
  after the exact official customer host is re-checked at the point the request
  leaves; it is scrubbed from error messages, which matters because the HTTP
  library embeds full request URLs in its own exceptions, and it never reaches a
  sidecar, cache entry, or log. Data is attributed to Open-Meteo under CC BY 4.0
  and to Deutscher Wetterdienst as the originating centre.

  Only ICON Global is enabled, and every excluded identifier is listed with its
  reason rather than being quietly absent. Combined "best match" and "seamless"
  products cannot name the model that produced a value, and ensemble means are
  not physically consistent profiles.

  **ECMWF IFS is not among the available models, despite being the obvious thing
  to reach for.** A live audit of twenty-seven identifiers found that Open-Meteo
  serves ECMWF IFS without any pressure-level fields. The failure looks like
  success: the run resolves, every surface variable arrives, and the elevation is
  reported, yet all five pressure families return zero levels, so no sounding can
  be built. The same audit found the advertised level ladders to be far more
  optimistic than reality across the board, which is why each model now carries a
  measured ladder. Twelve identifiers were confirmed usable; the eleven that
  publish no pressure data are mostly convection-allowing models. Three answered
  with a body that was not JSON and are withheld until that is understood.
- Added a UTC clock to the top-right corner of the picker's menu bar, showing
  the date and time to the second and the four-digit Zulu group beside it, as in
  `UTC 2026-08-30 02:57:34 · 0257Z`. Every run, cycle, and valid time in this
  application is UTC while the operating system clock is not, so the conversion
  was being made in the user's head on every selection. The Zulu group is
  spelled out because that is the form the cycle and forecast-hour fields take.
  Monospaced, so its width does not twitch as the digits change, and its timer
  stops with the window.

### Changed

- **Version is now 1.0.0-beta1**, spelled that way deliberately. Semver rejects
  `1.0.0b1`, PEP 440 needs a pre-release marker, and the Rust extension exposes
  `CARGO_PKG_VERSION` verbatim while a test asserts it equals the Python
  package's version. `1.0.0-beta1` is legal in both grammars, so one literal
  string satisfies the crate, the package, and that equality check; the built
  wheel normalizes to `1.0.0b1`, which sorts before `1.0.0` as a pre-release
  must. Bumping the crate also required refreshing `Cargo.lock`, since the
  rebuild runs `--locked` and the lock still recorded the old version.

- Raised the eccodes floor to **2.48.0** and the maturin floor to **1.15.0**, and
  pinned ruff to **0.16.4**. The eccodes bump is the only one that touches
  decoding, so it was verified rather than assumed: a full RRFS extract under
  2.48.0 produced byte-identical output to 2.47.0 -- same 46 levels, same
  surface pressure, temperature and dewpoint, same surface relative vorticity.
  Both of CI's ruff invocations are clean on 0.16.4.

- **The picker's control rails are one design again, and the forecast panel no
  longer scrolls on a maximized window.** Its rail needed 1267 px of a 973 px
  viewport, so the point and fetch controls sat below the fold on every screen.
  It now measures 867 px and fits with room to spare, while still scrolling when
  the window is genuinely too short -- at 1600x900 and below -- which is what the
  scroll area is for.

  | Rail | Before | After |
  | --- | --- | --- |
  | Forecast Model | 1267 px (scrolled) | 867 px |
  | Station Map | 941 px | 659 px |
  | Reanalysis (ERA5) | 690 px | 566 px |

  Nothing was removed to get there. The height came from four things that were
  wrong on their own terms:

  - **Every card was padded twice.** The style sheet already pads a card, and
    each card's inner layout added its own default margin inside that. Only the
    two availability cards had ever zeroed it, which is why they alone looked
    tight. Fixing it in the shared builders recovered about 18 px per card.
  - **The overlay cards each held a single switch.** The product and opacity
    controls of an overlay that is switched off cannot affect anything, so they
    now appear with the overlay instead of holding the card open. Both
    controllers then fit in one "Map overlays" card rather than two mostly empty
    ones.
  - **The ensemble member field was always shown, disabled.** A member is
    meaningless for HRRR or RRFS, so the card is hidden for deterministic
    models rather than present and dead.
  - **A hardcoded 210 px floor** on the run/valid-time card padded it well past
    its own contents, and the list of withheld models held three word-wrapped
    lines open at the bottom of the rail to say something that belongs on the
    model chooser's tooltip.

- **Combo boxes look like combo boxes again.** The style sheet restyled the
  drop-down sub-control but supplied no arrow image for it, and giving that
  sub-control any property makes Qt paint it from the style sheet instead of
  from the style. The arrow therefore vanished everywhere: the model, region,
  cycle, forecast, and overlay-product menus were indistinguishable from
  read-only text fields, while the date edit beside them kept its arrow. The
  rule is gone, so Fusion draws a palette-aware arrow again.

- **The three source panels now agree with each other.** They had each
  hand-rolled their own cards and grids, so the same control differed by tab.
  Two shared builders and a shared row helper replace that, and with them:
  one label-column width so every field starts at the same x down the whole
  rail rather than stepping in and out; "Region" and "Reset" everywhere
  (the station map said "Map area" and "Reset view"); "Cycle:" and "Town:"
  everywhere; the same inline placement and label for "Most recent" (ERA5 had a
  full-width "Latest likely available", with the ERA5 publication lag moved to
  its tooltip); tooltips on all three zoom buttons; and the same zeroed rail
  margins on the ERA5 panel, which was the only one still inset. The station
  map's selection line, the one ungrouped control in any rail, now shares a
  "Selected station" card with the availability it describes.

  The Census/OpenStreetMap credit for town lookups stays visible rather than
  moving to a tooltip, since OpenStreetMap's licence asks for attribution where
  the data is shown; it is just worded to fit one line instead of three.

### Fixed

- **The hodograph's `RM` and `LM` labels no longer sit on an opaque plate.**
  Upstream positions those two labels with rectangles its own comment calls "the
  invisible rectangles", and tries to hide them by setting an alpha-zero *pen*.
  It never clears the *brush*, so the rectangles were filled with whatever brush
  the previous draw call happened to leave active -- painting a solid block over
  the hodograph rings and traces behind each label. The two `drawRect` calls are
  now suppressed, which is what upstream intended; the text is drawn from the
  same rectangles and is unaffected.

  The same block also does `color = self.bg_color` followed by
  `color.setAlpha(0)`. That is not a copy: it mutates the widget's own
  background colour in place and left its alpha at zero for everything drawn
  afterwards. The alpha is now restored when the call returns.

- **The Skew-T's `SFC` label is back.** The effective-inflow label refit in this
  release had dropped `TextDontClip` and left clipping enabled around the bottom
  label. That label sits *below* the inflow layer's lower line, which for a
  surface-based layer is at or under the plot's bottom edge, so it was being
  clipped away entirely -- upstream lifts clipping for exactly that draw, and
  now so does the refit.

- **The UTC clock no longer renders as `JTC`.** The label was created empty and
  filled by a timer, but a menu bar sizes its corner widget from the size hint
  the widget had when it was attached -- so it stayed too narrow, and because the
  text is right-aligned the overflow was clipped off its *left* edge. It is now
  built from a full-width sample and pinned to that width.

  The same label was also losing its monospaced face: a style-sheet
  `font-family` beats `setFont`, so the base chrome rule kept putting the
  proportional UI font back, and the "does not twitch as the digits change"
  promise was not being kept. It now carries the numeric object name the style
  sheet keys the tabular family on.

- **RRFS no longer advertises 20 cycles that cannot produce a sounding.** It was
  configured for all 24 hourly cycles, with the off-hour ones advertising
  F000-F018 and the synoptic ones F000-F084. Live inventories show the off-hour
  cycles publish a sub-hourly two-dimensional product and *no pressure levels at
  all*, so they carry no sounding at any forecast hour rather than a shorter one.
  The cycle list is now `(0, 6, 12, 18)` and the RRFS forecast-hour trimming rule
  is gone, since every remaining cycle publishes the full F000-F084 hourly range.
  This also corrects `--probe --lookback-cycles`, which was stepping back one
  hour at a time through cycles that do not exist; it now walks the real ones.

- Fixed NSTP reporting missing for every rendered sounding. The Non-Supercell
  Tornado Parameter needs surface relative vorticity, which is a horizontal
  derivative of the wind field and so cannot be recovered from a single sounding
  column — it is read from neighbouring grid points at extraction time and
  carried along with the profile. The extractors were supplying it and the
  formula was computing correctly, but the value was being dropped in transit.

  The vendored profile copy rebuilds a profile from a fixed whitelist of arrays
  and re-attaches only the storm-motion vectors, discarding every other
  attribute. A profile collection re-copies its profiles whenever the target
  type changes, and selecting the accelerated parcel path is exactly such a
  change — so the vorticity was stripped the moment the renderer chose it. The
  same sounding computed NSTP correctly outside the renderer, which made it look
  like a broken formula rather than a lost input. The accelerated profile now
  carries these source-supplied surface scalars across a copy.

  Also stopped an optional enrichment from being able to discard a good decode.
  The wind-stencil estimate, used only when a model publishes no vorticity field
  at all, raises when it cannot produce a value, and it shared a `try` block with
  the primary GRIB decode. Its failure therefore threw away a complete profile
  and silently re-derived everything through the slower cfgrib/xarray path,
  recording a different backend in the sidecar. The enrichment is now attempted
  on its own, after the decode has succeeded, so a failed estimate costs only
  NSTP instead of the whole fast path.

  This is a narrow trade rather than a pure win: the discarded-decode behaviour
  did incidentally reach the xarray path's own stencil, which is a separate
  implementation and could have succeeded where the direct one failed. It is an
  acceptable trade because every GRIB-backed model here requests either `ABSV` or
  `vo`, so vorticity is resolved from a published field and the stencil is a
  safety net that should not normally be reached.

- Fixed the Skew-T's effective-inflow-layer and maximum-lapse-rate labels
  punching opaque rectangles out of the chart behind them. Each was drawn onto a
  plate filled with the plot's own background colour, so the plate added no
  legibility the background had not already provided while breaking every
  isotherm, dry adiabat, and mixing-ratio line that passed behind the text. The
  labels now sit directly on the chart and the linework runs through unbroken.

  The lapse-rate label comes from vendored code, so rather than restate the
  method — and risk drifting from its colour tiers and geometry — the original
  runs against a painter that forwards everything except the rectangle fill.

- Fixed the cycle lists running oldest to newest, which put the freshest run
  furthest from the cursor. An hourly model publishes 24 cycles, so the newest
  sat off the bottom of a scrolling list while 00Z — by then most of a day stale
  — was the first entry. Every cycle selector now lists the newest first, the
  hourly forecast-model one and the three-hourly observed ones alike.

  The cycle still selected by default is the same one as before: the most recent
  that has come round today. It is now looked up by hour rather than by position
  in the list, because position no longer tracks the clock. Every cycle each
  model publishes is still offered, since a past date needs all of them, and the
  availability check continues to report when a specific cycle is not out yet.

- Fixed every entry in the overlay's product selector claiming the same outlook
  days regardless of the selection. The day range was written once when the
  selector was built, from the days each product publishes, so a Day 2 or Day 3
  selection still read `Tornado probability (Day 1–2)` and looked like a
  statement about the day on screen. Each entry now names the day the product
  would actually resolve to, and states which days publish it only when the
  selection reaches none of them.

  The day is asked of the resolver that performs the fetch rather than derived
  from the date, so the two cannot disagree. Availability does not follow from
  the date alone: a hazard with no Day 3 product becomes reachable the moment
  that convective day's Day 2 outlook is published, which happens partway
  through the span the arithmetic still calls Day 3. Entries also refresh as the
  clock advances, since a selection moves from Day 3 to Day 2 to Day 1 while the
  window sits open. Resolving a day is arithmetic over candidate URLs, so
  restating the entries costs no requests.
- Fixed the sounding window's HD and UHD image exports being visibly softer than
  `sharpmod-render` output at identical pixel dimensions. Every scientific panel
  paints into a persistent bitmap cache and blits it, and the command-line
  renderer composes its whole window with those caches allocated at the export
  density, so text is rasterized once at final size. The interactive window is
  composed at screen density, so exporting it enlarged caches that had already
  been rasterized — smoothly, which is precisely what made it look soft.

  The export now re-rasterizes those caches at the target density first.
  Measured on the same sounding at 3260x2198, as the share of inked pixels
  sitting at mid-tone (a crisp edge ramps over about one pixel, a stretched one
  over several, so lower is sharper): the command line scores 0.5074, the export
  scored 0.7417 before this change and scores 0.5078 after, with the number of
  inked pixels landing within 0.1% of the command line's. A 46% gap closes to
  0.1%.

  Rebuilding runs each panel's background pass, snapshots it where the panel
  keeps a background cache, then runs its data pass. It deliberately does not
  call ``clearData``: that is a reset for when the profile changes, and most of
  these panels keep no background snapshot for it to restore from, so it simply
  allocates a blank cache. Calling it between the two passes discarded
  everything the background pass had drawn, leaving HD and UHD exports without
  axes, tick labels, titles, or legends, and in some cases without a whole panel
  — the effective-layer STP box plots among them.

  Only the caches are rebuilt, and the originals are restored afterwards, so
  exporting leaves the window on screen byte-identical and does not disturb the
  hodograph centring or skew-T zoom the user has set — the widgets' own
  initialisation, which would recompute both, is deliberately not re-run. Output
  dimensions are unchanged in all three modes, and lossless export is untouched
  because at 1x there is nothing to enlarge.
- Fixed the SPC outlook overlay keeping an earlier issuance after the selected
  forecast hour moved past a later one. Stepping a forecast hour from 18Z to 00Z
  stays inside one convective day and can reach exactly the same set of
  published products, so the overlay saw nothing new available and held the
  1630Z outlook when the 2000Z update was the one in force. The staleness check
  now compares the ordered resolution rather than the set of available products,
  since the ordering is what selects between issuances that are all equally
  available.
- Renamed the issuance in the overlay caption from, for example, `Day 1 1630Z`
  to `Day 1 · 1630Z issuance`, and the map legend now states whether the
  selected time falls inside the outlook instead of only warning when it does
  not. An SPC convective day runs 12Z to 12Z, so a sounding valid 00Z is
  correctly matched to the previous calendar day's outlook; seeing the two dates
  differ with nothing on screen to explain it read as a fault.
- Fixed the date-picker calendar popup, which showed an ellipsis in place of
  most day numbers and offered days from the neighbouring months. A
  `QCalendarWidget` is a `QTableView` internally, so the chrome style sheet's
  generic item padding also applied to its day cells and left too little room
  for two digits, at which point the item delegate elided them. The day cells
  are now painted directly, which removes the elision and lets days outside the
  month on show be left blank; the week-number column is dropped, returning its
  width to the day columns, and the weekday header uses single letters so it
  cannot elide either. Selection, the weekend tint, and any configured date
  range are unchanged.

## [0.9.0] - 2026-08-28

A redesign of the desktop application's interface. The scientific canvas — the
Skew-T, hodograph, and index panels — is deliberately untouched: its geometry
and colours are unchanged, and `sharpmod-render` produces byte-comparable
output. Everything described here is the surrounding application.

### Added

- Introduced a design token layer as the single source of truth for the
  interface: spacing and radius scales, control heights, a type ramp, three
  chrome themes (neutral dark, warm light, protanopia-safe dark), paired map
  palettes, and a generated style sheet. Colours, spacing, and control sizes are
  now named roles rather than literals repeated at each call site.
- Bundled Space Grotesk and JetBrains Mono for the interface and registered them
  at startup, so the typography is identical in the frozen executable instead of
  falling back to whatever the platform substitutes.
- Added user-controlled zoom to the sounding viewer: `Ctrl`+mouse wheel zooms
  about the cursor, middle-button drag pans, and a toolbar carries fit / actual
  size / step controls plus a continuous 20–400% slider and a percentage
  readout. `Ctrl+0` fits, `Ctrl+1` is actual size, `Ctrl+plus` and `Ctrl+minus`
  step. Plain wheel still reaches the canvas, which uses it for its own zoom.
- Added a "Sounding Panel" sidebar to the viewer (`Ctrl+B`) that lists every
  loaded sounding and marks which one is focused, so switching between them is
  one click instead of a walk through `Profiles` → a per-sounding submenu →
  `Focus`. It also exposes ensemble member selection, which previously had no
  on-screen control at all, and a shortcut to the source and quality report.
  The panel occupies horizontal space the sounding cannot use, so it does not
  shrink the plot.
- Replaced the picker's five-tab strip with a left navigation rail, which no
  longer truncates the longer source names.
- Added a live palette preview to Preferences → Colors, which previously showed
  an empty area in released builds.
- Added full screen on **`F11`** to both the picker and the sounding window, with
  `Escape` to leave and a **View → Full Screen** entry. It earns its place in the
  sounding window: the fit is limited by height, so the title bar and taskbar it
  reclaims make the sounding about 8% larger on a 1080p display. Leaving full
  screen returns a maximized window to maximized rather than dropping it to its
  small floating size.
- Gave the sounding window a **Help** menu, with the full interaction guide on
  `F1` and a switch to bring back the tips strip along the top. The window
  previously had no Help menu: the guide could only be opened from a button on
  that strip, and the strip's dismiss button is remembered between sessions, so
  closing it removed the only route to the guide permanently.

### Changed

- Applied one theme across the whole application, so the picker and every
  sounding window share a single visual language. Opening a sounding no longer
  jumps from dark interface chrome to light.
- Rebuilt the colour ramps as neutral graphite and warm paper. Every surface,
  border, and text role was previously tinted blue — the default dark ramp
  shipped by most interface frameworks — which both looked generic and competed
  with the canvas, where saturated colour carries meaning. Chrome now holds
  almost no colour of its own, and the accent is a muted steel blue rather than
  a bright primary.
- Restyled the station and point-selection maps to neutral terrain. The
  landmass, borders, coastline, model-domain outline, and station markers were
  all shades of navy, so nothing separated the map from the data drawn on it.
  Terrain is now neutral and the overlays keep their colour: red for an
  available station, amber for the current selection, cyan for a saved location,
  blue for the model domain. Marker meanings are unchanged.
- Made the availability indicator follow the theme instead of painting fixed
  colours, and moved the "checking" state from amber to blue — it reports
  progress, not a problem.
- Stopped busy states overwriting button labels, so a button that has been
  renamed keeps its name while it works.
- Replaced the interface's inline style sheets with semantic roles. Inline
  styles blocked the application-wide theme from reaching those widgets, which
  is why parts of the interface stayed unthemed.
- The sounding parameter guide is now part of the repository. It documents every
  displayed index — formula, the clamps applied in code, colour thresholds, and
  literature citation — along with which module owns each calculation, since the
  classic SPC composites come from vendored upstream while this fork adds ECAPE,
  the hazard classifier, and the kinematics. It had been excluded as a stale
  local copy.
- Moved `hrrr_extract.py` from the repository root to `scripts/`. It is a
  hardcoded one-off development script, not an entry point, and sitting beside
  `pyproject.toml` implied otherwise; its docstring now says so and points at
  `model-extract`, which is the supported route and merges the verified surface
  row this script never fetched. Behaviour is unchanged.

### Fixed

- Reclaimed the empty bands either side of the sounding when the viewer is
  maximized. On a 1920x1080 screen the fit is limited by height, which left
  about 459 pixels of unused width; the sidebar now occupies that space at no
  cost to the plot's scale.
- Rewrote the interaction guide's account of zooming, and made the guide window
  scrollable and screen-sized. Zooming had a single line — "zoom the Skew-T or
  hodograph" — which gave no direction, did not say that zooming out stops at the
  normal view, and did not distinguish zooming one panel from zooming the whole
  image on the same gesture. The guide also grew taller than a 1080p screen with
  no way to scroll, because it was laid out as a message box.
- Restored mouse-wheel zoom on the Skew-T and hodograph for laptop trackpads.
  The panels take their zoom from the wheel's angular delta and expect the
  discrete notches a mouse wheel sends. A precision trackpad sends neither:
  every event after the first in a gesture is marked as a continuation, and
  those were discarded before reaching the panel, while events reporting only a
  pixel distance carried nothing the zoom could read. Scroll is now translated
  for the panels, so a trackpad zooms smoothly and a wheel behaves as before.
  Zoom also now centres exactly on the pointer.
- Stopped fit-to-window cutting off the bottom of the sounding. The sounding
  was placed into the scaling view still carrying the vertical offset it had as
  the window's central widget, which pushed its lowest rows — the lapse rates,
  Corfidi vectors, and significant-tornado plot — below the region the fit
  covered. Because fitting hides the scrollbars, there was no way to reach them
  and no sign they existed.
- Stopped the sidebar cropping the sounding at actual size. The panel was wide
  enough to push the viewport below the sounding's own width, so the
  pressure-axis labels were cut off the left edge at 100% — the one view that is
  pixel-exact, since the sounding is drawn at that size and any other scale is
  resampled. The panel is now sized so 100% shows the full width, leaving only a
  short vertical scroll to the lower panels.
- Set the source and quality report in a fixed-width face and stopped it
  wrapping. It was rendered in the proportional interface font, which left every
  value column ragged, and wrapped at the panel width, which broke long data
  URLs and file paths mid-path. The window is also larger, so the whole report
  is visible without scrolling.
- Corrected interface contrast against WCAG AA. Control outlines sat at 1.65:1
  against the darkest surface, effectively invisible, and are now 3.58:1;
  tertiary text moved from 4.06:1 to 4.86:1. Every text and control-boundary
  pair is checked against its threshold in all three themes.
- Fixed the map falling back to a platform font, which silently substituted a
  different face for every label on the map.
- Fixed the picker's control rail clipping the widest panel's contents.
- Fixed an intermittent crash when quitting the application. Menu and toolbar
  handlers in the sounding window held a strong reference back to the window
  they belonged to, forming a cycle that Qt keeps outside Python's reach. The
  window then survived until the interpreter shut down, by which point the
  underlying object was already gone, and releasing it was an invalid memory
  access. It struck in roughly 4 of 10 runs, left nothing in the log, and
  affected every window with a tips strip, every forecast sounding through the
  playback toolbar, and the preferences dialog. All such handlers now hold their
  window weakly, and a test rejects any new handler that does not.
- Restored Ctrl+scroll zoom of the whole sounding on laptop trackpads. It read
  only the wheel's angular delta, which a precision trackpad leaves empty, so
  the gesture the guide documents did nothing at all — and because the event was
  still marked as handled, nothing else could act on it either. Zooming one
  panel had already been fixed for these devices; zooming the whole image had
  not.
- Fixed the sounding window sizing itself as though it had no toolbars. Only the
  menu bar was counted, so on some screens the window opened taller than the
  work area, and — because the same measurement decides whether the sounding
  fits at 1:1 — it could open in the non-zoomable view with every zoom control
  greyed out and a message claiming the sounding already fitted, while the lower
  index rows needed scrolling to reach.
- Fixed dismissing the tips strip with its own close button leaving the Help
  menu's "Show Interaction Tips" entry ticked, so bringing the strip back took
  two clicks.
- Fixed the forecast playback dialog's summary line keeping dark-theme colours
  on the light theme, where its validation message was pale grey on white.
- Fixed the sounding viewer retaining a window after it was closed when the new
  sidebar was present.
- Fixed the interaction guide and the source and quality report accumulating a
  window for every time they were opened. Both were kept alive by the sounding
  window rather than released on close, so repeatedly consulting the guide —
  which is expected while learning the zoom gestures — steadily grew the
  application's memory use.
- Fixed the sounding window opening narrower than it should when the sidebar is
  present, which briefly squeezed the plot before it settled. The width
  reserved for the panel was measured with a test that is never true before the
  window is first shown, so nothing was reserved.
- Fixed the Help menu's "Show Interaction Tips" entry opening unticked while the
  tips strip was visible, which made the first click do nothing and dismissing
  the strip take two.
- Fixed the surround immediately around the sounding keeping the previous
  theme's colour when the colour style was changed with a sounding open.
- Brightened the map's degree labels and state borders, which were close enough
  to the landmass to be hard to read.

### Removed

- Removed Windows code signing and its policy. The certificate requirements were
  not going to be met, so the release workflow no longer carries a signing
  provider, `signtool` step, SignPath submission, or signing-state output, and
  the policy document and SignPath artifact configuration are gone rather than
  left describing a process that never runs. Downloads are still verifiable: the
  release publishes `SHA256SUMS.txt` and GitHub build provenance, and the release
  notes and bundled README now say plainly that the executables are unsigned so
  SmartScreen may warn on first launch.
- Removed roughly 120 lines of dead hardcoded style sheets left behind when the
  design-token layer replaced them; both constants were defined and never read.


## [0.8.2] - 2026-08-23

### Fixed

- Restored observed-sounding display from the availability cache by preserving
  the legacy SHARPpy profile metadata required when a raw profile is promoted
  for the interactive viewer. This fixes the `Fetched, but could not display:
  'location'` failure reported for WBGB / station 96441.
- Disabled CDS logging and tqdm output only when the process has no writable
  standard-error stream, preventing ERA5 downloads in the windowed Windows app
  from failing with `NoneType` / `write` after retrieval succeeds.
- Restored every supported local sounding type to the native Open File dialog
  and normalized archive/BUFKIT metadata before adding a second sounding, which
  prevents the viewer from crashing on profiles without explicit model-run
  metadata.
- Made image and text export names follow the sounding currently focused in a
  multi-sounding viewer instead of remaining tied to the first opened profile.
- Preserved forecast classification when an SPC text sounding is paired with a
  generated metadata sidecar, so forecast profiles are not presented as
  observations.

### Changed

- Updated the locked release toolchain to setuptools 84.0.0, wheel 0.48.0,
  PySide6 6.11.2, PyInstaller 6.22.2, and Ruff 0.16.3, incorporating the six
  open dependency/action bump pull requests into one tested patch candidate.
- Updated the pinned SignPath submission action from 2.2 to 2.3.
- Removed the retired experimental forecast subsystem, including its UI
  readout, optional live fetch, offline research tooling, archived datasets,
  and cloud-batch scaffolding.

## [0.8.1] - 2026-08-10

### Fixed

- Reduced Windows first-window time by lazily constructing inactive picker
  tabs, deferring model-cache imports and pruning, importing the analysis stack
  only when a sounding opens, and sharing immutable basemap geometry.
- Reused a successful observed-sounding availability download when Generate is
  pressed instead of fetching and decoding the same profile twice.
- Deleted ordinary sounding viewers when closed, released picker references,
  and collected their Python widget cycles on the next event-loop turn so
  repeated open/close sessions no longer retain one viewer heap per cycle.
- Hardened Windows packaging so source, bundled Python metadata, Rust metadata,
  frozen runtime, and PE file/product versions must agree; official builds now
  reject stale editable metadata and optionally Authenticode-sign when both
  certificate secrets are configured.
- Made the faster one-folder ZIP the prominently labeled recommended Windows
  download while retaining the one-file build as an explicitly slower portable
  option, with signing state recorded in the release manifest.
- Made model downloads and GUI availability checks cancellation-aware and
  bounded, kept stale availability probes single-flight, corrected download
  progress, and disconnected closed sounding windows from live preference
  updates.
- Updated the locked release toolchain to pip 26.2.1, Ruff 0.16.1, and PyO3
  0.29.2, while keeping workflow bootstrap pins sourced from the release
  constraints so patch updates cannot make the release build self-conflicting.

## [0.8.0] - 2026-08-07

### Added

- Added checked JUnit performance budgets and JSON timing artifacts, bounded
  pytest-xdist lanes with one Qt/render worker group, a 3.11/3.12 compatibility
  smoke, one Python 3.13 coverage lane, one full 100-200-example property lane,
  and an exact non-parallel release gate.

### Fixed

- Bounded the 1 hPa layer-mean sampling by the layer it is asked for. Both
  `mean_wind` and `mean_wind_npw` built their sample pressures with
  `arange(pbot, ptop + dp, dp)`, which takes one step **past** the layer top
  whenever the layer depth is not a whole number of hectopascals. When that
  overshoot left the reported profile the sample interpolated to `MISSING` and
  was silently dropped, so the layer mean depended on where the fixed increment
  happened to fall rather than on the requested layer. The samples now end
  exactly at `ptop`, so the integration is bounded by `[pbot, ptop]` and never
  relies on extrapolating outside the profile.

  This is a real error, not a rounding difference: when the layer top *is* the
  profile's top level, the dropped sample removed the top wind from the mean
  entirely. MEASURED on the profile that exposed it, a 33-level sounding whose
  SFC-6 km layer is calm except at its 6 km top, the SFC-6 km non-pressure-weighted
  mean wind moved from `(-0.606, -2.719)` to `(-0.724, -2.850)` kt, which shifted
  the Bunkers right-mover motion by `0.18` kt and SFC-500 m SRH by
  `1.01 m^2/s^2` -- enough to disagree with upstream SHARPpy beyond the
  documented 1% tolerance. Agreement improved from `1.0142` to
  `0.000175 m^2/s^2`, roughly 5800x. Real soundings extend well past 6 km, so
  there the only change is the position of the final sample by at most 1 hPa.

  Fixed identically in the Python path and in the Rust `pressure_samples`
  backend so the two stay in parity, with the invariant pinned by tests on both
  sides. A whole-hectopascal layer keeps its historical sample set exactly.

  The property test that caught this now also compares the SRH **integration**
  on the oracle's own storm motion, which isolates the integration from any
  storm-motion difference. Its end-to-end comparison is skipped in the one state
  where upstream is not a reference: when the oracle's own SFC-6 km sampling
  steps outside its profile, its storm motion is built from a sample set that is
  not the requested layer. Upstream is not self-consistent there -- the
  out-of-domain sample is dropped for some profiles and resolved to the edge
  value for others -- so no single behaviour can match it, and the corrected
  reading is the one that includes the layer top. Requirement 1.5 remains
  covered by `test_winds_storm_motion.py`.

- Sharpened exported PNG text in the scaled image modes. Fonts are now created
  with `PreferAntialias | PreferQuality`, which `index_board` had applied locally
  after finding its bold face rendered pixelated, and with vertical-only hinting
  **while painting a density-scaled export surface**. Horizontal hinting snaps
  stems and advance widths in unscaled design space, and those snapped positions
  then land between physical pixels once the painter is scaled.

  MEASURED on real renders as the share of inked pixels fully on (higher is
  crisper): `hd` 0.357 to 0.372, `uhd` 0.527 to 0.568, with `uhd` now above the
  0.552 scored by rasterising the same face natively at the matching 25px size.

  The setting is deliberately scale-dependent rather than global: at 1x it
  measured **worse** (0.226 to 0.202), because full hinting is exactly what snaps
  stems onto whole pixels when there is no transform. `lossless` therefore keeps
  Qt's default hinting and is unchanged.

  Investigation also established what is *not* wrong, which bounds any further
  work here: HD and UHD are true high-resolution renders rather than upscales of
  a 1x raster, and their text already matched native rasterisation at the
  corresponding physical size before this change. The remaining softness at small
  sizes is a property of the bundled display face - at 9px it leaves only about
  5% of inked pixels fully on - which is a typography choice rather than a
  rendering defect, so it is left alone.
- **Every forecast hour after F000 was broken for five products** because
  terrain height is time-invariant and their providers publish it only at the
  run's analysis step. The verified-surface check read a single forecast-hour
  inventory, saw `surface_height` missing, and refused the sounding, so these
  models worked at F000 and failed at every other lead time. An audit of all
  eighteen configured products at F000 plus three later hours each found:

  | Product | Height field | Published at |
  | --- | --- | --- |
  | ECMWF IFS, ECMWF-AIFS | `z:sfc` (surface geopotential) | F000 only |
  | GEFS | `HGT:surface` | F000 only |
  | Canadian GDPS, RDPS | `*_GeopotentialHeight` WMS layer | analysis instant only |

  When surface height is the *only* missing element, GRIB extraction now
  downloads that one invariant message from the same run's F000 file and
  concatenates it into the subset, mirroring the existing CFS surface-companion
  route; the ECCC point provider requests its height layer at the run time
  instead of the forecast valid time. Verified end to end: terrain height is now
  identical between F000 and the completed forecast hour for all five products
  (IFS 355 m, AIFS 368 m, GEFS 342 m, GDPS 361 m, RDPS 340 m at Norman, OK). The
  refusal remains for genuinely incomplete products and its message now names the
  missing fields. `probe` reports these hours as complete with a
  `surface_contract_invariant_companion` flag, and it confirms the F000 file
  really carries the field rather than assuming it, so availability checks and
  the fetch path agree.
- Fixed a one-byte over-read in ECMWF byte-range downloads. Herbie's wgrib2
  inventories set `end_byte` to a message's last byte, but its eccodes
  inventories (ECMWF open data) set it to `_offset + _length`, which is the
  *first byte of the next message*. An inclusive HTTP `Range` therefore fetched
  one byte too many and the assembled stream did not end at the GRIB `7777`
  trailer. This stayed hidden only because a pressure-level selection happened to
  include the file's last message, where the server clamps the range at EOF;
  requesting any interior message on its own failed range validation and fell
  back to a full-file Herbie download. Eccodes inventories are now normalized to
  inclusive bounds before range planning.
- HiResW WRF-ARW and FV3 no longer advertise 06Z and 18Z cycles. NCEP runs the
  CONUS nests twice a day, so half the offered cycles could only ever fail with
  "no GRIB for run". Both are now configured for 00Z/12Z.
- ECMWF-AIFS forecast hours are 6-hourly, not 3-hourly. AIFS publishes steps
  0-360 by 6 at every cycle, but the picker offered the IFS 3-hourly ladder, so
  24 of 85 selectable hours (F003, F009, F015, ...) could only fail with "no
  ECMWF-AIFS GRIB for run".
- ECMWF IFS 06Z and 18Z now stop at F144. Those cycles are a short cut-off
  forecast; since IFS Cycle 50r1 (13 May 2026) they publish under `stream=oper`
  rather than the retired `scda` stream, but they still carry no step past F144.
  All 85 hours were previously offered at every cycle, so 36 of them always
  failed at 06Z and 18Z. Verified against live data: 00/12Z serve F360, while
  06/18Z serve F144 and nothing beyond.
- A failed ground-field companion download no longer fails the whole sounding.
  The companion path falls back to Herbie's own subset download on
  `OptimizedTransportUnavailable`, as the pressure-level path already did.
- ECMWF field planning was silently disabled, and every model downloaded
  redundant fields. `choose_*_fields` read an inventory column named
  `variable`, which is what Herbie's wgrib2 `.idx` inventories use, but ECMWF
  open data ships eccodes `.index` inventories whose column is `param`. Every
  ECMWF fetch therefore raised `model inventory has no variable column`, fell
  back to the broad configured search, and returned empty field provenance -
  which in turn made `cached_source_fields_compatible` always false, so the
  model disk cache was never reused for IFS or AIFS. Field selection now reads
  either column.

  Inventory narrowing was a second, separate defect: it matched records by
  variable *name*, which cannot express levels. That over-selected for NOAA
  products and would have mis-selected for ECMWF, where `z` is both the
  invariant surface field and a pressure-level field on every isobar. Narrowing
  now matches the chosen search expression, so the planned byte ranges are
  exactly what the download asks for. Measured against real inventories:

  | Product | Planned transfer before | After | Dropped |
  | --- | --- | --- | --- |
  | HRRR `wrfprs` F024 | 295.5 MB | 226.3 MB | 40 redundant pressure-level `SPFH` messages (`RH` is preferred) |
  | ECMWF IFS F036 | 99.9 MB | 91.2 MB | 14 redundant pressure-level `q` messages (`r` is preferred) |

  All 40 HRRR pressure levels are retained for all seven needed fields, and no
  pressure-level `z` is pulled for ECMWF. Verified end to end across all 13
  selectable products: identical level counts and identical surface rows to
  before the change, with field provenance now populated (13 fields for IFS, 12
  for AIFS, 10 for NOAA products) so cached subsets are reusable.

### Changed

- **Products that cannot produce a sounding are no longer offered.** RRFS-A
  (CONUS, Alaska, Hawaii, Puerto Rico) and AIGFS were selectable in the picker
  and the CLI but could only ever end in a verified-surface refusal, because no
  file they publish carries a complete ground row:

  | Withheld | Measured cause |
  | --- | --- |
  | `rrfs-a` and its three domains | The `prslev` index has 675 records, all pressure levels - no `:surface:`, `:2 m above ground:`, or `:10 m above ground:` entries - and `natlev`, `testbed`, and `ififip` return no GRIB. |
  | `aigfs` | The `pres` product has no ground fields, and the companion `sfc` product publishes only four messages: 2-m temperature, 10-m U/V, and mean-sea-level pressure. Surface pressure, terrain height, and 2-m moisture are absent from both. |

  `ModelConfig` now carries an `unavailable_reason`, and `available_models()`
  returns only products that can produce a sounding, which is the single list
  the picker and `--list` both read. The configs stay registered so keys,
  aliases, domains, and archived provenance still resolve, and `--list` reports
  them under "Known but not enabled" with the reason. Asking for one explicitly
  now fails immediately with that reason instead of a generic contract refusal.
  Restoring either product is a one-field change if NOAA publishes the missing
  fields. The remaining thirteen products were each confirmed end to end to
  return a sounding with a merged verified surface row.
- Centralized each test worker's `QApplication`, made explicitly elevated
  Hypothesis example counts respect the ten-example compatibility profile, and
  moved coverage/property compatibility duplication out of CI while preserving
  the complete scientific and release checks.
- Defaulted new hodograph displays to LCL-to-EL mean-wind centering with a
  20%-tighter 160-kt viewport, while preserving user-selected Normal and Storm
  Relative modes across profile and geometry updates.
- Re-rendered the README example sounding and added Inverted (light) and
  Protanopia (colorblind) palette screenshots. Both palette screenshots use the
  bundled OAX 2014-06-16 19Z observed sounding, deliberately a different profile
  from the dark HRRR example, so the palette change is visible independently of
  the data. All three are produced through the shipped `render()` pipeline with
  the persisted `color_style` preference, not by overriding palette internals.
  MEASURED mean luminance: dark `0.050`, Inverted `0.946`, Protanopia `0.051`,
  and Protanopia differs from a Standard render of the same sounding.

## [0.7.0] - 2026-07-30

### Added

- Added a cached Python/Rust SB/MU/100-hPa-ML parcel workspace with CAPE/CIN,
  LCL/LFC/EL, and 3/6-km CAPE summaries.
- Added the API 6 traced convective workspace for forecast, surface, MU, ML,
  and effective parcels, explicit Skew-T user-parcel ascents, and DCAPE with
  Python-oracle fallback.
- Added a coarse-grained Python/Rust profile-kinematics backend that computes
  and caches standard layer shear, mean wind, storm-relative wind, SRH, and
  Bunkers motion while retaining Python fallback for nonstandard layers.
- Added strict, lightweight validation for cached portable-sounding NPZ/JSON
  pairs, including array-shape, metadata, archive-size, and member-count
  checks.
- Added separate fast, full-property, and opt-in live-provider CI lanes with
  bounded test runtimes, branch coverage, focused Ruff checks, and dependency
  vulnerability auditing.
- Added a weekly live HRRR CONUS terrain matrix spanning the Pacific Northwest,
  Intermountain West, Rockies, central Plains, Southeast coast, and Northeast.
  It verifies that the current provider schema yields each point's local model
  surface and removes below-ground isobars rather than special-casing Denver.
- Added an explainable recent-cycle surface-contract probe for provider
  monitoring, including a failing CLI mode that lists missing ground fields.
- Added exact release constraints and release-workflow contract tests for
  source-SHA, action pinning, permissions, and artifact-only publication.

### Changed

- Reuse the standard parcel workspace across eligible SharpTab composite
  indices and cache failed full-convective-oracle construction, avoiding
  repeated Python parcel ascents for one immutable `Profile`.
- Upgrade decoded GUI/render collections to an accelerated convective profile
  that preserves SHARPpy's public objects while removing repeated Python parcel
  and DCAPE integrations.
- Revalidate cached provider mirrors before reuse and key provider decisions
  by the exact source set instead of retaining stale process-wide choices.
- Gate releases on the exact source commit that passed the reusable test
  workflow, build from constrained dependencies, and limit write permission to
  the artifact-only publish job.
- Fetch ECCC surface fields first and skip every pressure-level layer at or
  below the selected point's ground pressure, reducing unnecessary GeoMet
  point requests.
- Namespace persistent forecast caches by contract version; older payloads
  remain inspectable but cannot be reused as current soundings.

### Fixed

- Build ERA5 and every forecast profile from a verified model surface: fetch
  surface pressure/height, 2-m temperature/moisture, and 10-m wind; remove
  every below-ground isobar; and fail closed when a provider does not publish
  the complete ground contract.
- Decode one-point NOMADS subsets reliably when ecCodes cannot select an exact
  nearest grid point from the cropped payload.
- Decode CFS pressure and surface fields on their independently published
  regular and Gaussian grids, including surface dewpoint derived from specific
  humidity.
- Reject physically inconsistent extracted and cached profiles, including
  non-monotonic pressure/height and dewpoint warmer than temperature, before
  they can be written or reused.
- Promote unrecognized test warnings to errors, guard project-owned non-finite
  kinematic arithmetic, opt cfgrib into xarray's new merge defaults, and
  narrowly contain documented warnings from pinned scientific dependencies.
- Keep sparse soundings on the reference 0–6 km CAPE integral instead of
  applying the dense model-profile native shortcut across kilometre-scale gaps.
- Recover expired or orphaned model-cache leases so abandoned entries can be
  pruned.
- Report cache entries as removed only after deletion actually succeeds, and
  ignore malformed or incomplete portable-sounding pairs during cache reuse.
- Stop every picker-owned Qt worker before application teardown, including
  advisory station and model-availability probes that may be blocked in a
  network library.
- Keep the map, forecast-model, ERA5, and raw-WRF control rails usable at the
  picker's minimum size by scrolling them vertically instead of compressing
  their controls.
- Refit native-size sounding windows after realization so menu-bar height does
  not create unnecessary scroll bars or clip the bottom analysis row.
- Treat Windows' `SystemError` wrapper for an invalid `os.kill(pid, 0)` probe
  as a stale model-cache lease instead of failing GUI startup.

## [0.6.0] - 2026-07-28

### Added

- Added compact colored 0.5, 1, 3, 6, 9, and 12 km AGL dots with
  solid black numbers inside the marker and extra edge clearance for the
  `0.5` label, plus optional location/town
  entry and a cached background town lookup for the locator-map title,
  including coordinate-only files rendered outside the picker. A reproducible
  52,818-entry Census place/town index provides offline CONUS title coverage
  without drawing town names inside the map. Separately tiled and compressed
  Census county outlines keep the local locator useful without network I/O.
- Added visible, synchronized multi-sounding controls to the ERA5 and raw WRF
  tabs so repeated point/time selections can be overlaid in one analysis
  window.
- Added an annual Census-index freshness workflow that rebuilds the newest
  official CONUS place, state-boundary, and county-outline data and publishes
  changed generated resources for review.
- Added a hash-pinned SHARPpy compatibility installer that verifies the
  official wheel and its `RECORD`, corrects only its obsolete NumPy dependency
  metadata, records provenance, and requires `pip check` to pass.

### Changed

- Bounded supported source runtimes to Python 3.11–3.13, added Python 3.13 and
  Windows WRF CI coverage, kept comprehensive testing on pull requests instead
  of duplicating it after merge on `main`, and increased the full-suite timeout
  to match measured runtime.
- Reduced expected third-party warning noise while retaining unrecognized
  deprecations and updated the local ECAPE path to MetPy's current
  two-argument specific-humidity API.

### Fixed

- Prevented Herbie Unicode status glyphs from raising `UnicodeEncodeError` on
  redirected CP1252 Windows consoles.
- Replaced RDPS's misleading nearly-global WMS envelope with its operational
  rotated-grid acceptance test and curved picker-map outline.
- Added a file-based Windows clipboard helper for external automation, avoiding
  fragile inline `pwsh -Command` parsing of .NET object construction.
- Replaced Windows-incompatible `grep` instructions with `rg`/ripgrep usage and
  installation guidance.
- Restored raw WRF support in Windows releases by installing and bundling
  `netCDF4`/`cftime`, explicitly selecting a NetCDF4-capable xarray engine, and
  rejecting misleading SciPy-only NetCDF3 setups.
- Disabled pickle loading for user and cache NPZ files, added bounded archive
  and profile validation, and preserved adjacent JSON coordinates/model
  metadata for SPC and other non-NPZ files.
- Added timeouts, response limits, explicit resource closure, and one-download
  decoder dispatch for remote sounding URLs.
- Made town resolution strictly CONUS-only with bundled Census state polygons,
  offline-first lookup, settlement-only online parsing, and expiring positive,
  offline, failure, and negative cache entries.
- Kept coordinate-only recent points eligible for automatic town resolution
  when they are reused from the Forecast, ERA5, or raw-WRF source controls.
- Kept town names only in the locator title, replaced synchronous county
  requests during hodograph painting with bounded local Census tiles, and
  prevented height dots from colliding with one another or being covered by
  the locator inset.
- Painted hodograph height dots on the live, scale-aware widget layer so their
  small black numerals stay crisp in HD/UHD exports instead of being enlarged
  from the one-pixel-density hodograph bitmap cache.
- Rebuilt all cached sounding panels at the requested HD/UHD pixel density so
  titles, axes, parameter tables, insets, and scientific annotations render
  with crisp antialiased text instead of being smoothly enlarged from 1x
  backing pixmaps.
- Centered the hodograph LCL-EL mean-wind square and gave its measured value
  an edge-aware gap, kept height dots clear of vector annotations, and jointly
  packed the near-surface labels from every displayed sounding so their masks
  and numbers cannot overlap.
- Replaced silent locator/height-overlay failures with diagnostic logging and
  made GUI and headless file opens share the same town-title resolution path.

## [0.5.0] - 2026-07-22

### Added

- Added a non-blocking **Reanalysis (ERA5)** GUI workflow with a global point
  map, hourly UTC selection, snapped-grid preview, focused CDS setup errors,
  point/hour caching, cooperative cancellation, and viewer-scoped outputs.
- Added guided raw `wrfout*` extraction under **Open File**, including
  background domain/time inspection, curvilinear grid-edge validation, map
  selection, progress/cancellation, and viewer-scoped output cleanup.
- Added RRFS-A Alaska, Hawaii, and Puerto Rico point-sounding adapters plus a
  provider capability contract for domains, cycles, forecast hours, members,
  fields, levels, archive status, and supported transports.
- Added real Canadian GDPS and RDPS point adapters through ECCC MSC GeoMet,
  with exact run/valid-time checks, bounded layer fan-out, normalized 33-level
  soundings, spatial cache identity, provider capabilities, and CLI/GUI use.
- Added forecast-hour timeline queues with streaming partial results and
  slider, step, play, and loop controls in the sounding viewer.
- Added a downloaded-data library for validating, reopening/re-extracting,
  pinning, deleting, and copying provenance from persistent model-cache entries.
- Added searchable saved and recent points with versioned JSON import/export
  and forecast/ERA5 map markers.
- Added a focused-profile source, quality, and provenance inspector with
  provider/transport, decoder/backend, cache, level/missing-field, vorticity,
  and non-mutating QC details.
- Added resumable multi-point/multi-hour batch extraction with shared model-hour
  downloads, bounded concurrency, atomic outputs, and checksummed manifests.
- Added provider-neutral observed-sounding retrieval with explicit UWyo to IEM
  RAOB fallback in both the GUI and CLI.

### Performance

- Generalized bounded parallel HTTP-range retrieval from RRFS to every indexed
  Herbie model. Large coalesced spans are balanced across up to four workers by
  default, with per-worker sessions, ETag/Last-Modified identity pinning,
  ordered atomic assembly, resumable fragments, cancellation, progress
  aggregation, bounded transient retries, and an automatic sequential-range
  fallback. This does not change decoder parallelism.
- Added official NOAA geographic-subset routes for NAM 3 km CONUS, HRW
  WRF-ARW, HRW FV3, and CFS alongside the existing HRRR, RAP, NAM, GFS, and
  GEFS routes.
- Vectorized multi-point GRIB element reads, added direct four-neighbor wind
  stencils for products without vorticity fields, and removed HRRR Zarr's
  intermediate xarray point construction. Unsupported layouts retain the
  existing compatibility fallbacks.

### Fixed

- Preserved the cancellation signal during raw WRF extraction after the input
  dataset has opened, so cancelled GUI requests do not surface as failures.

## [0.4.2] - 2026-07-18

### Fixed

- Fixed forced-Rust startup and backend-test failures caused by a stale or
  mismatched locally installed `sharpmod_rs` extension. The new synchronization
  command detects version drift, rebuilds the locked native extension when
  needed, and verifies Rust selection in a fresh Python process.
- Fixed the Windows Qt `CO_E_CANTCALLOUT_ININPUTSYNCCALL` COM-apartment warning
  seen during GUI event-dispatch tests by selecting Qt's headless platform
  before any GUI test module is imported.

### Added

- Added `sharpmod-rust-sync` to check, rebuild, and verify the native Rust
  extension for editable source installations.

### Changed

- Moved frozen Windows executable validation out of pull-request CI. Pull
  requests retain Python, Rust, NumPy, and wheel coverage; executable builds
  and runtime checks now run only in the release workflow after merge.
- Defaulted the shared pytest Qt platform to `offscreen` before GUI modules are
  collected, preventing native test windows and collection-order failures.
- Ignored local sounding render and issue-working directories.

## [0.4.1] - 2026-07-16

### Changed

- Updated the Rust backend's `libloading` dependency from 0.8.9 to 0.9.0 and
  raised the source-build minimum supported Rust version from 1.86 to 1.88.
  Official binaries still bundle the native extension, and Python-fallback
  installations still do not require a Rust toolchain.

## [0.4.0] - 2026-07-16

### Added

- Added independently optimized Rust and Python backends for profile-array
  operations and direct pressure-level GRIB point decoding. Rust is the
  supported primary backend in official v0.4 binaries and whenever `auto`
  validates a compatible extension. Python remains the fully functional,
  portable fallback, while explicit modes expose compatibility failures instead
  of silently changing implementations.
- Added an all-model decoder matrix covering all 13 enabled forecast products:
  HRRR, RAP, NAM, NAM 3 km, HRW WRF-ARW, HRW FV3, RRFS-A, GFS, AIGFS, CFS,
  ECMWF IFS, ECMWF-AIFS, and GEFS.
- Added reproducible old-Python-versus-optimized-Python,
  old-hybrid-versus-optimized-Rust, and optimized-Python-versus-optimized-Rust
  benchmark drivers. Dated Markdown and JSON results under
  `benchmarks/results` retain fixture hashes, raw samples, selected grid
  coordinates, build fingerprints, unavailable stages, and equivalence output.
- Added cross-backend tests for selected point, pressure order, deduplication,
  missing masks, metadata, and scientific values within appropriate
  floating-point tolerances, including generated multi-field GRIB fixtures.

### Performance

- Replaced repeated Python cfgrib scans and full-grid xarray construction on
  compatible products with a direct ecCodes point decoder. It scans headers
  once per file identity, reuses the inventory and nearest-point selection,
  reads only required field/level scalars, and keeps bounded inventory,
  nearest-point, and exact decoded-sounding caches.
- Kept cfgrib as a functional compatibility path while reusing persistent
  indexes. Direct-decoder failures reduce split groups to a small point
  neighborhood before merge; products that require the established
  neighbor-wind vorticity calculation retain their full xarray merge.
- Added a Rust decoder that memory-maps the local GRIB subset, borrows message
  storage through ecCodes, releases the GIL during the immutable decode, and
  returns all sounding columns as one contiguous NumPy-compatible matrix in a
  single Python/Rust boundary crossing.
- Avoided speculative decoder parallelism. Profiling did not show a benefit for
  ordinary point soundings, so calls made by the Rust decoder remain serialized
  and the implementation focuses on fewer allocations, copies, and calls.
- Reused the existing model inventory for field planning and transport, passed
  cache-owned local GRIB subsets directly into the selected decoder, and kept
  source, run, valid-time, selected-point, field, unit, and lifecycle metadata
  unchanged through profile construction.

#### All-model decoder benchmark

Network transfer is excluded. Times are application-cold medians;
application caches and cfgrib indexes are cleared, while the operating-system
file cache is not flushed.

| Model | Production decode path | Levels old / optimized | Old/new omega | Old Python ms | Optimized Python ms | Python speedup | Old Rust hybrid ms | Optimized Rust ms | Rust speedup | Py/Rust optimized |
| --- | --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| HRRR | direct GRIB (F000 may use point Zarr in auto mode) | 40 / 40 | matched | 13,656.191 | 6,666.527 | 2.05x | 13,623.801 | 6,325.879 | 2.15x | 1.054x |
| RAP | direct GRIB | 37 / 37 | matched | 4,468.287 | 2,213.136 | 2.02x | 4,442.193 | 2,095.314 | 2.12x | 1.056x |
| NAM | direct GRIB | 39 / 39 | matched | 8,174.641 | 1,233.397 | 6.63x | 4,003.166 | 980.808 | 4.08x | 1.258x |
| NAM 3km CONUS | direct GRIB | 42 / 42 | matched | 19,334.120 | 9,848.533 | 1.96x | 19,112.263 | 9,541.045 | 2.00x | 1.032x |
| HRW WRF-ARW | direct GRIB | 27 / 27 | matched | 7,927.530 | 3,963.836 | 2.00x | 7,966.092 | 3,858.457 | 2.06x | 1.027x |
| HRW FV3 | direct GRIB | 27 / 27 | matched | 7,553.566 | 3,518.836 | 2.15x | 7,719.979 | 3,432.609 | 2.25x | 1.025x |
| RRFS A | direct GRIB | 45 / 45 | matched | 14,380.822 | 6,821.914 | 2.11x | 14,533.194 | 6,379.690 | 2.28x | 1.069x |
| GFS | direct GRIB | 33 / 41 | matched | 14,502.366 | 3,609.185 | 4.02x | 14,454.516 | 3,333.053 | 4.34x | 1.083x |
| AIGFS | xarray vorticity fallback (direct point decoder benchmarked) | 13 / 13 | matched | 3,021.279 | 1,144.266 | 2.64x | 2,884.502 | 1,090.785 | 2.64x | 1.049x |
| CFS | direct GRIB | 37 / 37 | matched | 4,944.596 | 2,517.830 | 1.96x | 4,885.038 | 2,365.896 | 2.06x | 1.064x |
| ECMWF IFS Open Data | direct GRIB | 14 / 14 | matched | 3,487.357 | 1,330.818 | 2.62x | 3,438.142 | 1,239.230 | 2.77x | 1.074x |
| ECMWF-AIFS | xarray vorticity fallback (direct point decoder benchmarked) | 14 / 14 | matched | 2,926.893 | 1,123.699 | 2.60x | 2,930.174 | 1,049.424 | 2.79x | 1.071x |
| GEFS | xarray vorticity fallback (direct point decoder benchmarked) | 12 / 12 | different (12 -> 1 valid) | 927.236 | 246.907 | 3.76x | 900.190 | 201.013 | 4.48x | 1.228x |

Across all 13 fixtures, the geometric-mean speedups are **2.61x for Python**
and **2.65x for Rust**. Optimized Python divided by optimized Rust is 1.082x,
so optimized Rust has about 7.6% lower latency overall. The matrix's NAM row
contains an isolated system-wide timing stall; the separate five-repeat
[NAM confirmation](benchmarks/results/2026-07-16-nam-decoding-v0.4.0-windows-amd64.json)
measured 3.36x for Python and 4.04x for Rust.

`Old Rust hybrid` is the frozen historical cfgrib/xarray algorithm followed by
native wind post-processing; the old extension did not decode GRIB. See the
[complete benchmark report](benchmarks/results/2026-07-16-all-model-decoding-windows-amd64.md)
and [raw JSON record](benchmarks/results/2026-07-16-all-model-decoding-windows-amd64.json)
for fixture hashes, raw samples, equivalence results, and environment details.

### Fixed

- Decoded every logical field in packed GRIB multi-field messages, preserving
  both U and V winds when they share one physical byte offset. This fixes the
  layouts used by products including RAP, NAM, NAM 3 km, HRW WRF-ARW, HRW FV3,
  and CFS in both Python and Rust.
- Preserved every published pressure level while applying stable descending
  pressure sorting and aligned deduplication consistently across all columns.
- Aligned scalar-pressure variables to their actual pressure before xarray
  merging. In particular, a GEFS omega value published only at 850 hPa remains
  missing at all other levels instead of being broadcast or indexed as a full
  vertical column.
- Applied preference changes to the complete mounted sounding widget tree.
  Switching to **Inverted** now updates the Skew-T, hodograph, locator, storm
  slinky, insets, IndexBoard, and Streamwiseness panels immediately instead of
  leaving custom surfaces in the dark palette.
- Made inverted/light colors readable without changing scientific values or
  established dark palettes. Theme-dependent text and semantic annotations use
  a complete contrast-checked role palette, and headless rendering now honors
  the same selected inverted colors as the GUI.

#### Sounding palette previews

Both previews use the same checked-in HRRR profile, selected parcel, and viewer
state so only the palette changes.

##### Inverted / light mode

![SHARPpy Reimagined sounding in inverted light mode](https://raw.githubusercontent.com/ShianMike/SHARPpy-Reimagined/84056a2634ae53028b931c8728a8a7e8b97bc07c/docs/images/v0.4.0/sounding-light-mode.png)

##### Protanopia colorblind mode

![SHARPpy Reimagined sounding in the Protanopia colorblind palette](https://raw.githubusercontent.com/ShianMike/SHARPpy-Reimagined/84056a2634ae53028b931c8728a8a7e8b97bc07c/docs/images/v0.4.0/sounding-protanopia.png)

### Compatibility and limitations

- Products without a usable published relative- or absolute-vorticity field
  retain the xarray wind-gradient fallback in production so derived
  vorticity behavior is preserved, even though their direct point decoder is
  measured by the benchmark matrix.
- Optimized Python and Rust return matching pressure-aligned omega values and
  missing masks within the cross-backend tolerances. The GEFS cross-generation
  report's `12 -> 1 valid` difference is the intentional correction of the
  frozen legacy xarray scalar-pressure broadcast, not missing Rust
  functionality or a new scientific-value discrepancy.
- Rust is the supported primary backend in official v0.4 binaries and in
  `auto` mode whenever its versioned contract validates. Optimized Python
  remains the fully functional portable fallback for source installs and
  platforms without a compatible native extension; GUI and CLI behavior do not
  change when fallback is required.

## [0.3.1] - 2026-07-15

### Fixed

- ERA5 point extraction now accepts scalar latitude/longitude coordinates from
  zero-area CDS responses and does not mistake a snapped singleton coordinate
  for the source dataset's geographic coverage.
- ECAPE's NCAPE calculation now evaluates only through the equilibrium level,
  avoiding invalid saturation calculations in unused upper-stratospheric
  levels.
- Windows builds now analyze from the actual repository root so the local
  `sharpmod` package is embedded, and frozen runtime verification checks
  `logging.handlers` and the GUI entrypoint in both build formats.

## [0.3.0] - 2026-07-14

### Added features

- Portable `.sharpmod-session` analysis sessions that save and restore every
  sounding in a viewer, the active profile/time/member, profile and storm-motion
  edits, interpolation state, parcel selection, and supported viewer state.
  Sessions use validated, versioned JSON and never embed source GRIB downloads.
- Fifty-step undo/redo history for mouse and numeric profile edits,
  interpolation and reset actions, and storm-motion changes. Use `Ctrl+Z` and
  `Ctrl+Y`, or the new Edit menu actions.
- Availability-aware forecast-model selection. The picker checks the selected
  model, run, forecast hour, and member in the background and offers an explicit
  **Use available cycle** action when a newer selection has not been published.
- Multi-sounding analysis windows with profile focus/removal controls and a
  remembered option to add newly opened soundings to the active viewer.
- A validated **Edit Nearest Level** dialog for pressure, height, temperature,
  dewpoint, wind direction, and wind speed, with immediate recalculation of
  derived displays.
- Maximum Parcel Level (MPL) values in the parcel table and Skew-T level labels.
- Persistent GUI preferences for units, colors, readouts, default parcel,
  multi-sounding behavior, dismissed tips, recent files, and picker selections.
- Worldwide coast, country, and state/province outlines in the hodograph locator
  while retaining the detailed U.S. county overlay.
- Three-hourly observed-sounding selection from 00Z through 21Z on both the
  station map and station list, including special/asynoptic launch times.
- Accelerated forecast retrieval with a direct HRRR analysis-Zarr point path,
  NOAA NOMADS geographic subsetting where supported, adaptive coalesced HTTP
  ranges for other indexed providers, and automatic fallback to Herbie's
  standard downloader.
- A persistent, bounded forecast-model cache plus optional **Prefetch Next
  Forecast Hour** and **Clear Downloaded Model Cache** File-menu actions.

### UX improvements

- Removed calendar dates from sounding titles while retaining compact run and
  valid UTC hours, forecast hour, and coordinates.
- Model availability checks are debounced and ignore stale worker results.
  Unknown or transient probe failures leave manual Fetch available, and the
  selected run is never changed without user confirmation.
- Added forecast-download stage and byte progress reporting, actionable
  GRIB-runtime errors, and a Help action that opens the rotating GUI diagnostic
  log folder.
- Reuses a decoded full-GRIB forecast hour when another point is requested from
  the same model, run, forecast hour, and member. Point/subregion downloads are
  cached by coordinate so data from one location cannot be reused for another.
- Added a dedicated Cancel button for forecast retrieval. Compatible range
  downloads retain verified partial fragments so an interrupted request can
  resume instead of restarting every byte.
- The fast path automatically races equivalent Herbie mirrors, remembers the
  quickest healthy provider for six hours, and reports the chosen transport
  and fields in the point sounding's metadata.
- Small indexed subsets use direct ranges instead of paying the NOMADS CGI
  preparation cost; geographic NOMADS cropping is reserved for transfers above
  32 MiB or inventories whose size cannot be determined safely.
- Optional next-hour prefetch is disabled by default, runs independently of the
  active fetch, and never opens a viewer or replaces the user's selection.
- Kept custom-panel numeric values readable by measuring and drawing compact
  unit suffixes before applying overflow elision.

### Bug fixes

- Replaced the removed Herbie `era5` model path with official Copernicus CDS
  pressure-level retrieval, including all 37 levels, point-sized requests,
  temporary-GRIB cleanup, and actionable CDS credential guidance.
- Restored forecast-model availability checks and downloads on Windows Python
  3.14 by loading the ecCodes DLL bundled in its pure-Python wheel when a
  version-specific `_eccodes` helper wheel is unavailable.
- Moved automatic model-availability GRIB validation onto the main Qt thread
  before starting a probe worker.
- Prevented native Windows GUI startup crashes under Python 3.14 by handing
  source-checkout launches to the project's Python 3.11-3.13 environment before
  `QApplication` starts. Packaged releases already bundle Python 3.11.
- Prevented duplicate concurrent requests for the same model hour with
  single-flight cache loading, while allowing different hours to proceed
  independently.
- Included the point location in persistent cache identity so two locations can
  never reuse the wrong extracted sounding, and protected in-use entries from
  age/size pruning.
- Validated HTTP partial-content responses, entity tags, file size, and GRIB
  boundaries before publishing resumed or coalesced downloads.
- Handled RAP inventories that expose packed U/V wind messages at a shared byte
  offset, preventing the optimized range path from unnecessarily falling back
  to a full Herbie download.

### Code improvements

- Replaced the monolithic `sharpmod.gui` implementation with a small compatible
  facade and focused picker, settings, fetch-worker, map, session, viewer, and
  shared-runtime modules.
- Moved renderer monkeypatch installation into one ordered registry that checks
  for the supported SHARPpy version before applying any patches.
- Analysis-session files contain decoded sounding state only, preserving the
  existing cleanup lifecycle for temporary forecast-model data.
- Added a bounded, lease-aware model-hour cache that owns shared GRIB data
  independently from viewer-scoped point files and safely closes decoded
  datasets on eviction or application shutdown.
- User-facing package, window, and renderer version labels now read from
  `sharpmod._version.__version__` as the single source of truth.
- Added focused field planning that selects one available humidity field and
  one available vertical-motion field while retaining every pressure level
  published by the selected model.
- Split accelerated retrieval into field-planning, range-transport, provider,
  disk-cache, and HRRR-Zarr modules with cancellation and fallback boundaries
  that can be tested independently.

### Packaging and project maintenance

- Added `cdsapi` to the ERA5 optional dependency set and bundled the CDS/ECMWF
  runtime modules in standalone GUI builds.
- Expanded the frozen-launcher dependency check to verify that CDS retrieval is
  available before the GUI starts.
- Bundled and runtime-checked `numcodecs` and `pyproj`, which are required by
  the HRRR Zarr point backend.
- Stopped tracking generated `sharpmod.egg-info` directories, standardized text
  line endings with `.gitattributes` and `.editorconfig`, and archived the stale
  outer wrapper and artifacts so the repository has one obvious project root.
- Excluded AI-agent plans and metadata, the internal engineering backlog,
  legacy `attic` prototypes, local analysis sessions, credentials, logs, and
  scratch files from consumer-facing source releases.

### Tests and documentation

- Added regression coverage for analysis sessions, edit history, model
  availability, GUI module boundaries, settings persistence, multi-sounding
  behavior, level editing, MPL display, patch registration, and versioning.
- Added ERA5 CDS request, missing-credential, forecast-model registry, and frozen
  packaging regressions so removed or unbundled data-provider integrations fail
  during testing instead of at runtime.
- Added retrieval regressions for field pruning, adaptive range coalescing,
  resume validation, provider selection, persistent cache pruning, single-flight
  loading, HRRR Zarr decoding, cancellation, and background prefetch.
- Updated the README, usage guide, and installation notes with CDS account,
  dataset-licence, `.cdsapirc`, and optional-dependency setup instructions.
- Analysis queue: Release Refresh when another analysis replaces queued work.
