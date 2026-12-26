# SHARPpy Reimagined usage guide

Open a model sounding, compare it with a balloon launch and trace the same level on the Skew-T and hodograph.

## Your first sounding

1. In **Model Viewer**, select **HRRR** and a published run. Choose a forecast
   hour and **Composite Reflectivity** where available.
2. Select **Point sounding**, click a location inside the grid and choose
   **Open sounding**. Check the **valid time** before comparing the forecast
   with an observation.
3. In **Soundings**, hover over the temperature trace or hodograph. The
   two plots mark the same level. Switch from **Severe** to **Winter** to
   inspect the thermal layers in the same column.

**Try a saved profile.** Download the [Omaha sounding](../examples/soundings/14061619.OAX)
and open it under **Soundings → File → Point sounding**. At 850 hPa on
16 June 2014 at 19 UTC, the temperature was 21 °C, the dew point was 14 °C
and the wind was from 180° at 50 kt.

## Choose a workflow

- **Compare forecasts.** Open [two or four runs](#compare-forecast-runs)
  for the same valid time or [average a box](#generate-a-box-sounding)
  over several grid cells.
- **Check an observation.** [Fetch a balloon launch](#fetch-an-observed-or-forecast-sounding)
  or review [radar scans and surface reports](#live-tracking).
- **Revisit a case.** Open an [ERA5 analysis](#2-era5-reanalysis-point-soundings-era5-extract),
  [a saved profile](#import-a-point-sounding-file) or a [local WRF grid](#import-raw-wrf-arw-output).
- **Save the result.** [Export forecast hours](#export-forecast-hours),
  [animate soundings](#animate-a-sounding) or [render a PNG from the command line](#5-rendering-soundings-sharpmod-render).

## Desktop and web

### Open the app

The [web app](https://app.sharppyre.online/) opens in a browser. For a local
installation, choose the [desktop package](https://github.com/ShianMike/SHARPpy-Reimagined/releases/latest)
for your platform. The Windows installer, Windows portable ZIP and Linux x64
DEB include the analysis backend. Extract the **entire** portable folder,
including `backend`. The desktop window requires at least **1280 × 800**.

**Overview** shows the forecast run and valid time. Open **Model Viewer**
from the forecast panel or start with **Observed**, **Forecast**,
**ERA5 archive** or **Open a file**. Use the navigation rail to switch
workspaces, view **Logs** or change **Settings**. Tab moves between controls,
arrow keys move within selection menus and Escape dismisses the open popover.

For the command-line tools, follow the [source setup](../README.md#get-started)
and [dependency guide](../installation.txt). Run `sharpmod-rust-sync` in the
activated environment. To start the desktop interface from a prepared
checkout, run `npm run tauri -- dev` in `frontend/`. The
[Qt interface guide](https://github.com/ShianMike/SHARPpy-Reimagined/blob/v2.0.0/docs/USAGE.md)
applies to the legacy v2 application.

### Application updates

The installed Windows app checks for a stable update at **00:00 and 12:00 UTC**,
once per window on this device. If it is closed or offline, it checks when next
available. When a newer
version is available, a notice offers **Update now** or **Later**. Later hides
that version's notice for the session; the update remains under **Settings →
Updates**, where **Check for updates** can also check immediately. Background
connection failures do not interrupt your work.

Choose **Update now** (or **Install update** in Settings) to download and verify the
installer before upgrading the existing installation. Finish your work first: the
app closes during installation and reopens afterward. Saved preferences remain
on the device. This downloads a complete installer rather than a binary delta
patch. Nothing installs until you click, and checks run only while the app is
open. Browser previews cannot install updates.

Windows installer and in-app upgrades remove obsolete code, native wheels and
package metadata from the installed backend. Current runtime files, saved
soundings, preferences, exports and recovery sessions are preserved. Installers
and portable copies that you downloaded elsewhere remain under your control.
If cleanup is blocked by a running process or an unsafe linked directory, close
the app, check the installation folder and run the installer again.

Wait for **Recovery copy saved on this device**
before closing or updating if you want to restore completed sounding work.
Unapplied editor inputs and unfinished recalculations are not included.

The original v3.0.0 app has no updater. Install the current Windows release using
its installer once; v3.0.1 and newer can update through **Settings → Updates**.

### Display units

In **Settings → Units**, choose original temperature units, Celsius or Fahrenheit,
and wind speeds in knots, km/h, mph or m/s. Readings and editable profile values
use your choices immediately, and they are saved on this device. **Reset units**
restores the defaults. Map colours and scientific calculations stay the same;
chart images and exports retain their labelled units, and wind barbs use knots.

In **Settings → Appearance → Sounding display**, choose Dark, Light or
Protanopia for sounding images. This choice is saved independently of the
workspace theme and applies to the interactive view and exported images.

## Model Viewer

1. Choose the **Model**, **Run · UTC**, **Forecast hour**, and **Parameter** in
   the top toolbar. The available products depend on the model's published
   fields; a product supported by HRRR may be absent from another model.
   All parameter categories stay visible, with **Winter Weather** last. Hover
   over or focus a product to preview its description in the separate card below;
   the cards adjust to the available window space and description length.
2. Pan or zoom to your area. Hover over an enabled model layer for its value.
   Click a map point to inspect the location, value, forecast time, and source,
   then choose **Open sounding** to load the point profile.
   Keyboard users can focus a map, pan with arrow keys, and press **Enter** to
   inspect the point at its centre.
3. Use the timeline to step between available hours or play them in sequence.
   Playback speed and looping are controlled beside the timeline.
   The parameter color scale stays visible while another hour's catalogue loads.
   On the left, choose **Navigate** to pan and zoom without hover descriptions
   or **Inspect** to show station, weather and numeric readouts. The choice is
   shared with Live Tracking and all map panels for the current session.
4. Use the panel controls for one, two, or four maps. Forecast time and map
   movement stay synchronized. Click a panel's title to edit its layers and
   choose its parameter; each panel has its own colour range on the right.
   Four-panel ranges are shorter to fit their panels.
5. Reopening a layout restores its last panel settings. New panels start with
   station labels off, and station labels are off at application startup.
   You can enable them through the map's layer controls.
6. Use the small eye control beneath a panel's colour range to switch its
   model layer on or off. Other overlay visibility is controlled separately.

### Compare forecast runs

Choose two or four panels, select a field and turn on **Compare runs**.
The panels align on the same **valid time**. For example, the 12 UTC run
at F006 and the 15 UTC run at F003 both target 18 UTC. Check the run and
lead time on each panel. A missing field leaves that panel empty.

In four panels, **Compare two parameters** pairs two fields across two runs.
Turn off **Compare runs** to return to the usual layout before exporting.

### Generate a box sounding

On a native-grid model such as HRRR, choose **Box sounding** and drag over
the area. Drag inside to move the box, use the corners to resize it or hold
Space to pan. With the map focused, Enter creates a small box and the arrow
keys resize a focused corner.

Choose **Generate sounding**. The thick trace and diagnostics use the mean
profile above the contributing terrain. The thin traces show up to 64
individual columns. Check the number of valid columns before comparing
the mean with a [point profile](#fetch-an-observed-or-forecast-sounding).
The map box tool excludes Open-Meteo, GDPS and RDPS point routes.
For sampled fields and statistics, see [box-extract](#area-soundings-box-extract).

### Draw Forecast

Choose **Draw Forecast** beside the map interaction controls. Pick a
categorical, tornado, hail or wind outlook and a risk level. Place vertices
on the map to outline the area. Drag a vertex to reshape the boundary or
use **Move area** to reposition it. You can adjust the surrounding lower
risk contours or copy a categorical outline to a probability outlook.
Review the author and day before export. The output identifies the
drawing as an unofficial forecast.

### Export forecast hours

Open **Export forecast** with the model layer enabled. Choose the active
panel or **Export area → Whole layout**, then select the forecast hours
and resolution (1280 × 720, 1920 × 1080, 2560 × 1440 or 3840 × 2160).

- **Image** accepts one or more hours. Choose **Create PNG** for a separate
  lossless image per hour. Save individually or choose **Save all** for a
  batch. A single PNG can also be copied where the clipboard supports it.
- **Animation** requires at least two hours. Set the time per forecast hour
  and select **Create GIF** or **Create WebP**. WebP retains full colour.

The exporter checks each selected panel and hour before capture. Enabled
overlays, including WPC rainfall and winter outlooks, SPC outlooks, storm
reports and isobars, follow each frame's valid time. If a field is unavailable,
change the panel or hours and retry.

Export resolution, animation speed and export area are saved
on this device. **Next 6 hours** and **Next 12 hours** select available hours
from the displayed hour through the endpoint. **Every 3 hours** keeps selected
hours three hours apart, starting with the first selected hour. Click an hour,
then Shift-click another to select or clear the intervening available hours;
Space and Shift-Space also work when an hour has keyboard focus. Hour selections
start fresh for each export dialog so they match the current model run.

The exporter captures lossless PNGs at the output resolution before encoding the
GIF in a background worker. Map pixels are smooth, the GIF loops, and each
selected hour appears directly without blended transition frames. The map fills
the plot; a centered crop fits the output aspect ratio without stretching the
geography. Each frame includes its parameter scale, model/run, valid time and
source credits. Preview the completed animation and choose **Save GIF**. Cancel
at any stage to stop; the original forecast hour and pixel setting are restored.
The app limits both stored PNG frames and the completed GIF to 128 MiB each;
choose fewer hours or a smaller size if that limit is reached. GIF supports at
most 256 colors; a shared palette samples every selected frame and the parameter
color ramp, keeping stationary colors consistent throughout the animation.

Choose **Copy GIF** after an animation finishes to copy the encoded GIF. The
Windows app offers GIF bytes and a file-paste entry, with a 16 MiB copy limit.
Browsers must support writing the GIF clipboard format; otherwise use
**Save GIF**. The receiving application determines whether a paste stays animated.

With a two- or four-panel layout, choose **Export area → Whole layout** to
capture every visible forecast panel in one image or animation. The selected
resolution applies to the entire output. Each panel keeps its parameter,
color scale, valid time and displayed overlays. Every selected panel must have
its model layer enabled, and every selected hour must be available in every
panel. All selected fields load before capture; the original forecast hour
and smoothing choices are restored on completion or cancellation.

Choose **Create WebP** for a looping, full-color animation without GIF's
256-color limit. Original-resolution PNG frames are encoded losslessly by
the shared Rust backend, then combined into a standard animated WebP.
Choose **Save WEBP** to download it. Clipboard animation support varies by app;
GIF and PNG retain their existing copy actions. Individual lossless frame
requests must fit within the backend's 8 MiB message limit; choose a smaller
resolution if a particularly complex frame exceeds it. Stored PNG frames and
the completed animation each have a 128 MiB limit.

### Model and field availability

Check the selected **run and forecast hour** before looking for a parameter.
The map catalogue and the point-sounding list have different requirements.

- **NAM** and **NAM 3 km CONUS** are archive-only choices. Their last run
  was **3 November 2026 at 06 UTC**. Earlier runs depend on archive coverage.
- **NSSL MPAS-HTPO** (through F048) and **MPAS-RN** (through F084) appear
  when a downloadable CONUS run is available.
- **HRDPS** provides hourly 2.5 km maps through F048. **ICON Global** maps
  extend through F180. **AIGFS**, **HRDPS** and **REFS Mean** are map-only.
  Under **REFS Mean → Guidance**, look for SPC tornado, hail and damaging
  wind probabilities. Individual REFS members offer a different field set.
- Search for **Updraft Helicity** under **Explicit Convective**. Where the
  hourly fields exist, **Run Max** at 0–3 or 2–5 km AGL is the largest
  value at each grid cell from F001 through the selected hour. Shorter
  maximum periods cover only their labelled interval.
- For **500 mb height anomalies**, compare forecast heights with the
  1990–2019 ERA5 climatology. The product uses 3 dam contours.

Both **ECMWF** and **ECMWF 9km** offer global map products: five
height/wind levels, surface temperature, dewpoint, humidity, theta-e and winds,
precipitation and winter-weather fields, most-unstable CAPE and the 700–500 mb
lapse rate. The picker checks the selected run and hour and omits products with
missing ingredients. Maps use ECMWF's direct 0.25° and 0.1° open-data grids.
The 0.25° point source uses Open-Meteo; the 9 km point source uses the
pressure-level download and its surface companion. Older archived
soundings can remain available after their direct map files expire.
Snow depth uses snow density to convert water equivalent to physical depth;
gusts and MUCAPE retain ECMWF's own interval and parcel definitions.

### Playback and overlays

**Load hours** saves the selected panels' forecast
frames and required contours or winds to disk. Its details button separates
**Saved to cache** from **Ready in memory**: playback retains a rolling set of
frames in RAM and reads other saved hours as needed. The details show missing
or failed hours, with **Check cache** and retry actions. **Stop** cancels unused
transfers; work still needed by a visible panel or another preload continues.
Forecast map files are retained for up to **48 hours after use**, within a
**2 GiB** limit. **Settings → Storage** can clear them sooner.

**Smooth** is the default field rendering. Choose **Sharp** when you want to
see the grid cells explicitly. Smooth interpolation changes the display; the
hover readout comes from the model field.

The layer controls offer SPC categorical, tornado, wind, and hail outlooks,
radar, satellite imagery, surface observations, and storm reports. Open the
controls for the active panel to configure its overlays. Click a report or
observation for its time, location, measured values, remarks, and source.
Each panel keeps its own storm-report hazard filter and event window. Changing
one panel preserves the other panels' choices, including after a restart.
Wind barbs become denser as you zoom in. Borders and land outlines remain
visible above filled overlays.

Select **Radar → Composite Reflectivity** under Parameters on a GFS run to
view simulated echoes. Live Tracking shows the observed radar separately.

Choose **GDPS** in the Global model group to view Environment and Climate
Change Canada's 15 km forecast grids. Its 00Z and 12Z runs share the
three-hour forecast selection through F240 with GDPS point soundings. The
picker shows the fields available for the selected time: pressure, height and
wind, surface conditions, precipitation, snow depth, CAPE, and lapse rate.
The freezing rain, sleet, and snow rates average the published amounts over
the preceding three hours. GDPS CAPE uses the model's native diagnostic.
Composite reflectivity and precipitable water are not in this GDPS catalogue.

Turn on **Isobars** in the Model Viewer layer controls for the active panel.
On supported HRRR, GFS, GDPS, and ECMWF runs, smooth mean sea-level pressure lines
follow the selected forecast hour with 4 hPa spacing, or 2 hPa on surface wind maps. The
layer has its own opacity control and can be used over a different shaded
field. If mean sea-level pressure is unavailable, the layer stays empty.

An incomplete-layer notice identifies failed imagery
or wind/contour overlays and offers **Retry layers**. If an earlier image is
retained, its timestamp is shown in the notice. A failed renderer is reported
in its own panel with **Reload maps**; the chosen products and camera are kept.

The point inspector separates the selected parameter from **Forecast &
source** details. Hide or close the inspector when you need more map space.

## Soundings

### Fetch an observed or forecast sounding

Open **Soundings** and choose a source:

- **Obs.** — select a station, UTC date and launch hour, and provider. The
  automatic option tries the University of Wyoming, then IEM RAOB. Choose
  **NOAA IGRA archive** explicitly for IGRA v2 records.
- **Model** — choose a model, run, forecast hour, latitude, and longitude.
- **ERA5** — choose an analysis date/hour and point. Source installations need
  the ERA5 dependencies and a configured CDS account, as described in
  [installation.txt](../installation.txt).

Submit the form to load the profile. Provider or input errors appear beside the
form with a retry action. Use **Hide sources** to give the image more room;
**Show sources** brings the form back. The open-sounding list switches between
profiles already loaded during the current backend session.

**Stop download** cancels a model request and removes
that attempt's temporary files after its I/O stops. Provider calls stop at
their cancellation checkpoints; an already-running decoder may need to finish.

### Import a point-sounding file

1. Open **Soundings → File** and leave **Import format** on **Point sounding**.
2. Choose **Browse files**, select a file, then choose **Open sounding**.
3. Use **Change file** to select another input.

A file containing multiple profiles has a **Sounding
time (UTC)** selector above the image. Every file time is available, including
entries with no date. Open it and use arrow keys, Home/End and Enter, or choose
a time with the pointer. Edits and undo histories belong to each time;
switching back restores them. Copy and PNG export use the selected profile.
Closing the file asks before discarding local work on any of its times.

Supported inputs include NPZ point soundings, SPC text, BUFKIT, PECAN, and UWyo
text or saved HTML. The upload limit is **5 MiB**. A WRF column previously
exported to NPZ uses this same workflow. Empty files, oversized files, and
unrecognized contents produce an error without changing the source file.

Try the bundled
[HRRR NPZ](../examples/soundings/hrrr_point_36.68N_95.66W_f018.npz) for an
offline first import.

### Import raw WRF-ARW output

Raw WRF datasets use local extraction rather than the point-file upload:

1. In **Soundings → File**, set **Import format** to **Raw WRF dataset**.
2. Paste the **full local path** to your `wrfout` or NetCDF file, then choose
   **Read WRF file**.
3. Select a **Forecast time (UTC)** from the times actually present in the
   dataset.
4. Enter latitude in degrees north and longitude in degrees east. Western
   longitudes are negative. The initial coordinates are the domain centre.
5. Choose **Open WRF sounding**.

The backend checks that the point is within the dataset's real grid perimeter
and extracts only the requested point and time. Large datasets stay on disk;
the 5 MiB point-upload limit does not apply to this path. The input dataset is
read without modification. Source setups need the `wrf` extra and a capable
NetCDF backend. The CLI equivalent is [`wrf-extract`](#4-wrf-arw-model-output-wrf-extract).

### Inspect, edit, and save a sounding

The viewer displays the native Skew-T, hodograph, and scientific panels. When
the sounding location is visible in Model Viewer, the image can include a
locator captured from that map. It uses the OpenStreetMap-based basemap and
displayed layers, with a point marker, a border and a place name in the header.
The 6.4× crop is centered near the sounding point. The locator also appears
in saved and copied sounding PNGs. Hidden model fields produce a basemap
locator.
Mismatched model runs or valid times, off-screen locations and unavailable map
captures leave the original sounding image usable. Live Tracking locators are
not included.

#### Severe parcels and the hodograph

In **Severe**, compare CAPE, ECAPE, 3CAPE and 6CAPE in J/kg for the SFC,
ML, FCST and MU parcels. Under **Controls → Chart panels → Parcel table
columns**, choose **LFC / EL / MPL** to put heights in the table instead.
The choice follows the profile into the PNG. See [parcel definitions](sounding_parameter_guide.md#parcel-definitions)
for the starting layer of each parcel.

Open **Controls → Hodograph**. **Trace top** defaults to 150 mb. Choose
200 mb to shorten the trace or 100 mb to extend it if winds are available.
**Center and zoom** can fit the trace or centre on the right mover, left
mover, mean wind or wind origin. Use **Wind vectors** to show all vectors,
both movers, one mover or the trace alone. Winter defaults to the trace
alone. See [storm-relative winds](sounding_parameter_guide.md#wind-and-storm-relative-parameters).

#### Winter view

Choose **Severe** or **Winter** above **Profile** in Sounding
controls. Both modes use the same image dimensions and compact forecast/version
header. Severe uses the existing composition. Winter retains
the Skew-T, wind-speed strip, inferred temperature advection, model omega meter
and ground-relative hodograph in the severe layout's positions. It removes the
Skew-T lapse-rate annotation and parcel overlays. Four tall 0–3 km
temperature/wet-bulb, humidity, wind and theta-e profiles occupy the lower-right
chart positions and share the severe charts' native frames, grids and axes.
Below the hodograph, Bourgouin/Birk and SPC precipitation estimates share one
Estimated SFC PTYPE heading above their two method columns, with the
precipitation source spanning the next two slots. The inset row's bottom
border aligns with the Skew-T frame above its temperature-axis labels.
The source area also shows **Possible hazard**, using the same label and color
as the severe view. This is separate from precipitation phase: a profile may
show **Snow** and **BLIZZARD** together. The possible-hazard flag is profile
guidance and does not establish blizzard visibility or duration.
The lower-left severe diagnostic bank is replaced by
thermal layers, DGZ/OPRH and snow ratio, cold/PBL winds, snow-squall parameter,
and freezing-fog/drizzle ingredient checks. Winter has no parcel selector,
parcel table, parcel traces or parcel-level labels. Mode changes retain edits, selected
times and the severe panel choices. The chosen weather mode remains active
when opening another sounding. Both modes support inspection, editing, undo,
copy and HD/UHD PNG export.

Winter readouts are profile guidance: the experimental layer-based
Bourgouin/Birk method and existing SPC/SHARPpy method are shown separately,
including disagreement. Fog/drizzle checks show met, unmet and unavailable
ingredients, not calibrated risk. The moisture screen does not measure icing
severity or cloud liquid water. Missing omega is shown as unavailable. The temperature-based
Kuchera ratio is conditional on snow and is not a snowfall forecast. See the
[winter methods](sounding_parameter_guide.md#winter-weather-composition) for
layer definitions and limitations.

The winter image shows compact source references for fog, PBL/blowing-snow
context, snow squalls and drizzle in place of the corresponding guide footers.
See the [winter panel references](sounding_parameter_guide.md#winter-panel-references)
for links and the distinction between research context and implemented methods.

#### Edit and export a profile

- **Inspect** — use the zoom buttons, actual-pixel percentage, or **Fit sounding
  to view**; drag the image to pan.
- **Edit profile** — select a plotted profile point or choose a **Profile level**,
  review the level's values, and apply a change. The backend recalculates the
  profile and image.
- **Undo edit**, **Redo edit**, and **Reset profile** — move through edits or
  restore the imported/fetched profile. Edits do not overwrite its input file.
- **Image resolution** — choose **HD · lossless** or **UHD · lossless**. Higher
  resolution takes longer to render and uses more memory.
- Use the parcel and scientific-panel selectors to choose the displayed
  analysis, then copy or download the image from the viewer toolbar.

Opening a file and rendering its image are separate operations. The first image
can take longer while the render worker starts.

### Animate a sounding

In **Soundings → Controls**, choose **Animate sounding** for a
deterministic point forecast or a file containing multiple profiles. Choose
2–12 forecast hours from the same model run and location, or file profiles in
collection order, and select **Prepare playback**. All profiles load before
rendering. The plot range is measured across the complete selection and
fixed for every frame. Use **Play / Pause** and the frame slider to inspect
the sequence. **Create GIF** and **Create WebP** use the prepared images;
neither adds transition frames. Both Severe and Winter layouts are supported,
using the current image quality, theme and each hour's saved profile edits.
The open-sounding list and currently displayed forecast hour are preserved.
Observed or archive files with only one profile, and box-averaged forecasts,
do not offer animation. A single currently displayed map crop is not reused
across different sounding hours, because its weather overlays could be wrong.

### Recovering a sounding session

Open soundings are saved automatically on this device. After an accidental exit,
Alt+F4 or a normal close, reopening offers **Restore previous session**. This
reopens the original profiles with completed edits and undo/redo history, selected
times, the active sounding, chart options, parcel choice and Severe/Winter view.
The original source data is copied once; subsequent checkpoints save the edited
view state. Restoration does not need to download the source again and regenerates
images with the current renderer.

Check **Recovery copy saved on this device** below the sounding controls before
exiting. Saving failures are shown there with a retry action. An exit during a
write retains the last complete checkpoint; unapplied editor inputs and unfinished
recalculations are not saved. Recovery supports the app's 12 open soundings and
the existing 5 MiB per-source import limit. Browser storage quotas still apply.

**Not now** keeps the previous session available from the sounding controls.
**Start fresh** removes that saved previous session while preserving any soundings
opened since launch. Explicitly closing a sounding removes it from the current
checkpoint. A backend restart also offers the saved session instead of silently
discarding it. Another window on the same origin cannot overwrite an active
window's recovery copy.

Recovery storage is separate from temporary weather caches, so cache cleanup can
continue normally. Recovery remains local to this device and app/browser origin;
it does not sync between installations, browsers or preview ports. Removing app
or browser site data removes recovery copies. Keep original input files and
exported images for long-term storage.

## Live Tracking

Open **Live Tracking** for radar, GOES imagery, surface observations, NWS
warnings and watches, SPC outlooks, and storm reports. It has its own saved
layers and products, with one, two, or four synchronized panels.
Live Tracking uses the flat map; Model Viewer keeps its saved projection.

### Choose a radar and tilt

In a split layout, select the panel first. Each panel keeps its own radar
network filter. Check **Layers → Legend** for the active provider's credit.

Use **Network** to narrow the radar list, **Site** to select the nearest radar or
pin an antenna, **Site Product** to choose a product, and **Site Tilt** to choose
a verified available elevation where the provider offers one. Selecting a
network selects a nearby site in that network and centers the map on it. The
map and site controls use radar codes such as `KTLX` for Oklahoma City and
`NOHUR` for OPERA's Hurum site. Search by code or place name. The site list
includes the place and network for reference. Click any radar site label on
the map to select that site on the panel; the selected site border turns green,
and unavailable site borders are highlighted in red.

The German DWD network provides precipitation-scan reflectivity at 17 sites; its
scan elevation varies with direction, so it has no selectable tilt. Weak DWD
returns below 0 dBZ are transparent, and clutter-flagged gates are masked.
The **Europe · OPERA** network lists participating stations discovered from
EUMETNET. Compatible scans show Doppler-filtered reflectivity at the lowest
available elevation, with returns below 0 dBZ transparent. OPERA stations may
appear in the list even when their current format, licence, or scan is not
supported; a listing does not guarantee a usable scan. German antennas use the
separate DWD network to avoid duplicate site markers. Availability depends on
the provider and the selected time.
Additional Météo-France sites in France and its overseas territories are
available via MRRL. These converted scans offer reflectivity at the lowest
available elevation; they do not offer velocity or selectable tilts. The
displayed scan time is the time supplied in the converted file.
Enhanced Echo Tops uses the full volume, so its tilt control is disabled. The
toolbar and Layers controls edit the active panel.

Hover over native radar to read Base Reflectivity in dBZ, Velocity in mph,
unitless Correlation Coefficient, or Enhanced Echo Tops in thousands of feet.
The readout identifies the site and product, preserves missing and range-folded
gates, and marks lower-bound echo-top heights with **≥**. Image-only products
without numeric calibration do not expose measured hover values.

### Replay a scan

Live radar loads the provider's latest available scan automatically. **Radar
time** shows its actual UTC time and age; a delayed scan is identified. Use the
timeline to step, scrub, or animate up to the past **60 minutes** when the
provider supplies history. Scan intervals vary, so multiple requested times can
resolve to the same scan. Radar history uses a recent scan at or before the
selected time, and the radar time shows the scan's actual time. Playback loads
frames as needed and returns to live
at the present; **Live** also returns immediately. An unavailable scan is
reported rather than substituted silently. Selecting a different radar site or
switching to the mosaic stops playback and returns to the latest live scan.

### Observations and storage

Open **Layers** and turn on the weather layers you want to inspect. Click a
warning or watch to read the full NWS bulletin and any instructions. If alerts
overlap, use the next alert button in the popup. Click a storm report or a
surface observation for its readings, time and source. Surface observations
also show the original METAR or SPECI when available. In Model Viewer, choose
**Select forecast point** in the report to use that location for a sounding.

The local app also offers **Spotter Network** positions updated within the
last ten minutes. Click a marker for its last position, update time and any
reported movement. Spotter refresh pauses while you view earlier radar frames.
Drag any popup by its heading. Click outside a spotter popup to dismiss it.
Other reports stay open while you use the map. Use **Esc** or the close button
to dismiss them.

Downloaded live data appears in **Settings → Storage**. Caches are bounded and
cleared when the app session closes. Clearing the cache also removes loaded
live overlays from memory. The app requests them again when needed.
Desktop session cleanup waits for the bridge and its render workers to exit
and retries briefly if Windows still has a file open. After an interrupted or
forced process exit, the next launch recovers identifiable abandoned sessions;
it also checks again every 30 seconds. Recovery skips active sessions and paths
containing links or junctions. Saved exports, preferences and reusable weather
caches keep their existing storage rules.
See the [worldwide radar inventory](worldwide-radar-research.md) for source
coverage, attribution, limitations and other providers researched.

## Settings and troubleshooting

**Settings** saves appearance, forecast playback, and map rendering choices on
this device. Device diagnostics show the graphics capabilities used by the map.
Reduced-motion preferences are respected by interface transitions.

If a request fails, check its inline message and **Logs**. Copy the diagnostic
summary to share the operation, provider, time and recovery action.
For an HRRR **height_not_strictly_increasing** error, check the model run,
hour and coordinates. The reader keeps the model surface and skips an
overlapping near-surface pressure level. It still rejects profiles with
invalid height ordering aloft.

For source development, confirm that the selected
Python environment has `sharpmod` and its required extras installed. Desktop
development discovers `.gribenv`, then `.venv`; an explicit `SHARPPY_PYTHON`
takes priority and must name an existing interpreter by absolute path.

A live browser preview runs with `npm run dev:browser`; fixture preview uses
`npm run dev:fixture` and contains sample data. These are development modes,
described in [Frontend architecture](frontend/ARCHITECTURE.md#running-the-interface).

## 1. University of Wyoming soundings (`uwyo-sounding`)

Search the bundled station catalogue offline. Fetching the actual launch
requires a connection to the University of Wyoming archive.

### List / search stations

```bash
# List every station, or filter by id/name substring
uwyo-sounding list
uwyo-sounding list --grep norman
uwyo-sounding list --grep ", Japan"

# Resolve a specific query (exact id returns just that station)
uwyo-sounding search 72357
uwyo-sounding search "Dodge City" --limit 5
```

Output columns are `ID  NAME  LAT  LON  SRC` (SRC is the UWyo data source, e.g.
`FM35` / `BUFR`).

### Fetch an observed sounding

```bash
# uwyo-sounding fetch <station> <UTC time> [--out FILE.npz] [--loc LABEL] [--render [PNG]]

# Station id + time -> writes uwyo_72357_2024052000.npz
uwyo-sounding fetch 72357 "2024-05-20 00"

# A name query must identify a single station
uwyo-sounding fetch "Norman/Max Westheimer" "2024-05-20 00" --out oun.npz

# Fetch the profile and render a PNG in one step
uwyo-sounding fetch 72357 "2024-05-20 00" --out oun.npz --render oun.png
uwyo-sounding fetch 72357 "2024-05-20 00" --render        # PNG in rendered_soundings
```

Time accepts `YYYY-MM-DD HH` (UTC), `YYYY-MM-DD HH:MM`, or ISO-8601. Radiosondes
are typically launched at **00Z** and **12Z** (some sites also 06Z/18Z), while
the launch selector also offers 03Z/09Z/15Z/21Z for special launches.

### Python API

Fetch the Norman, Oklahoma launch from the University of Wyoming archive.
Use station ID `72357` because searching for `Norman` also finds stations
in Canada and Jamaica. The decoder treats the time as UTC.

```python
from datetime import datetime
from sharpmod.io.uwyo_decoder import UWyo_Decoder

decoder = UWyo_Decoder(full_catalog=True)
station = decoder.resolve_station("72357")
launch = datetime(2024, 5, 20, 0)
profile = decoder.fetch(station.id, launch)

print(profile.pres[0], profile.tmpc[0], profile.wspd[0])
```

The first row gives pressure in hPa, temperature in °C and wind speed
in knots. To find another ID offline, call
`UWyo_Decoder.search_stations("denver")`.

If a launch is missing, use the [observed-sounding command](#redundant-observed-source-observed-sounding)
to try another archive. For other inputs, see the Python examples for
[ERA5](#python-api-for-era5), [WRF](#python-api-for-wrf) and [PNG rendering](#python-api-for-rendering).

### Redundant observed source (`observed-sounding`)

The command tries the University of Wyoming first, then Iowa Environmental
Mesonet (IEM) RAOB. Every level in the profile comes from the same archive.
The `.npz` and JSON sidecar record the provider, station, request URL and
any earlier failed attempt.

```bash
observed-sounding providers
observed-sounding fetch 72357 "2024-05-20 00" --out oun.npz

# Request only the named archive
observed-sounding fetch KOUN "2024-05-20 00" --provider iem --out oun_iem.npz
```

Select `--provider igra2` explicitly for the NOAA IGRA v2 archive.
The IEM adapter uses Iowa State University's public RAOB JSON service and its
RAOB station catalogue. It accepts IEM station IDs, WMO numbers, or an
unambiguous station name. Programmatic callers can pass an explicit provider
order to `sharpmod.observations.fetch_observed(...)`.

### Rebuilding the station catalogue (rarely needed)

The bundled catalogue lives at `sharpmod/resources/uwyo_stations.json`. To
refresh it from the live UWyo server:

```bash
python -m sharpmod.tools.build_uwyo_catalog --years 2024 2015
```

---

## 2. ERA5 reanalysis point soundings (`era5-extract`)

Requires the `[era5]` extra (`cdsapi`, `cfgrib`, `xarray`), a free Copernicus
Climate Data Store account, and network access. Accept the ERA5 pressure-level
and single-level dataset licences and copy the credentials from
<https://cds.climate.copernicus.eu/how-to-api> into `$HOME/.cdsapirc`.
The local app uses **Soundings → ERA5** and does not display
credential values.

```bash
# era5-extract "<UTC time>" LAT LON [out.npz] [--loc LABEL] [--render [PNG]]

era5-extract "2024-05-20 00:00" 35.18 -97.44 oun_era5.npz
era5-extract "2024-05-20 00:00" 35.18 -97.44 oun_era5.npz --render
```

It selects the nearest ERA5 grid point (great-circle) and the nearest analysis
time, extracts the vertical column, and writes the `.npz` plus a `.json`
metadata sidecar recording the requested vs. selected coordinates/time.
Retrieval uses the official `reanalysis-era5-pressure-levels` CDS dataset and
requests only the nearest 0.25-degree point, six sounding variables, and all 37
pressure levels. A colocated `reanalysis-era5-single-levels` request supplies
surface pressure/geopotential, 2-m temperature/dewpoint, and 10-m wind. The
extractor drops pressure levels below terrain, inserts that verified ground
row, and fails without writing when the merge or physical profile QC fails.

### Python API for ERA5

```python
from datetime import datetime
from sharpmod.tools import era5_extract

era5_extract.extract(lat=35.18, lon=-97.44,
                     valid_time=datetime(2024, 5, 20, 0),
                     out_path="oun_era5.npz")
```

---

## 3. Public forecast-model point soundings (`model-extract`)

Install the `[era5]` extra for GRIB and Zarr decoding. Forecast retrieval
requires network access. The `sharpmod_rs` extension includes
[oxidize-nwp](https://github.com/ShianMike/oxidize-nwp/tree/04af8e7cba3ccd1e7f87f8498fc94e998aac6ef3) for indexed
NOAA and ECMWF file discovery and inventory parsing. When upgrading a source
checkout, run `sharpmod-rust-sync --force` with Rust 1.89 or newer. No separate
forecast downloader is required. Use `model-extract --list` to see the model
catalog and forecast ranges.

```bash
# model-extract MODEL LAT LON [out.npz] [--run TIME] [--fxx HOUR] [--render [PNG]]

model-extract gfs 35.18 -97.44 --run "2024-05-20 00:00" --fxx 6
model-extract hrrr 35.18 -97.44 --run "2024-05-20 00:00" --fxx 18 --render hrrr.png
model-extract gdps 45.50 -73.60 --run "2026-07-22 00:00" --fxx 6
model-extract ecmwf-9km 35.18 -97.44 --run "2026-10-26 12:00" --fxx 12

# Provider-contract monitoring across recent completed cycles
model-extract gfs --probe --lookback-cycles 8 --require-surface-contract
```

The extractor requests every pressure level published for the chosen model,
not only the standard mandatory levels. Without `--render`, it keeps the
portable `.npz` and `.json` sidecar. With `--render`, the PNG is the served
artifact: the downloaded GRIB subset and transient `.npz`/`.json` are removed
after rendering, including failure cleanup.

Without `--run`, GRIB downloads and probes start at the model catalog's
suggested cycle. The catalog allows two hours for hourly models, ten hours
for ECMWF 9km, and five hours for other models. These are estimates.
Use `--run` to check a newer cycle or request a specific historical run.

The contract probe reports every present and missing ground component.
`--require-surface-contract` returns a failing exit status until all six
components are published, while `--lookback-cycles` avoids mistaking a
not-yet-published wall-clock cycle for provider schema drift.
For GRIB models, add `--open-subset` to test the download and decoder.
If either fails, the probe tries the next older cycle within the lookback
limit and exits with an error if none opens successfully.

**ECMWF 9km** (`ecmwf-ifs-9km`, alias `ecmwf-9km`) uses the IFS forecast
distributed on ECMWF's new 0.1-degree grid. It downloads indexed pressure and
surface subsets and uses the same run's F000 terrain height to complete the
ground row. The 00Z/12Z runs extend to F360; 06Z/18Z stop at F144, with three-hour
steps through F144 and six-hour steps thereafter. This feed is published about
two hours after the 0.25-degree data. The existing ECMWF choice keeps its
Open-Meteo 0.25-degree route. See the
[ECMWF 0.1-degree feed documentation](https://confluence.ecmwf.int/spaces/DAC/pages/738041087/ECMWF+open+data+what+s+new+at+0.1%C2%B0).

Every forecast request must include surface pressure/height, 2-m
temperature/moisture, and both 10-m wind components. The extractor drops every
isobar whose pressure is greater than the selected point's surface pressure
and prepends this verified ground row. It refuses any profile when those
surface fields are missing, preventing provider below-terrain fill from
becoming SHARPpy's surface. Products whose current public inventory lacks this
complete contract report that limitation explicitly rather than producing a
plausible-looking unsafe sounding.

For indexed forecasts, oxidize-nwp locates a GRIB file and its inventory on
the same mirror. SHARPpy checks the message offsets and lengths against the
file size and tries another mirror if the index is unusable. Availability
checks share a time limit across the pressure, surface and terrain files.

GEFS offers three-hour steps through F240 and six-hour steps from F246 to
F384. SHARPpy combines the half-degree A and B files for the same run, lead
and member. This fills the 300 and 400 hPa gaps in the A file and extends
the column to 1 hPa when those levels are published.

NAM and NAM 3 km CONUS use archived files through the 06 UTC run on
3 November 2026. The three CONUS HiResW keys use individual NSSL HREF
archive files through 00 UTC that day. Without `--run`, extraction and
availability checks start at the last scheduled initialization for each
archive. Use `--run` for an earlier date. A forecast may be valid after the
last initialization. Coverage varies by date and hour. Each HiResW
extraction downloads a full member file up to 128 MiB because this archive
lacks remote field indexes.
The available pressure levels can end at 500 hPa, limiting deep-layer
diagnostics. Dewpoint remains missing wherever the source provides no
moisture measurement, such as the top level of some AIFS runs.

HRRR F000 analyses can use the public Zarr point archive. For large NCEP
transfers, SHARPpy can request a geographic subset from NOAA NOMADS. Indexed
subsets at or below 32 MiB prefer byte ranges to avoid the CGI preparation
delay. The range downloader keeps every published pressure level.

Indexed downloads default to four bounded range workers. A coalesced
span is split into balanced fragments when it is large enough to benefit, then
reassembled in byte order under a pinned ETag or Last-Modified identity. A
server without a validator, a rejected parallel transfer, or a partial failure
downgrades to the validated sequential route. If needed, the compatibility
downloader reads the same indexed ranges from the selected source. Set
`SHARPMOD_RANGE_WORKERS=1` for that compatibility path, or 2-8 to tune network
concurrency. This setting never adds decoder threads.

The direct decoder also covers products such as AIGFS, ECMWF-AIFS, and GEFS
that omit a pressure-level vorticity field. It reads the four surface U/V
neighbors needed by the existing finite-difference calculation directly from
two GRIB messages, with cfgrib retained only for unsupported grid layouts.
Multi-point batch groups vectorize both normal columns and wind stencils so a
selected message is unpacked once for every point. HRRR Zarr columns likewise
normalize directly into the compact point contract without constructing an
intermediate xarray dataset.

RRFS-A exposes separate `rrfs-a`, `rrfs-a-alaska`, `rrfs-a-hawaii`,
`rrfs-a-puerto-rico`, and `rrfs-a-north-america` adapters, all F000-F084
hourly. The dedicated RRFS and REFS adapters read the published
NOMADS `.idx` inventory and pull the selected GRIB messages over HTTP byte
ranges with eight workers by default, tuned by `SHARPMOD_RANGE_WORKERS`.

Three RRFS-specific consequences are worth knowing:

- **Only the 00/06/12/18Z cycles are selectable.** The off-hour cycles publish
  a sub-hourly two-dimensional product and no pressure levels, so they cannot
  produce a sounding at any forecast hour.
- **Every sounding needs two files.** `prslev` carries 45 pressure levels
  (1000-2 hPa) and no ground records; `2dfld` carries the complete verified
  ground row and no pressure levels. Both are fetched and concatenated, and a
  provenance sidecar next to the combined file lets a repeat request skip the
  network entirely.
- **There is no omega.** RRFS publishes DZDT (geometric vertical velocity in
  m/s) rather than VVEL, and `omeg` is pressure vertical velocity in Pa/s with
  the opposite sign convention, so those messages are not fetched and vertical
  velocity reads as missing.

NOMADS offers no spatial subsetting for RRFS, so a field plan costs its full
domain footprint: roughly 340 MB for 3-km CONUS or Alaska, 190 MB for 13-km
North America, and 13-35 MB for the 2.5-km Hawaii and Puerto Rico domains. The
payload is cached per model hour rather than per point, so one transfer serves
every point at that run and forecast hour. Prefer `rrfs-a-north-america` for a
cheaper CONUS-covering option.

Standalone RRFS and REFS extractions keep the combined grid and its
provenance file in the model cache's `subsets` directory. Set
`SHARPMOD_MODEL_CACHE` to choose a different cache root. The sounding's
JSON sidecar reports `cache_hit` when a verified grid is reused.
Changing the cache root starts a separate set of downloads.

Canadian `gdps` and `rdps` use ECCC MSC GeoMet's point-value route. The adapter
fetches six surface layers first, skips isobaric layers at or below the point's
surface pressure, then fans out the remaining variable/pressure layers with
four bounded workers,
checks the exact model reference and valid times returned by every layer, and
normalizes the verified ground plus all above-terrain published levels into
the same portable sounding contract. Set
`SHARPMOD_GEOMET_WORKERS` from 1-8 to tune that network fan-out. GDPS supports
00/12Z through F240 every three hours; RDPS supports 00/06/12/18Z through F084
hourly.

Use **Settings → Storage** to inspect downloads and clear cached data.
Use **Stop download** to cancel a pending model profile. For a local
installation, `SHARPMOD_MODEL_CACHE`, `SHARPMOD_MODEL_CACHE_GB` and
`SHARPMOD_MODEL_CACHE_HOURS` control the model cache. Set
`SHARPMOD_POINT_BACKENDS=grib` or `SHARPMOD_HRRR_BACKEND=grib` to bypass the
point routes while troubleshooting. The cache namespace is versioned with the
extraction contract; old entries are shown for inspection but are not reused.
Portable profiles are physically revalidated before cache reuse.

### Resumable batch API and CLI (`model-batch-extract`)

A version-1 JSON job can mix points, forecast hours, models, and members.
Requests sharing the same model/run/hour/member reuse one model-hour download;
local-GRIB point values within that lease are vector-read in one decoder pass,
while distinct hours use a bounded 1-4 worker pool.
Single-point hours retain the optimized point/subregion route and its
GUI-compatible spatial cache key. Multi-point hours retrieve one reusable
field subset and vector-decode all points in that hour.

```json
{
  "version": 1,
  "requests": [
    {"id": "oun-f000", "model": "gfs", "lat": 35.18, "lon": -97.44,
     "run": "2026-07-14T00:00:00Z", "fxx": 0, "output": "oun/f000.npz"},
    {"id": "ict-f000", "model": "gfs", "lat": 37.65, "lon": -97.43,
     "run": "2026-07-14T00:00:00Z", "fxx": 0, "output": "ict/f000.npz"},
    {"id": "oun-f006", "model": "gfs", "lat": 35.18, "lon": -97.44,
     "run": "2026-07-14T00:00:00Z", "fxx": 6, "output": "oun/f006.npz"}
  ]
}
```

```bash
model-batch-extract job.json --output-dir batch-output --workers 2
```

`batch-output/batch-manifest.json` is atomically updated and stores the schema
version, per-request state, cache reuse, checksums, sizes, and errors. A rerun
validates both the `.npz` and JSON checksums before skipping completed work;
failed, cancelled, interrupted, missing, or corrupt requests are retried. Use
`--no-resume` to force every request. Output paths in the job must be relative
to `--output-dir`.

Python callers can use `sharpmod.batch_extract.run_batch(...)` or retain a
`BatchExtractor` and call `cancel()`. `BatchRunResult.items` and
`output_paths` preserve input order, including heterogeneous forecast hours.
Pass `model_hour_cache=` to lease a caller-owned `ModelHourCache`; the batch
runner leaves an external cache alive for timeline/offline reuse.

### Area soundings (`box-extract`)

A *box sounding* samples a latitude and longitude rectangle for one
model, run, forecast hour and member. Gridded sources can share downloads
across points. Point-only providers require individual requests.

Use the [map box tool](#generate-a-box-sounding) for a mean profile on
supported grids. The CLI can also report fields and export sampled points.
The same `sharpmod.box_mean` rules apply to the averaged profile.

Two rules govern the sampling, and both are reported rather than applied
silently. First, the requested spacing is rounded **up** to a whole multiple of
the product's published grid spacing, so no two soundings are drawn from one grid
cell. Second, the lattice is coarsened until it fits the point budget (256 for a
gridded product, 24 for a point-only provider such as Open-Meteo ICON or ECCC
GeoMet, which answer one request per point).

```bash
# Resolve the lattice and cost without downloading
box-extract hrrr 34.0 -99.0 37.0 -95.0 --dry-run

# Extract, then report area statistics and one field as a grid
box-extract hrrr 34.0 -99.0 37.0 -95.0 \
    --output-dir box-output --target-points 64 --field mucape --field srh_3km

# Include the SPC composites and export every point
box-extract hrrr 34.0 -99.0 37.0 -95.0 \
    --output-dir box-output --composites --csv box.csv

# Where do all the ingredients of a mode hold at once, and over how much ground?
box-extract hrrr 34.0 -99.0 37.0 -95.0 \
    --output-dir box-output --screen supercell

# Step the same box through six forecast hours, three hours apart
box-extract hrrr 34.0 -99.0 37.0 -95.0 \
    --output-dir box-output --hours 6 --hour-step 3 --field mucape

# Hand the sampled cells to GIS, tagged with the screen verdict
box-extract hrrr 34.0 -99.0 37.0 -95.0 \
    --output-dir box-output --screen supercell --geojson box.geojson

box-extract --list-fields          # every key; * marks --composites fields
box-extract --list-screens         # every screen and its thresholds
```

Give `--target-points` **or** `--spacing-km`, not both. `--run` accepts ISO 8601
and assumes UTC when no offset is present; omitting it selects the most recent
published cycle, exactly as `model-extract` does. Longitudes may be unwrapped to
express an antimeridian box: `50 170 56 190` is 20 degrees wide, not 340.

`--hours` takes its hours from the model's own published cadence, so it cannot
request an hour the product does not publish; asking past the end of the run is
an argument error rather than a failed download. Each hour is a separate
download — the saving a box gives you applies *within* an hour, not across them —
so `--dry-run` reports the transfer count as well as the sounding count. A
sequence prints a per-hour table with the peak marked, then the peak hour's
field grid, and `--csv`/`--geojson` write every hour into one file with an `fxx`
column.

Exit codes: `0` success, `1` no point could be extracted, `2` invalid arguments
or an unusable box, `130` cancelled.

Use `plan_box_samples` to check the grid before submitting requests. The
analysis below uses the downloaded profiles from that plan.

```python
from sharpmod.box_sounding import BoxRegion, plan_box_samples, box_requests
from sharpmod.box_analysis import FAST_TIER, COMPOSITE_TIER, analyze_box

region = BoxRegion.from_corners(34.0, -99.0, 37.0, -95.0)
plan = plan_box_samples("hrrr", region, target_points=64)
print(plan.shape, plan.spacing_km, plan.estimated_downloads)

# plan -> BatchRequest values for sharpmod.batch_extract
requests = box_requests(plan, run_time=run_dt, fxx=0)

# outputs maps each node's request_id to the .npz written for it
analysis = analyze_box(plan, outputs, tiers=(FAST_TIER,))
stats = analysis.statistics("mucape")
print(stats.minimum, stats.mean, stats.maximum, stats.spread)
print(stats.extreme.lat, stats.extreme.lon)     # where the maximum is
print(analysis.field("mucape"))                  # rows x cols, row 0 = north
print(analysis.ranked("mlcin", limit=5))         # most-capped points first
```

`FAST_TIER` covers parcels, effective inflow, kinematics, and DCAPE through the
shared `sharpmod.backends` contract: about 2.3 ms per point, so a 256-point box
resolves in under a second. `COMPOSITE_TIER` adds the SPC composite indices and
the AMS-literature parameters, which require the upstream SHARPpy
`ConvectiveProfile`: about 424 ms per point. Both read the same cached oracle the
Skew-T does, so a box field and a sounding opened from that cell agree.

`analysis.vertical_transect(field="tmpc", orientation="ew")` returns a
pressure-by-distance slice. Levels below a node's terrain stay `None` rather than
being extrapolated, so the underside of the section is the terrain profile.

#### Averaging a box into one sounding

`sharpmod.box_mean` collapses an extracted box into a single composite profile and
writes it as an ordinary portable sounding, so it opens through the same decode
path as anything else:

```python
from datetime import datetime, timezone

from sharpmod.box_mean import box_mean_profile, write_box_mean_sounding

# outputs maps each node's request_id to the .npz written for it
profile = box_mean_profile(
    outputs, lat=plan.region.center_lat, lon=plan.region.center_lon)
print(profile.describe())
print(profile.members, profile.levels, profile.surface_pressure_hpa)
print(profile.trimmed_below, profile.clamped_dewpoints)

write_box_mean_sounding(
    profile, "box-mean.npz",
    model=plan.model_label, model_key=plan.model_key,
    run_time=run_dt, valid_time=valid_dt, fxx=18,
)
```

Four details of the averaging are deliberate, because each is a place a naive
mean gets the physics wrong:

- **Winds are averaged as `u`/`v` components.** The mean of 350° and 10° is 0°,
  not 180°. Components already in the archive are used as-is; otherwise speed and
  direction are resolved first.
- **Moisture is averaged as mixing ratio**, through the application's own
  `sharppy.sharptab.thermo`, and converted back. Averaging dewpoint directly
  biases the column dry.
- **The averaged dewpoint is clamped to the averaged temperature.** Saturation
  mixing ratio is convex in temperature, so by Jensen's inequality the mean of
  several subsaturated members can exceed saturation at the mean temperature.
  `clamped_dewpoints` counts how often that happened.
- **Only the layer every member shares is averaged.** The mean starts at the
  highest ground in the box; `trimmed_below` and `trimmed_above` report the
  levels the deepest member had that the shared layer could not use. A box
  straddling too much terrain to share two levels is refused rather than fudged.

A member that cannot be read is counted in `requested` but excluded from
`members`, so a partly-failed extraction still averages and says so. Fewer than
two readable members raises `BoxMeanError`: that is a point, not an area.

Leaving `loc` unset writes a coordinate label, which is what makes the automatic
town lookup resolve the centre of the box — exactly as a single-point fetch does
when no label is typed. The JSON sidecar records `box_mean`, the member count,
the trim counts, the clamp count, and a note repeating the caveat below.

The written `model` field carries the average — `HRRR box mean of 49` — because
that is the string the Skew-T prints in its own title, so the plot itself says
what it is. The plain product name stays in the sidecar as `model_label` for
anything reading provenance. Passing `box=(lat0, lon0, lat1, lon1)` records the
sampled rectangle as `box_mean_bounds`, which the sounding's locator inset reads
to outline the area and to widen its view until the whole rectangle fits.

**The derived parameters of the mean sounding are not the mean of the members'
parameters.** CAPE of the average column is not the average CAPE. Averaging
smooths the extremes, so treat a mean sounding as a description of the airmass
and use the field map when the extreme is the question.

#### Ingredient screens

One field answers "where is CAPE largest". A forecaster usually wants "where are
all of these true at once". A `Criterion` is one threshold on one parameter, and a
group of them is combined with AND:

```python
from sharpmod.box_analysis import Criterion, screen, screen_names

criteria = (
    Criterion("mucape", minimum=500.0),
    Criterion("shear_6km", minimum=35.0),
    Criterion("srh_3km", minimum=100.0),
)
mask = analysis.mask(criteria)            # rows x cols of True / False / None
result = analysis.coverage(criteria)
print(result.count, result.fraction, result.area_km2)
print(result.describe())

print(screen_names())                     # the seven named screens
analysis.coverage("supercell")            # a screen name works anywhere criteria do
analysis.screens()                        # only screens this box can actually evaluate
```

`Criterion.matches()` is **tri-state**: `True`, `False`, or `None` when the box
has no value for that parameter at that point. A missing field is never counted as
a failure, because "unread" and "unfavourable" are different claims — an
unextracted point must not be shaded as ruled out. A definite `False` still wins
over a missing field, so one satisfied-but-incomplete ingredient cannot rescue a
point that has already failed another.

`CoverageResult.fraction` divides by the points that were actually **evaluated**,
not by every point in the lattice, so a box straddling the domain edge reports the
fraction of the area it could read rather than understating itself. `.unknown`
carries the count that could not be evaluated and `.conclusive` is false when any
remain, so the ambiguity is visible instead of rounded away.

The seven screens in `INGREDIENT_SCREENS` — surface-based storms, organized
convection, supercell, tornado ingredients, large hail ingredients, damaging wind
ingredients, elevated convection — are **screening heuristics for narrowing
attention, not official products and not a forecast**. Every one uses fast-tier
fields only, so a screen resolves without paying for the composite tier, and every
threshold is deliberately permissive so a screen does not hide a marginal signal.

#### Spread across the box

An envelope reduces every sounding in the box to a per-level band, which is what
separates one airmass from a boundary inside the area:

```python
env = analysis.envelope(field="tmpc", percentiles=(10.0, 90.0))
print(env.soundings)                 # how many columns contributed
print(env.spread_at(700.0))          # max - min at 700 hPa
print(env.widest_level)              # where the box disagrees with itself most
```

`minimum`, `low`, `median`, `high`, `maximum`, and `counts` are per-level and
parallel to `levels`. A level below every grid point's terrain gets `None`
statistics and a count of zero rather than a band inferred from nothing, so the
sounding count thins near the ground instead of the band quietly widening there.
`columns` keeps the individual traces, which is what distinguishes a smooth
gradient from two distinct airmasses that happen to share a range.

#### Boxes through forecast time

`box_sequence_requests` samples the same lattice at several hours, and each hour
lands in its own `f###/` subdirectory so a single hour can be analysed alone:

```python
from sharpmod.box_sounding import box_sequence_requests, normalize_hours
from sharpmod.box_analysis import analyze_box_sequence

hours = normalize_hours((0, 3, 6, 9))
requests = box_sequence_requests(plan, run_time=run_dt, hours=hours)

# outputs_by_hour maps each hour to that hour's {request_id: npz path}
seq = analyze_box_sequence(plan, outputs_by_hour, tiers=(FAST_TIER,))
print(seq.summary("mucape"))              # per-hour table, peak marked
print(seq.peak_hour("mucape"))            # honours notable-high vs notable-low
print(seq.peak_coverage_hour("supercell"))
print(seq.statistics_series("mucape"))
print(seq.at(6).field("mucape"))          # one hour behaves like any BoxAnalysis
```

`available_parameters()` is the **intersection** across hours, not the union, so a
field selected in a viewer cannot vanish as the hour changes. Hours are capped at
twelve and the total hour-by-point count at 1024, because each hour is a separate
download.

#### Exporting a box

`sharpmod.box_export` accepts either a `BoxAnalysis` or a `BoxSequence`.
Both use the same output format.

```python
from sharpmod.box_export import write_box_csv, write_box_geojson

write_box_csv(analysis, "box.csv", criteria="supercell")
write_box_geojson(seq, "box.geojson")     # every hour, one file
```

GeoJSON features are the sampled **cells** as polygons, not bare points, because
what the model asserts is a value over an area of one grid spacing; a final
feature carries the box outline. A cell crossing the antimeridian is split into a
`MultiPolygon` per RFC 7946. A missing value is an empty CSV field and an explicit
`null` in GeoJSON — never `0` and never `-9999` — and the writer refuses to emit
`NaN` or `Infinity`, so the file is valid JSON for consumers that reject those.

---

## 4. WRF-ARW model output (`wrf-extract`)

Requires the `[wrf]` extra (`xarray`, `netCDF4`). Reads a raw `wrfout*` NetCDF
file, selects the nearest grid point, destaggers the vertical and wind grids,
rotates winds to earth-relative (`COSALPHA`/`SINALPHA`), and writes the `.npz`.
In the desktop app, [Soundings → File → Raw WRF dataset](#import-raw-wrf-arw-output)
reads the grid and forecast times before you select a point.

```bash
# wrf-extract WRFOUT LAT LON [out.npz] [--time "<UTC>"] [--loc LABEL] [--render [PNG]]

wrf-extract wrfout_d01_2024-05-20_00:00:00 35.18 -97.44 wrf_oun.npz
wrf-extract wrfout_d01_2024-05-20_00:00:00 35.18 -97.44 wrf_oun.npz \
    --time "2024-05-20 00:00" --render
```

If the file holds several times, `--time` picks the nearest; omit it to use the
first time in the file.

### Python API for WRF

```python
from sharpmod.tools import wrf_extract

wrf_extract.extract("wrfout_d01_2024-05-20_00:00:00",
                    lat=35.18, lon=-97.44,
                    out_path="wrf_oun.npz",
                    valid_time="2024-05-20 00:00")
```

---

## 5. Rendering soundings (`sharpmod-render`)

Render a Severe or Winter PNG from a local file. The
[render stack](../README.md#get-started) runs headlessly.

```bash
# sharpmod-render <input> [output.png]

sharpmod-render oun.npz oun.png
sharpmod-render oun.npz oun_ml.png --parcel ML
sharpmod-render oun.npz oun_uhd.png --uhd
sharpmod-render oun.npz oun_lossless.png --lossless
sharpmod-render oun.npz --out oun_winter.png --sounding-mode winter --uhd --json
sharpmod-render examples/soundings/14061619.OAX oax.png
sharpmod-render examples/soundings/hrrr_kbvo_20260625_06z.buf kbvo.png
```

Supported inputs: the `.npz` point sounding (UWyo/ERA5/WRF/HRRR), SPC tabular
(`.spc` / `.OAX`), BUFKIT (`.buf`), PECAN, and WRF-ARW text soundings.
CLI rendering defaults to a 2x HD PNG; pass `--uhd` or `--image-mode uhd` for
the larger 2.8x export, or `--lossless` / `--image-mode lossless` for the
original-size compact/lossless PNG.

CLI images omit the locator map, including extraction commands with `--render`.
An explicit `sharpmod-render --locator-overlay SPEC` request enables the locator
with the requested overlay.

Use `--sounding-mode winter` for the Winter layout. It has no parcel display.
`--json` reports the saved PNG's path, dimensions and byte length for scripts;
see [using sounding images in another app](SOUNDING_IMAGE_INTEGRATION.md).

Choose the parcel visualized on the Skew-T with `--parcel SFC`, `--parcel ML`,
`--parcel FCST`, `--parcel MU`, `--parcel EFF`, or `--parcel USER`. Parcel keys
are case-insensitive and default to `MU`.

### Python API for rendering

Render the saved Norman profile with the default most-unstable parcel or
select the surface parcel explicitly.

```python
from sharpmod.render import render
render("oun.npz", "oun.png")
render("oun.npz", "oun_sfc.png", parcel="SFC")

# Or the thin helper used by the extractor CLIs:
from sharpmod.tools import render_npz
render_npz("oun.npz")                 # -> rendered_soundings/oun.png
```

### Useful environment variables

| Variable | Default | Effect |
|---|---|---|
| `QT_QPA_PLATFORM` | `offscreen` | Qt platform; leave as `offscreen` for headless PNG output |
| `CHART_FONT` | `Space Grotesk` | Chart font family (empty string uses SHARPpy's default) |
| `SHARPMOD_HD_SCALE` | `2.0` | Pixel scale for HD PNG exports |
| `SHARPMOD_UHD_SCALE` | `2.8` | Pixel scale for UHD PNG exports |

```bash
# Example: force headless explicitly (the renderer already defaults to it)
QT_QPA_PLATFORM=offscreen sharpmod-render oun.npz oun.png
```

On Windows PowerShell, set env vars with `$env:QT_QPA_PLATFORM = "offscreen"`
before the command.

---

## End-to-end recipes

**Fetch a Norman, Oklahoma launch at 00 UTC and render a PNG**

```bash
observed-sounding fetch 72357 "2024-05-20 00" --out oun.npz --render oun.png
```

**Find a station by name and render the launch**

```bash
uwyo-sounding search "Dodge City"          # note the id (72451)
uwyo-sounding fetch 72451 "2024-05-20 12" --render
```

**Extract an ERA5 column near Denver**

```bash
era5-extract "2024-05-20 00:00" 39.77 -104.87 dnr_era5.npz --render
```

**Extract a column from a WRF run**

```bash
wrf-extract wrfout_d02_2024-05-20_00:00:00 41.32 -96.37 oax_wrf.npz --render
```

---

## Troubleshooting

- **`sharpmod-render` errors about `sharppy` / `sutils` / a Qt enum** — the
  render stack isn't installed (or not Qt6-compatible). Run
  `python scripts/install_sharppy_compat.py` (see
  [installation.txt](../installation.txt)).
- **`uwyo-sounding fetch` says the station/time is unavailable** — that site
  didn't report at that hour; try 00Z or 12Z, a nearby date, or use
  `observed-sounding fetch` for the explicit IEM fallback.
- **A batch manifest belongs to a different job** — choose a new manifest or
  output directory; the resume guard intentionally refuses to mix job specs.
- **`era5-extract` / `wrf-extract` import errors** — install the matching extra:
  `pip install -e ".[era5]"` or `pip install -e ".[wrf]"`.
- **`era5-extract` reports missing CDS credentials** — create a free CDS
  account, accept the ERA5 pressure-level and single-level dataset licences,
  then copy the API profile into `$HOME/.cdsapirc` from
  <https://cds.climate.copernicus.eu/how-to-api>.
- **A rendered PNG looks empty / a widget overflows** — extremely degenerate
  input (e.g. constant winds at every level) can overflow the storm-relative
  hodograph; use real data.
- **Windows reports
  `UnicodeEncodeError: 'charmap' codec can't encode...`** — importing
  `sharpmod` now configures Windows stdout/stderr for non-throwing UTF-8 output.
  For a standalone script that never imports this package, launch Python with
  `python -X utf8 ...`.
- **An inline `pwsh -Command` containing `DataObject`, `StringCollection`, or
  `System.Drawing.Image` fails to parse** — keep the statements in a `.ps1`
  file. For sounding images, run
  `pwsh -NoProfile -File scripts/copy-image-to-clipboard.ps1 IMAGE.png`.
- **`grep` is not found on Windows** — repository search examples use ripgrep:
  install it with `winget install BurntSushi.ripgrep.MSVC`, then run `rg`.
