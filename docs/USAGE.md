# SHARPpy Reimagined usage guide

Open a model sounding, compare it with a balloon launch and trace the same level on the Skew-T and hodograph.

**Using 3.12 or earlier?** The upcoming 3.13 release adds the **UI scale**
slider, the **Map Region** menu and more ensemble forecasts. Check your
version in **Settings → Updates**.

## Your first sounding

1. In **Model Viewer**, select **HRRR** and a published run. Choose a forecast
   hour and **Composite Reflectivity** where available.
2. Select **Point sounding**, click inside the grid and choose **Open sounding**.
   In **Soundings → Model**, check the run, forecast hour and coordinates.
   Choose **Open sounding** again to fetch the profile.
3. Check the **valid time** before comparing the forecast with an observation.
   Hover over the temperature trace or hodograph. Both plots mark the same
   level. Switch from **Severe** to **Winter** to inspect the thermal layers
   in the same column.

**Try a saved profile.** Download the [Omaha sounding](../examples/soundings/14061619.OAX)
and open it under **Soundings → File → Point sounding**. At 850 hPa on
16 June 2014 at 19 UTC, the temperature was 21 °C, the dew point was 14 °C
and the wind was from 180° at 50 kt.

## Choose a workflow

- **Compare forecasts.** View [ensemble members](#compare-ensemble-members)
  or [two or four runs](#compare-forecast-runs) at the same valid time.
  To combine nearby grid cells, [average a box](#generate-a-box-sounding).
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
or **Live Tracking**, resume a sounding or start with **Observed**,
**Forecast**, **ERA5 Archive** or **Open a File**. Expand **Model Availability**
to check the provider, suggested run, forecast hour and status for each model.
Use **Refresh** to update the list or expand one model and choose **Check Again**.

Use the navigation rail to switch workspaces, view **Logs** or change
**Settings**. Tab moves between controls, arrow keys move within menus
and Escape closes the open menu.

For the command-line tools, follow the [source setup](../README.md#get-started)
and [dependency guide](../installation.txt). Run `sharpmod-rust-sync` in the
activated environment. To start the desktop interface from a prepared
checkout, run `npm run tauri -- dev` in `frontend/`. The
[Qt interface guide](https://github.com/ShianMike/SHARPpy-Reimagined/blob/v2.0.0/docs/USAGE.md)
applies to the legacy v2 application.

### Application updates

The installed Windows app checks for a stable update at **00:00 and 12:00 UTC**.
If the app is closed or offline, it checks when next available. Choose
**Update now** to review the update or **Later** to hide the notice for
this session. In **Settings → Updates**, use **Check for updates** to check
immediately or **Install update** to review an available version.

Finish any sounding edits and check that your [session is saved](#recovering-a-sounding-session).
If the review warns about unsaved work, choose **Return to soundings**.
When ready, choose **Install update & restart**. The app downloads and
verifies the installer, closes for installation and reopens afterward.
On Linux or macOS, use **Settings → Updates → GitHub Releases** to check
for a package. The web app cannot install desktop updates.

Windows installer and in-app upgrades remove obsolete code, native wheels and
package metadata from the installed backend. Current runtime files, saved
soundings, preferences, exports and recovery sessions are preserved. Installers
and portable copies that you downloaded elsewhere remain under your control.
If cleanup is blocked by a running process or an unsafe linked directory, close
the app, check the installation folder and run the installer again.

The original v3.0.0 app has no updater. Install the current Windows release using
its installer once. Windows users on v3.0.1 and newer can update through
**Settings → Updates**.

To review changes in your installed version, choose **Settings → Updates →
View highlights**. Select a highlight to read its details.

### Interface size and appearance

Open **Settings → Appearance**. On narrow screens, use **Sections** to
find **Appearance**. Set **UI scale** from **70% to 125%** in steps of
5 percentage points. Drag the slider to preview the percentage. Release it
to resize the interface and save the setting on this device. Arrow keys
apply each step immediately. **Reset** restores the default of **80%**.
Map zoom and station symbol sizes stay the same.

Preview **System**, **Light** or **Dark** under **Workspace theme**.
**System** follows your device. Under **Sounding display**, choose **Dark**,
**Light** or **Protanopia** for the chart and its exported images. You can
change the chart colours independently of the workspace theme.

### Display units

In **Settings → Units**, choose original temperature units, Celsius or Fahrenheit,
and wind speeds in knots, km/h, mph or m/s. Readings and editable profile values
use your choices immediately, and they are saved on this device. **Reset units**
restores the defaults. On Beta soundings, only the temperature and dewpoint
readings follow your selection, including in exports and animations. The
Skew-T axis stays in Celsius with a blue 0°C line. Lapse rates use °C/km.
Classic images retain their labelled units.
Wind barbs use knots. Map colours and scientific calculations stay the same.

## Model Viewer

1. Open **Model**. Search across all models or choose **CONUS**, **Global**,
   **Regional** or **Ensemble**. Check the grid spacing and look for
   **Archive** or **Maps only** beside the model name.
2. In **Run · UTC**, choose a date and cycle. Open **Forecast hour** to
   choose a lead time by its valid date and hour in UTC. For example, F006
   on a 12 UTC run is valid at 18 UTC that day.
3. Open **Parameter**. Some models start with a short list. Search the full
   catalogue or choose **Show All**. Hover over or focus a field to preview
   its units, colour scale, description and any limits for that product.
4. Choose **Inspect** for station and weather readouts or **Navigate** to
   pan and zoom without them. This choice applies to all panels in Model
   Viewer and Live Tracking for the session. Click a point for its values
   and source. With the map focused, use the arrow keys to pan and Enter
   to inspect the centre.
5. Step through hours on the timeline or play them in sequence. Use the
   speed and loop controls beside the timeline.

### Map regions and panels

In **Model Viewer** or **Live Tracking**, open **Map Region** with the globe
button. Choose one of 19 regions or select **CONUS** to restore the default
view. All linked maps move together. Your model or pinned radar stays
selected. **Nearest site** follows the map centre.

Check the model outline for coverage. Country names disappear as you zoom
in and return at the default zoom.

Open **Map Layout** and choose **One map**, **Two panels** or **Four panels**.
The panels share map movement and time. Select a panel title before changing
its parameter or layers. Reopening a layout restores its panel settings.
Turn on station labels in **Layers** if needed.

In Model Viewer, the eye button shows or hides the model layer. Look beside
the colour scale on one map or beside the panel title in a split view.
Other layers keep their own settings. Click a point to compare **Panel
Readings** and select a reading to activate its panel.

### Compare ensemble members

1. Choose **Model → Ensemble → GEFS**, a run and a forecast hour.
2. Choose **Two panels** in **Map Layout**. Select the first panel and
   choose a parameter such as 2 m temperature. Open **Field** and select
   **Mean**. In the second panel, choose the same parameter and select
   **Control** or a numbered member.
3. To see where forecasts differ most, search **Parameter** for
   **Temperature Spread**. Larger values mean the members disagree more.
   The available fields and members depend on the run and forecast hour.

When you change parameters, the map keeps the selected member if the new
field offers it. To inspect a profile, select the panel and choose
**Point sounding**. Click inside the grid and choose **Open sounding**.
Check the [member and profile source](#ensemble-soundings) in the Model
form before downloading, especially when the map shows a statistic.

### Compare forecast runs

In **Model Viewer**, choose two or four panels and select a field. Reopen
**Map Layout** and turn on **Compare runs**.
The panels align on the same **valid time**. For example, the 12 UTC run
at F006 and the 15 UTC run at F003 both target 18 UTC. Check the run and
lead time on each panel. A missing field leaves that panel empty.

In four panels, turn on **Compare two parameters** to compare two runs
side by side. Select a panel in each row to choose that row's parameter.
Turn off **Compare runs** before exporting.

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

Open **Export Forecast** beside the timeline with the model layer enabled.
In a split view, use **Area** to choose the active panel or **Whole layout**.
Check the current map in the preview. Choose hours by their valid date and
time in UTC, then set **Resolution** (1280 × 720, 1920 × 1080, 2560 × 1440
or 3840 × 2160).

- **Image** accepts one or more hours. Choose **Create PNG** for a separate
  lossless image per hour. Save individually or choose **Save all** for a
  batch. A single PNG can also be copied where the clipboard supports it.
- **Animation** requires at least two hours. Set **Frame time** and check
  the frame count and loop duration. Choose **Create GIF** or **Create WebP**.
  WebP retains full colour.

The exporter checks each selected panel and hour before capture. Enabled
overlays, including WPC rainfall and winter outlooks, SPC outlooks, storm
reports and isobars, follow each frame's valid time. If a field is unavailable,
change the panel or hours and retry.

**Next 6h** and **Next 12h** select available hours from the displayed hour
through the endpoint. **Every 3h** keeps hours at three-hour intervals from
the first selected hour. Click an hour, then Shift-click another to select
or clear a range. Changing the hours or settings clears the preview of the
finished export. Save it first if you want to keep it. The app remembers the
resolution, frame time and area on this device. Each new export starts with
a fresh hour selection.

With **Whole layout**, the resolution applies to the entire output. Each
panel keeps its parameter, colour scale and overlays. Enable the model layer
in every panel and choose hours available in all of them.

The map is cropped to fit the output without stretching. Each frame includes
the colour scale, model, run, valid time and source credits. Animations loop
through the selected hours without blending frames. **Cancel export** stops
capture and restores the original hour and smoothing settings.

Review the finished animation and choose **Save GIF** or **Save WebP**.
GIF uses a shared palette of up to 256 colours. WebP saves lossless frames
in full colour. **Copy GIF** appears where supported. Windows limits GIF
copies to 16 MiB. The receiving app determines whether a paste stays animated.

The PNG frames together and the completed animation each have a 128 MiB
limit. Choose fewer hours or a smaller resolution if you reach it. If a
single frame is too large for WebP, reduce the resolution.

### Model and field availability

Check the selected **run and forecast hour** before looking for a parameter.
The map catalogue and the point-sounding list have different requirements.

- **GEFS** offers 0.5° maps through F384. Its mean uses the 30 perturbed
  members and excludes the control. **HGEFS** combines 31 GEFS and 31 AIGEFS
  forecasts through F240. Choose a GEFS or AIGEFS number under **Field** to
  see the forecast from that source.
- **ARPEGE/PEARP** offers up to 139 member fields without an API key.
  The mean and temperature spread include the control and 34 perturbed
  members. For precipitation type, **Most likely** shows the most common
  type among members.
- **REPS** probabilities and percentiles use the 20 perturbed members.
  They exclude the control. For **NAEFS**, check the field description.
  A **GEFS mean** includes only the US members, even when other fields
  include Canadian GEPS forecasts.
- **NAM** and **NAM 3 km CONUS** are archive-only choices. Their last run
  was **3 November 2026 at 06 UTC**. Earlier runs depend on archive coverage.
- **NSSL MPAS-HTPO** (through F048) and **NSSL MPAS-RN** (through F084) appear
  when a downloadable CONUS run is available.
- **HRDPS** provides hourly 2.5 km maps through F048. Global **ICON** maps
  extend through F180. **AIGFS**, **HRDPS** and **REFS Mean** are map-only.
  For SPC tornado, hail and damaging wind probabilities, select **REFS Mean**
  and look under **Guidance**. **REFSm1** through **REFSm5** have their own
  fields and point soundings.
- Search for **Updraft Helicity** under **Explicit Convective**. Where the
  hourly fields exist, **Run Max** at 0–3 or 2–5 km AGL is the largest
  value at each grid cell from F001 through the selected hour. Shorter
  maximum periods cover only their labelled interval.
- For **500 mb height anomalies**, compare forecast heights with the
  1990–2019 ERA5 climatology. The product uses 3 dam contours.

Both **ECMWF 0.25°** and **ECMWF 0.1°** offer global maps with height and
wind at five levels, surface temperature, dewpoint, humidity, theta-e and winds,
precipitation and winter-weather fields, most-unstable CAPE and the 700–500 mb
lapse rate. The picker checks the selected run and hour and omits products with
missing ingredients. Maps use ECMWF's direct 0.25° and 0.1° open-data grids.
The 0.25° point source uses Open-Meteo. The 0.1° point source uses the
pressure-level download and its surface companion. Older archived
soundings can remain available after their direct map files expire.
Snow depth uses snow density to convert water equivalent to physical depth;
gusts and MUCAPE retain ECMWF's own interval and parcel definitions.

### Playback and overlays

Open **Forecast hour** and choose **Load Hours** to save the panels' forecast
frames and required contours or winds to disk. **Saved** counts hours on
disk. **Ready** counts hours in memory for playback. Use **Check Cache** to
refresh the counts. Select a failed hour to retry it or choose **Retry
Missing Hours**. **Stop Download** cancels transfers no longer needed by
the visible panels or another download.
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

If a layer fails, choose **Retry** beside that layer in the affected panel.
Check the timestamp if the panel still shows an earlier image or alerts.
If drawing stops, choose **Reload maps** to keep the selected products
and map view.

In the point inspector, expand **Forecast & Source** to check the active
panel's run, forecast hour, valid time and data source.

## Soundings

### Fetch an observed or forecast sounding

Open **Soundings → Sources** and choose a source.

- **Obs.** — enter a station ID or select a station on the map. Check its
  coordinates, then choose a UTC date, launch hour and provider. **Automatic**
  tries the University of Wyoming, then IEM RAOB. Choose **NOAA IGRA archive**
  for IGRA v2 records.
- **Model** — search by name, region or grid spacing. Choose a member if
  prompted. Select the run date, UTC cycle and forecast hour, then enter
  latitude and longitude. Use negative values for south and west.
- **ERA5** — choose **Station** or **Coordinates**, then set the date and
  analysis hour in UTC. Source installations need the ERA5 dependencies
  and a configured CDS account, as described in [installation.txt](../installation.txt).

Choose **Open sounding**. Use **Cancel request** to stop a model download.
An active decoder may need to finish. Your entries and open profiles stay
in place. Switch between loaded profiles in the open-sounding list.

### Ensemble soundings

In **Soundings → Model**, open the model list and choose **Ensemble**.
Use **Member** to select a mean, control or numbered forecast where offered.
Check the note below the selection before downloading. A map may offer
more products than the sounding form.

- **GEFS** defaults to **Control** when selected directly. Control and member
  profiles use 31 pressure levels up to 1 hPa. **Mean** uses 10 levels up to
  10 hPa and excludes the control.
- **AIGEFS** uses the matching GEFS member or mean at the surface. After
  F240, the two models use shared 0.5° grid points. **HGEFS** uses the
  HGEFS mean aloft and the GEFS mean at the surface. For an individual
  HGEFS forecast, select its GEFS or AIGEFS member.
- **NAEFS** maps use bias-corrected forecasts. Soundings use raw data from
  30 GEFS and 20 Canadian GEPS members. Choose a member or **Raw mean** for
  their weighted mean. Values can differ from the map.
- **REPS** offers the 21-member mean, control and 20 perturbed members.
- **ARPEGE/PEARP** offers individual profiles up to 200 hPa. Each PEARP
  sounding downloads about 100–160 MB.
- **ICON-EPS** members differ only at the surface in a sounding. Deterministic
  ICON supplies the upper levels. **ICON-EU-EPS** uses member data where
  available for the selected run and hour. Deterministic ICON-EU supplies
  humidity and the remaining fields.
- **ICON-D2-EPS** profiles end at 500 hPa, which limits deep-layer
  diagnostics.
- **MOGREPS-G** and **MOGREPS-UK** require a member from the selected run.
  For MOGREPS-UK, choose F001 or later for pressure levels.

### Import a point-sounding file

1. Open **Soundings → File** and leave **Format** on **Point sounding**.
2. Choose **Browse files**, select a file, then choose **Open sounding**.
3. Use **Change file** to select another input.

For a file with multiple profiles, open **Controls → Time (UTC)**. The list
includes entries with no date. Choose a time with the pointer or use the
arrow keys, Home, End and Enter. Each time keeps its edits and undo history.
Copy and PNG export use the selected profile.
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

1. In **Soundings → File**, set **Format** to **Raw WRF dataset**.
2. Paste the **full local path** to your `wrfout` or NetCDF file, then choose
   **Read WRF file**.
3. Choose a **Time (UTC)** from the dataset.
4. Enter latitude in degrees north and longitude in degrees east. Western
   longitudes are negative. The initial coordinates are the domain centre.
5. Choose **Open WRF sounding**.

The backend checks that the point is within the dataset's real grid perimeter
and extracts only the requested point and time. Large datasets stay on disk;
the 5 MiB point-upload limit does not apply to this path. The input dataset is
read without modification. Source setups need the `wrf` extra and a capable
NetCDF backend. The CLI equivalent is [`wrf-extract`](#4-wrf-arw-model-output-wrf-extract).

### Inspect, edit, and save a sounding

Choose **Classic** or **Beta** under **Soundings → Controls → Layout**.
Classic is the default. The selection applies to the viewer and PNG export. When
the sounding location is visible in Model Viewer, the image can include a
locator captured from that map. It uses the OpenStreetMap-based basemap and
displayed layers, with a point marker, a border and a place name in the header.
The 6.4× crop is centered near the sounding point. The locator also appears
in saved and copied sounding PNGs. Hidden model fields produce a basemap
locator.
Mismatched model runs or valid times, off-screen locations and unavailable map
captures leave the original sounding image usable. Live Tracking locators are
not included.

#### Reading the Beta image

Select **Sounding Light** in **Settings → Appearance** for off-white plots,
dark labels and separate colors for each trace. The workspace theme stays
independent. Only temperature and dewpoint readings follow **Display Units**.
The Skew-T axis stays in °C and lapse rates use °C/km.

Follow the wind barbs by color. Each one matches its height band on the
hodograph, measured above the site. Hover over the Skew-T to read temperature,
dewpoint, wet-bulb temperature, virtual temperature and wind at one level.
When available, the left strip shows vertical motion in µbar/s. On the right,
the **RH %** strip runs from brown for dry air to green for moist air.
The line moves from 0% at the left to 100% at the right. Gaps indicate
missing readings. Inspect the strip to see the reported percentage.

In **Severe**, the amber dashed line follows the selected rising parcel. The
pink dash-dot line follows the downdraft to its final reported level. The
LCL, LFC, EL and MPL ticks stay at the measured pressures even if their
labels move apart. An upward arrow marks a level above the 100 hPa ceiling.

The **HGZ** bracket marks the hail growth zone. When available, the value
beside it gives CAPE in that layer in J/kg. The lower **Significant Hail**
chart compares the sounding’s SHIP value (vertical marker) with two hail
size groups. Read the mixed-layer EL, LFC and MPL in the parcel table.
The **Composites & Indices** table groups 18 readings to the left of the
hail chart. NSTP and DCP are dimensionless. NSTP needs surface relative
vorticity, so it shows a dash when the source omits that field.
SigSvr uses m³/s³ and TEI uses kelvin.

The four plots on the lower right use height above ground. Streamwiseness shows the
percentages at 0.5, 1 and 3 km along the right edge. Choose **Left mover**
under **Wind vectors** to switch both wind profiles to LM. The potential
temperature plot uses a solid line for θ and a dashed line for θe, both in
kelvin. Each stepwise CIN and CAPE pair comes from a parcel that starts
at the indicated height.

The teal bracket marks the effective inflow layer. **SFC** means the layer
starts at the surface. Elevated layers give both heights in metres above
ground. **ESRH** is the effective storm-relative helicity in m²/s².
The hodograph links the right mover (RM) to the layer base with a solid line
and to its top with a dashed line. For surface-based inflow, the pink line
connects the surface and 500 m winds. Choose **Trace only** to hide these
lines or **Left mover** to move the rays to LM. The table keeps the
right-mover diagnostics.

**Possible Hazard** shows the Classic right-mover result, including PDS
Tornado when diagnosed, alongside the separate SharpTab classification.
Both describe the sounding. Check official watches and warnings separately.

In **Winter**, the dendritic growth zone (DGZ) takes the place of the hail
growth zone (HGZ). Read the three tracks on the right of the Skew-T at the
same pressure as the temperature traces. Gray hatching marks cloud, pink
marks potential icing and amber marks a warm wet-bulb layer. Horizontal
ticks show each layer’s top and base. Gaps separate distinct layers.
Inspect a level to read the pressure bounds of each layer that contains it.

Find the top of the planetary boundary layer (**PBL**), the first freezing
level (**FRZ**) and the first wet-bulb zero (**WB0**) at their individual
pressure ticks. The PBL and DGZ rings on the hodograph show the mean wind
in each layer. They stay visible when the storm-motion vectors are hidden.

The table below the hodograph shows each lowest layer in hPa and metres
above ground. A **+1** means there is one more layer aloft. The other
columns give the precipitation source and snow-growth measurements.
An em dash indicates unavailable data or a layer that was not detected.
The icing screen does not measure severity or liquid water content.

At the bottom, **Freezing checks** counts the criteria met in the freezing
fog and freezing drizzle checklists. **N/A** counts missing inputs.
For example, **2 met · 1 N/A** means two checks passed and one could not
be evaluated. Use Classic for the individual criteria. These counts are
not probabilities.

#### Severe parcels and the hodograph

In **Severe**, compare CAPE, ECAPE, 3CAPE and 6CAPE in J/kg for the SFC,
ML, FCST and MU parcels. In Classic, under **Controls → Chart Panels → Parcel table**,
choose **LFC / EL / MPL** to put heights in the table instead.
The choice follows the profile into the PNG. See [parcel definitions](sounding_parameter_guide.md#parcel-definitions)
for the starting layer of each parcel.

Open **Controls → Hodograph**. **Trace top** defaults to 150 mb. Choose
200 mb to shorten the trace or 100 mb to extend it if winds are available.
**Center** can fit the trace or centre on the right mover, left
mover, mean wind or wind origin. Use **Wind vectors** to show all vectors,
both movers, one mover or the trace alone. Winter defaults to the trace
alone. See [storm-relative winds](sounding_parameter_guide.md#wind-and-storm-relative-parameters).

#### Winter view

Choose **Severe** or **Winter** under **Controls → Mode**.
In Classic, both modes use the same image dimensions and compact forecast/version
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

- **Inspect** — drag the image to pan. Under **View**, zoom in or out,
  fit the width or fit the whole chart. Select the percentage for actual pixels.
- **Edit profile** — drag a plotted point and release it at the new position.
  Press Escape before releasing to cancel. To enter exact values, choose a
  **Profile level**, edit the values and select **Apply**. SHARPpy recalculates
  the profile and redraws the chart.
- **Undo**, **Redo** and **History** let you revisit changes. **Reset**
  restores the original profile. Edits leave the input file unchanged.
- **Resolution** — choose **HD · lossless** or **UHD · lossless**. Higher
  resolution takes longer to render and uses more memory.
- In **Severe**, choose the parcel and diagnostics under **Controls**.
  Under **Export**, choose **Export PNG** or **Copy** where available.

**Settings → Workspace** saves these choices on this device, including the
layout, mode, parcel, tool, hodograph, zoom and export resolution. Inspect
and Edit profile remember their expanded sections separately. A new sounding
uses your last Classic chart choices. Each profile keeps its own chart
overrides, edited levels and undo history. **Reset all settings** restores
the defaults and keeps open soundings and their edits.

Opening a file and rendering its image are separate operations. The first image
can take longer while the render worker starts.

### Animate a sounding

In **Soundings → Controls**, choose **Animate** for a point forecast or a
file containing multiple profiles. Select 2–12 hours from the same run and
location, or file profiles in collection order. An ensemble animation keeps
the selected member or mean. Choose **Prepare playback**. All profiles load
before rendering. The plot range is measured across the complete selection and
fixed for every frame. Use **Play / Pause** and the frame slider to inspect
the sequence. **Create GIF** and **Create WebP** use the prepared images;
neither adds transition frames. Both Severe and Winter layouts are supported,
using the current image quality, theme and each hour's saved profile edits.
In Beta Severe, the four profiles beside the summary keep their scales across frames.
UHD animations use 4864 × 3420 pixels to fit the lossless encoder’s limit.
The UHD still image uses 5120 × 3600 pixels.
The open-sounding list and currently displayed forecast hour are preserved.
Observed or archive files with only one profile, and box-averaged forecasts,
do not offer animation. A single currently displayed map crop is not reused
across different sounding hours, because its weather overlays could be wrong.

### Recovering a sounding session

Open soundings are saved automatically on this device. Before closing the app,
look for **Session saved locally** or **Current session saved** in Soundings.
If saving fails, choose **Retry recovery save** when available. Recovery uses
the last completed save. It excludes unapplied inputs and unfinished calculations.

When you reopen the app, review the saved profiles and choose **Restore**.
Expand the list to see the other soundings. Recovery restores completed edits,
undo history, selected times, chart options, parcel choice and the Severe or
Winter view. SHARPpy redraws the charts without downloading the source again.

**Not now** keeps the saved session available under **Restore previous session**.
**Discard copy** deletes that saved session from this device. Closing a sounding
removes it from the current session. Recovery supports up to 12 open soundings
with a 5 MiB import limit per source. Browser storage quotas still apply.

Recovery storage is separate from temporary weather caches, so cache cleanup can
continue normally. Recovery remains local to this device and app/browser origin;
it does not sync between installations, browsers or preview ports. Removing app
or browser site data removes recovery copies. Keep original input files and
exported images for long-term storage.

## Live Tracking

Open **Live Tracking** for radar, GOES imagery, surface observations, NWS
warnings and watches, SPC outlooks and storm reports. Use [Map Region and
Map Layout](#map-regions-and-panels) to move or split the view. Live Tracking
uses a flat map and keeps its own layers and products. Model Viewer keeps
its saved projection.

### Choose satellite imagery

1. Select a panel, then open **Layers → Weather → GOES satellite**.
2. Choose an **Area**. The panel identifies GOES-East (G19) or
   GOES-West (G18). Select **Fit coverage** to centre the map on that area.
3. Choose a **Band**. Visible and near-infrared bands need daylight.
   Try **Clean IR** at night or **Upper water vapor** to follow moisture
   high in the atmosphere.

CONUS, Pacific & West Coast and Hawaii offer all 16 bands at roughly
five-minute intervals. The other ten areas use full-disk scans every ten
minutes and offer the 12 bands at 2 km resolution. If the selected band
is unavailable after a change of area, the panel switches to Clean IR.

Check the scan time in UTC. While a replacement loads or a refresh
fails, the map can show the previous scan for up to 20 minutes after
its observation time. Changing the area or band clears that image.
The coverage percentage describes data in this view. A satellite
cannot see every location near the edge of the Earth.

### Choose a radar and tilt

In a split layout, select the panel first. Each panel keeps its own radar
network filter. Check **Layers → Legend** for the active provider's credit.

Choose a **Network** to centre the map on a nearby radar in that network.
Open **Site** and search by code or place name, such as `KTLX` for Oklahoma
City or `NOHUR` for Hurum. For automatic selection, choose **All networks**
and **Nearest site**. Choose a **Product**, then a **Tilt** if the radar
offers multiple elevations.

You can also click a radar label on the map. The selected site has a green
border. Unavailable sites have red borders.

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

Choose **Inspect** and hover over a scan to read reflectivity, velocity,
correlation coefficient or echo tops. The readout shows the site, tilt
when available and measured value. **No data** and **Range folded** are
distinct. **≥** marks a lower bound on echo-top height. Image-only products
without numeric calibration have no measured hover values.

### Replay a scan

Open **Scan** to check the actual UTC time of the displayed radar scan.
In live mode, the panel shows the scan age and marks scans over 10 minutes
old as delayed. If a refresh fails, check the time of the retained scan
and choose **Retry** beside the radar layer.

Use the timeline to step, drag or play through the last **60 minutes**
where the provider supplies history. **Viewing** shows the requested time.
Radar uses a recent scan at or before that time, so several positions can
show the same scan. With looping off, playback returns to live data at
**Now**. Choose **Go live** to return immediately. Selecting another radar
site or the mosaic also stops playback and returns to live data.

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

**Settings** saves [interface size and appearance](#interface-size-and-appearance),
playback and map rendering choices on this device. In **Map Rendering**,
compare profiles and check which one is active. **Device Info** shows the
graphics device and map renderer.

If a request fails, open **Overview → Recent Activity** for the latest
error and recent request times. In **Logs**, search by source, operation
or UTC time. Expand an event for details. Use **Copy diagnostic summary**
on a warning or error, or **Export View** to save the filtered events.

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
for ECMWF 0.1°, and five hours for other models. These are estimates.
Use `--run` to check a newer cycle or request a specific historical run.

The contract probe reports every present and missing ground component.
`--require-surface-contract` returns a failing exit status until all six
components are published, while `--lookback-cycles` avoids mistaking a
not-yet-published wall-clock cycle for provider schema drift.
For GRIB models, add `--open-subset` to test the download and decoder.
If either fails, the probe tries the next older cycle within the lookback
limit and exits with an error if none opens successfully.

**ECMWF 0.1°** keeps the `ecmwf-ifs-9km` key and `ecmwf-9km` alias for
saved sessions and scripts. It downloads indexed pressure and
surface subsets and uses the same run's F000 terrain height to complete the
ground row. The 00Z/12Z runs extend to F360; 06Z/18Z stop at F144, with three-hour
steps through F144 and six-hour steps thereafter. This feed is published about
two hours after the 0.25-degree data. **ECMWF 0.25°** keeps its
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

[NOAA's NOMADS transition notice](https://www.weather.gov/media/notification/pdf_2026/pns26-81_NOMADS_to_Cloud.pdf)
announces a January 2027 transition and a period of parallel operation.
SHARPpy uses `nomads.ncep.noaa.gov` by default. Once NOAA makes the new
products and GRIB Filter available, set
`SHARPMOD_NOMADS_HOST=nomads.hpc.noaa.gov` before starting a backend built
with this change. Use the hostname alone. Restart the backend after changing
the setting. Remove it and restart to return to the current host.

The setting covers REFS and GREFS maps, RRFS and individual REFS members,
AIGFS and HiResW maps, indexed NOMADS mirrors and GRIB Filter requests.
It keeps inventories and byte ranges on the same host. Other providers,
including NOAA's cloud object stores, keep their own addresses.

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
