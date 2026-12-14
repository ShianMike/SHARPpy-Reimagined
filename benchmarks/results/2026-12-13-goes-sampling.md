# GOES fixed-grid sampling

Windows x64, Intel Core i5-1235U, rustc 1.99.1. Compared with
`ae4c1ab32771b85dd21382717b7c865e3dbb014f`. The preceding performance
changes leave this module unchanged.

A 1536 × 768 output repeats the longitude projection for 768 rows and
searches two axes for each visible point. The middle version reuses
longitude sine and cosine per column. The final version also predicts a
bracket from axis endpoints, verifies it using the source coordinates
and falls back to the original binary search when necessary.

| Channel and sweep | Base ms | Longitude ms | Final ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| goes_vis | 41.685 | 36.485 | 19.360 | -53.6% |
| goes_ir | 52.147 | 49.787 | 26.937 | -48.3% |
| goes_y | 48.505 | 45.328 | 27.295 | -43.7% |

The fixture includes missing cells and quality flags. Timing starts
with decoded arrays and ends with RGBA and the count of valid pixels.
It excludes file access, HDF decoding, PNG encoding and output drop.
The renderer used four threads. Each process warmed up twice and ran
nine measured calls per case. The table pools both runs per version
and reports medians. The y sweep uses infrared data.

A separate comparison with the original matched 434,700 axis lookups
and all 33,697,824 RGBA bytes and valid counts across 32 frames with
both axis directions, sweep modes, quality masks and limb clipping.
The unit test covers exact midpoints, irregular spacing, repeated
coordinates, endpoints and rejected values.

## Reproduction

Run this from the repository root on the PR branch with PowerShell 7
and the base commit available locally. Set `$out` to an empty scratch
directory. The script builds the three sampling variants using only
the Rust standard library. Each line reports nanoseconds.

```powershell
$ErrorActionPreference = 'Stop'
$file = 'rust/weather-core/src/satellite.rs'
$base = (git show "ae4c1ab:${file}") -join "`n"
$final = Get-Content -Raw -LiteralPath $file
function Get-SamplingSection($source, $start, $end) {
    $a = $source.IndexOf($start)
    $b = $source.IndexOf($end, $a)
    $source.Substring($a, $b - $a)
}
$top = @'
use std::{hint::black_box,time::Instant};
fn time<T>(name:&str, mut f:impl FnMut()->T) {
 let reps=std::env::var("REPS").ok().and_then(|v|v.parse().ok()).unwrap_or(9usize);
 let mut samples=Vec::new(); for n in 0..reps+2 {
  let start=Instant::now();let out=black_box(f());let t=start.elapsed().as_nanos();
  if n>=2 {samples.push(t)}
  drop(out);
 }
 println!("{name} {samples:?}");
}
'@
$setup = @'
#[derive(Clone,Copy)]
struct Bounds {west:f64, east:f64, south:f64, north:f64}
const MAX_OUTPUT_PIXELS:usize=4_000_000;
fn frame(channel:&str, sweep:&str, bounds:Bounds, x_axis:&[f64],y_axis:&[f64], data:&[f64],dqf:Option<&[f64]>,width:usize,height_px:usize) -> (Vec<u8>,usize){
    let nx=x_axis.len();let ny=y_axis.len();
    let height:f64=35_786_023.;let lon_origin:f64= -75.;
    let semi_major:f64=6_378_137.;let semi_minor:f64=6_356_752.314_14;

'@
$tail = @'
    (rgba,valid_count)
}
fn main(){
let nx=2500usize;
let ny=1500usize;
let x:Vec<_>=(0..nx).map(|i| -0.112+0.000056*i as f64).collect();
let y:Vec<_>=(0..ny).map(|j| 0.129-0.000056*j as f64).collect();
let data:Vec<_>=(0..nx*ny).map(|i| if i%53==0 {f64::NAN} else {(i%1000) as f64/900.}).collect();
let ir:Vec<_>=data.iter().map(|v| 190.+v*108.).collect();
let dqf:Vec<_>=(0..nx*ny).map(|i| if i%31==0 {3.}else{0.}).collect();
let bounds=Bounds {west: -124.,east: -68.,south: 26.,north: 49.};
for (name, channel, sweep, field) in [("goes_vis","visible","x",&data),
    ("goes_ir","infrared","x",&ir),("goes_y","infrared","y",&ir)] {
    time(name, || frame(channel,sweep,bounds,&x,&y,black_box(field),Some(&dqf),1536,768));
}
}
'@
foreach ($case in 'base','lon','final') {
    $s = if ($case -eq 'base') { $base } else { $final }
    $body = Get-SamplingSection $s '    let total_pixels =' '    let coverage = (valid_count'
    $lookup = Get-SamplingSection $final 'fn axis_lookup(' 'pub fn render_goes_frame'
    if ($case -ne 'final') {
        $lookup = Get-SamplingSection $base 'fn nearest_index(' 'pub fn render_goes_frame'
        $body = (Get-SamplingSection $base '    let x_ascending =' '    let data = read_scaled_array') + $body
    }
    if ($case -eq 'lon') {
        foreach ($pair in @(@('    let x_index =','    let x_ref =','    let data_ref ='),
                            @('let (Some(xi)','let (Some(xi)','let cell = yi'))) {
            $part = Get-SamplingSection $body $pair[0] $pair[2]
            $body = $body.Replace($part, (Get-SamplingSection $base $pair[1] $pair[2]))
        }
    }
    $lookup = $lookup -replace '(?m)^///.*$', ''
    ($top,$lookup,$setup,$body,$tail) -join "`n" |
        rustc --edition=2021 -C opt-level=3 -C codegen-units=1 -C lto=thin -C strip=symbols -A unused -o "$out/sat-$case.exe" -
    if ($LASTEXITCODE) { throw 'compile failed' }
}
$env:REPS = '9'
foreach ($case in 'base','lon','final','final','lon','base') {
    Write-Output $case
    & "$out/sat-$case.exe"
}
```

## Samples in milliseconds

```text
sat-base goes_vis 41.6918 41.6787 41.0047 42.0795 41.3101 44.6239 43.9019 46.0175 45.3316
sat-base goes_ir 59.2362 57.8397 60.0781 57.4865 56.6094 50.8092 49.4611 51.1120 51.8940
sat-base goes_y 48.2349 46.1249 46.0907 47.3030 48.5732 41.8500 48.4362 45.2689 46.7739
sat-lon goes_vis 33.8617 34.0892 34.2431 32.5583 33.2531 35.0318 37.7722 40.1209 43.6954
sat-lon goes_ir 54.6114 53.1001 51.5927 54.2873 54.3285 51.4817 49.0210 53.9046 55.0477
sat-lon goes_y 55.2791 48.2056 52.0647 45.4044 43.5059 45.6792 45.2506 47.3720 44.9776
sat-final goes_vis 18.6136 17.9282 17.7840 18.7566 18.2027 19.8676 19.5087 19.1785 18.3969
sat-final goes_ir 28.1052 27.7163 26.7967 27.0779 27.8997 27.5865 26.7156 27.2830 27.3147
sat-final goes_y 27.2200 27.4814 26.5068 28.0408 28.2901 26.5793 27.5001 29.3868 30.2266
sat-final goes_vis 20.9604 20.2889 19.3142 20.4113 19.6742 19.7888 20.7002 19.0799 19.4055
sat-final goes_ir 26.3664 28.1890 25.8097 27.7285 26.2646 25.7245 26.2307 26.2895 25.5722
sat-final goes_y 26.1447 29.0470 28.9931 26.9317 27.3708 26.6047 27.0504 27.1949 26.1836
sat-lon goes_vis 38.0154 36.4127 34.4935 37.7193 36.5570 36.7496 37.5170 35.9050 38.4130
sat-lon goes_ir 47.8527 49.2355 45.2506 44.7920 50.3376 49.0889 42.9281 44.8913 45.0805
sat-lon goes_y 43.3566 44.4434 46.1030 42.3123 43.2662 44.8841 44.4097 47.3569 46.0033
sat-base goes_vis 38.1153 35.7159 38.3093 36.6321 42.9097 40.2128 42.3834 41.8427 40.7965
sat-base goes_ir 51.9480 50.2128 53.1048 53.7038 49.4283 52.7740 47.3106 52.3468 51.8272
sat-base goes_y 48.4251 51.5109 52.4483 52.6790 51.9427 52.6902 51.2464 52.4009 49.1102
```
