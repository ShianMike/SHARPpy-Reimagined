# Importing decoded map cells and contour fields

Use a single row-major bulk copy when the source has a standard layout.
Convert the dynamically ranked contour array into a two-dimensional view
at the existing rank check. Strided copies now walk a fixed number of axes.
The cache and detached contour work still own their cells.

## Input transfer

| Case | Samples per version | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| grid-gfs-C | 36 | 1.306 | 0.835 | -36.1% |
| contour-gfs-C | 36 | 4.288 | 1.789 | -58.3% |
| grid-gfs-rev | 36 | 1.541 | 1.372 | -11.0% |
| contour-gfs-rev | 36 | 17.823 | 2.161 | -87.9% |
| grid-gfs-revX | 36 | 1.431 | 1.533 | 7.1% |
| contour-gfs-revX | 36 | 18.099 | 2.389 | -86.8% |
| grid-gfs-strided | 36 | 0.740 | 0.750 | 1.3% |
| contour-gfs-strided | 36 | 8.584 | 1.331 | -84.5% |
| grid-gfs-T | 36 | 2.254 | 2.047 | -9.2% |
| contour-gfs-T | 36 | 20.521 | 3.560 | -82.7% |
| grid-hrrr-C | 36 | 2.245 | 1.430 | -36.3% |
| contour-hrrr-C | 36 | 7.894 | 3.145 | -60.2% |
| grid-ecmwf-C | 36 | 8.219 | 6.049 | -26.4% |
| contour-ecmwf-C | 36 | 27.005 | 11.779 | -56.4% |

Rows prefixed with grid use f32 inputs. Contour rows use f64. The letters
C and T indicate standard layout and transposed. The rev and revX inputs
reverse rows and columns respectively. Strided inputs take every second column.
Only the standard case changes the model cache copy. The strided f32 results
illustrate timing noise in the unchanged fallback.

In release builds, create 721 × 1,440, 1,059 × 1,799 and 1,801 × 3,600 arrays
in logical order. Use the linear index times 0.125 with a NaN at every 631st
position. Time the old iterator collection and the new copy with inputs and
outputs passed through `std::hint::black_box`. Skip two warmups, measure nine
calls per process and alternate builds in ABBA then BAAB order. Drop the owned
buffers after timing. Verify the output bits outside the timed region.

## Complete contour frames

| Case | Samples per version | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| gfs-dam | 48 | 30.981 | 31.076 | 0.3% |
| gfs-reversed | 48 | 47.971 | 29.496 | -38.5% |
| gfs-pressure-and-thickness | 48 | 160.751 | 153.410 | -4.6% |
| regional-dam | 48 | 6.912 | 5.977 | -13.5% |
| regional-reversed | 48 | 9.751 | 5.788 | -40.6% |
| regional-pressure-and-thickness | 48 | 35.554 | 33.443 | -5.9% |

The second comparison calls the registered `map_contour_frame` function.
For GFS and regional grids use 721 × 1,440 and 360 × 720 cells respectively
and bounds of −180 to 180 longitude and −90 to 90 latitude. At row y and
column x, use heights of 540 + 12 sin(0.009 x) + 14 cos(0.013 y) dam, a 6 dam
interval and a reversed-row view for the reversed case. For a combined
frame use heights for thickness and 1010 + 9 sin(0.011 x) + 5 cos(0.007 y)
hPa with an isobar interval of 4 hPa. Use radians.

Compare the returned dictionaries before timing. Alternate old and new
calls within each process, excluding two warmups and measuring twelve
pairs over each of four processes. The table reports medians. The full
contiguous GFS height case was essentially unchanged. These times include
geometry, labels and output construction. They exclude GRIB decoding,
transport and browser drawing. All six output dictionaries matched.

Run the affected tests with
`cargo test --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- numeric_grid:: map_contour_bindings:: model_map_fields::`.
