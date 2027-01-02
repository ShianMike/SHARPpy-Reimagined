//! ECCC publishes a separate set of 20-perturbation statistics, including
//! probabilities. They are not ordinary REPS members or 21-field averages.
use super::*;
use Statistic::*;

const GROUP: &str = "Guidance";

macro_rules! stat {
    ($q:ident,$key:literal,$tail:literal,$label:literal,$suffix:literal,$measure:expr,$stat:expr) => {
        scalar!(
            concat!($key, "-", $tail),
            concat!($label, " · ", $suffix),
            GROUP,
            $measure,
            $q.3,
            Source::Distribution($q.0, $q.1, $q.2, $q.3, $stat)
        )
    };
}

type File = (&'static str, &'static str, Grib, u32);

macro_rules! thresholds {
    ($q:ident,$key:literal,$name:literal;$(($tail:literal, $caption:literal, $scale:literal, $value:literal),)*)=>{
        &[$(stat!($q,$key,$tail,$name,$caption,Percent,Threshold($scale,$value))),*] as &[Product]
    };
    ($q:ident,$key:literal,$name:literal,FRZR_12H) => {thresholds!($q,$key,$name;
        ("gt0p2", "> 0.2 mm", 1, 2),
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
    )};
    ($q:ident,$key:literal,$name:literal,FRZR_24H) => {thresholds!($q,$key,$name;
        ("gt0p2", "> 0.2 mm", 1, 2),
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
        ("gt75", "> 75 mm", 0, 75),
        ("gt100", "> 100 mm", 0, 100),
    )};
    ($q:ident,$key:literal,$name:literal,HEAT_ABOVE) => {thresholds!($q,$key,$name;
        ("gt25", "> 25°C", 2, 29814),
        ("gt30", "> 30°C", 2, 30314),
        ("gt35", "> 35°C", 2, 30814),
        ("gt38", "> 38°C", 2, 31114),
        ("gt40", "> 40°C", 2, 31314),
        ("gt42", "> 42°C", 2, 31514),
    )};
    ($q:ident,$key:literal,$name:literal,NONE) => {thresholds!($q,$key,$name;

    )};
    ($q:ident,$key:literal,$name:literal,RAIN_12H) => {thresholds!($q,$key,$name;
        ("gt0p2", "> 0.2 mm", 1, 2),
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
        ("gt75", "> 75 mm", 0, 75),
        ("gt100", "> 100 mm", 0, 100),
        ("gt150", "> 150 mm", 0, 150),
    )};
    ($q:ident,$key:literal,$name:literal,RAIN_24H) => {thresholds!($q,$key,$name;
        ("gt0p2", "> 0.2 mm", 1, 2),
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
        ("gt75", "> 75 mm", 0, 75),
        ("gt100", "> 100 mm", 0, 100),
        ("gt150", "> 150 mm", 0, 150),
        ("gt200", "> 200 mm", 0, 200),
    )};
    ($q:ident,$key:literal,$name:literal,TMP_MAX_24H) => {thresholds!($q,$key,$name;
        ("gtn30", "> -30°C", 2, 24314),
        ("gtn25", "> -25°C", 2, 24814),
        ("gtn20", "> -20°C", 2, 25314),
        ("gtn15", "> -15°C", 2, 25814),
        ("gtn10", "> -10°C", 2, 26314),
        ("gtn5", "> -5°C", 2, 26814),
        ("gt0", "> 0°C", 2, 27314),
        ("gt5", "> 5°C", 2, 27814),
        ("gt10", "> 10°C", 2, 28314),
        ("gt15", "> 15°C", 2, 28814),
        ("gt20", "> 20°C", 2, 29314),
        ("gt25", "> 25°C", 2, 29814),
        ("gt30", "> 30°C", 2, 30314),
        ("gt35", "> 35°C", 2, 30814),
        ("gt40", "> 40°C", 2, 31314),
    )};
    ($q:ident,$key:literal,$name:literal,TMP_MIN_24H) => {thresholds!($q,$key,$name;
        ("ltn40", "< -40°C", 2, 23314),
        ("ltn35", "< -35°C", 2, 23814),
        ("ltn30", "< -30°C", 2, 24314),
        ("ltn25", "< -25°C", 2, 24814),
        ("ltn20", "< -20°C", 2, 25314),
        ("ltn15", "< -15°C", 2, 25814),
        ("ltn10", "< -10°C", 2, 26314),
        ("ltn5", "< -5°C", 2, 26814),
        ("lt0", "< 0°C", 2, 27314),
        ("lt5", "< 5°C", 2, 27814),
        ("lt10", "< 10°C", 2, 28314),
        ("lt15", "< 15°C", 2, 28814),
        ("lt20", "< 20°C", 2, 29314),
        ("lt25", "< 25°C", 2, 29814),
    )};
    ($q:ident,$key:literal,$name:literal,QPF_3H) => {thresholds!($q,$key,$name;
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
    )};
    ($q:ident,$key:literal,$name:literal,QPF_48H) => {thresholds!($q,$key,$name;
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
        ("gt75", "> 75 mm", 0, 75),
        ("gt100", "> 100 mm", 0, 100),
        ("gt150", "> 150 mm", 0, 150),
        ("gt200", "> 200 mm", 0, 200),
    )};
    ($q:ident,$key:literal,$name:literal,QPF_6H) => {thresholds!($q,$key,$name;
        ("gt0p2", "> 0.2 mm", 1, 2),
        ("gt0p5", "> 0.5 mm", 1, 5),
        ("gt1", "> 1 mm", 0, 1),
        ("gt2p5", "> 2.5 mm", 1, 25),
        ("gt5", "> 5 mm", 0, 5),
        ("gt10", "> 10 mm", 0, 10),
        ("gt15", "> 15 mm", 0, 15),
        ("gt20", "> 20 mm", 0, 20),
        ("gt25", "> 25 mm", 0, 25),
        ("gt30", "> 30 mm", 0, 30),
        ("gt40", "> 40 mm", 0, 40),
        ("gt50", "> 50 mm", 0, 50),
        ("gt75", "> 75 mm", 0, 75),
        ("gt100", "> 100 mm", 0, 100),
    )};
    ($q:ident,$key:literal,$name:literal,CHILL_MIN_24H) => {thresholds!($q,$key,$name;
        ("ltn50", "< -50°C", 2, 22314),
        ("ltn45", "< -45°C", 2, 22814),
        ("ltn40", "< -40°C", 2, 23314),
        ("ltn35", "< -35°C", 2, 23814),
        ("ltn30", "< -30°C", 2, 24314),
        ("ltn25", "< -25°C", 2, 24814),
        ("ltn20", "< -20°C", 2, 25314),
        ("ltn15", "< -15°C", 2, 25814),
        ("ltn10", "< -10°C", 2, 26314),
        ("ltn5", "< -5°C", 2, 26814),
        ("lt0", "< 0°C", 2, 27314),
    )};
    ($q:ident,$key:literal,$name:literal,WIND_MAX_12H) => {thresholds!($q,$key,$name;
        ("gt20", "> 20 km/h", 4, 55556),
        ("gt30", "> 30 km/h", 4, 83333),
        ("gt37", "> 37 km/h", 3, 10278),
        ("gt40", "> 40 km/h", 3, 11111),
        ("gt50", "> 50 km/h", 3, 13889),
        ("gt62", "> 62 km/h", 3, 17222),
        ("gt65", "> 65 km/h", 3, 18056),
        ("gt75", "> 75 km/h", 3, 20833),
        ("gt88", "> 88 km/h", 3, 24444),
        ("gt90", "> 90 km/h", 3, 25000),
        ("gt100", "> 100 km/h", 3, 27778),
        ("gt118", "> 118 km/h", 3, 32778),
    )};
}

// A file has five percentiles, standard deviation, mean and both extrema.
// Use a temperature *difference* scale for spread, not an absolute temperature.
macro_rules! distributions {
    ($rows:ident; $($file:literal,$level:literal,$key:literal,$name:literal,$unit:ident,$delta:ident,
        $period:literal,$g:expr,$thresholds:ident;)*)=>{$({
        const Q: File=($file,$level,$g,$period);
        const DISTRIBUTION:&[Product]=&[
            stat!(Q,$key,"p10",$name,"10th percentile",$unit,Percentile(10)),
            stat!(Q,$key,"p25",$name,"25th percentile",$unit,Percentile(25)),
            stat!(Q,$key,"p50",$name,"Median",$unit,Percentile(50)),
            stat!(Q,$key,"p75",$name,"75th percentile",$unit,Percentile(75)),
            stat!(Q,$key,"p90",$name,"90th percentile",$unit,Percentile(90)),
            stat!(Q,$key,"spread",$name,"Standard deviation",$delta,Derived(4)),
            stat!(Q,$key,"mean",$name,"Mean",$unit,Derived(0)),
            stat!(Q,$key,"min",$name,"Minimum",$unit,Derived(8)),
            stat!(Q,$key,"max",$name,"Maximum",$unit,Derived(9)),
        ];
        $rows.extend_from_slice(DISTRIBUTION);
        $rows.extend_from_slice(thresholds!(Q,$key,$name,$thresholds));
    })*};
}

pub(super) fn append(rows: &mut Vec<Product>) {
    distributions! {rows;
    "FPRATE-Accum12h-Prob", "SFC", "frzr-12h", "12 h Freezing Rain", Precip, Precip, 12, grib!([0,1,67],[1,0,0],Accumulation), FRZR_12H;
    "FPRATE-Accum24h-Prob", "SFC", "frzr-24h", "24 h Freezing Rain", Precip, Precip, 24, grib!([0,1,67],[1,0,0],Accumulation), FRZR_24H;
    "FPRATE-Accum6h-Prob", "SFC", "frzr-6h", "6 h Freezing Rain", Precip, Precip, 6, grib!([0,1,67],[1,0,0],Accumulation), FRZR_24H;
    "HEATX-Max24h-Prob", "AGL-2m", "heat-max-24h", "24 h Maximum 2 m Heat Index", Temp, TempDiff, 24, grib!([0,0,12],[103,0,2],Maximum), HEAT_ABOVE;
    "HEATX-Prob", "AGL-2m", "heat", "2 m Heat Index", Temp, TempDiff, 0, grib!([0,0,12],[103,0,2],Instant), NONE;
    "IPRATE-Accum12h-Prob", "SFC", "sleet-12h", "12 h Ice Pellet Water Equivalent", Precip, Precip, 12, grib!([0,1,68],[1,0,0],Accumulation), FRZR_12H;
    "IPRATE-Accum24h-Prob", "SFC", "sleet-24h", "24 h Ice Pellet Water Equivalent", Precip, Precip, 24, grib!([0,1,68],[1,0,0],Accumulation), FRZR_24H;
    "IPRATE-Accum6h-Prob", "SFC", "sleet-6h", "6 h Ice Pellet Water Equivalent", Precip, Precip, 6, grib!([0,1,68],[1,0,0],Accumulation), FRZR_24H;
    "RPRATE-Accum12h-Prob", "SFC", "rain-12h", "12 h Rainfall", Precip, Precip, 12, grib!([0,1,65],[1,0,0],Accumulation), RAIN_12H;
    "RPRATE-Accum24h-Prob", "SFC", "rain-24h", "24 h Rainfall", Precip, Precip, 24, grib!([0,1,65],[1,0,0],Accumulation), RAIN_24H;
    "RPRATE-Accum6h-Prob", "SFC", "rain-6h", "6 h Rainfall", Precip, Precip, 6, grib!([0,1,65],[1,0,0],Accumulation), FRZR_24H;
    "SPRATE-Accum12h-Prob", "SFC", "snow-12h", "12 h Snowfall Water Equivalent", Precip, Precip, 12, grib!([0,1,66],[1,0,0],Accumulation), FRZR_12H;
    "SPRATE-Accum24h-Prob", "SFC", "snow-24h", "24 h Snowfall Water Equivalent", Precip, Precip, 24, grib!([0,1,66],[1,0,0],Accumulation), FRZR_24H;
    "SPRATE-Accum6h-Prob", "SFC", "snow-6h", "6 h Snowfall Water Equivalent", Precip, Precip, 6, grib!([0,1,66],[1,0,0],Accumulation), FRZR_24H;
    "TMP-Max24h-Prob", "AGL-2m", "tmp-max-24h", "24 h Maximum 2 m Temperature", Temp, TempDiff, 24, grib!([0,0,0],[103,0,2],Maximum), TMP_MAX_24H;
    "TMP-Min24h-Prob", "AGL-2m", "tmp-min-24h", "24 h Minimum 2 m Temperature", Temp, TempDiff, 24, grib!([0,0,0],[103,0,2],Minimum), TMP_MIN_24H;
    "TMP-Prob", "AGL-2m", "tmp", "2 m Temperature", Temp, TempDiff, 0, grib!([0,0,0],[103,0,2],Instant), NONE;
    "TPRATE-Accum12h-Prob", "SFC", "qpf-12h", "12 h Precipitation", Precip, Precip, 12, grib!([0,1,52],[1,0,0],Accumulation), RAIN_12H;
    "TPRATE-Accum24h-Prob", "SFC", "qpf-24h", "24 h Precipitation", Precip, Precip, 24, grib!([0,1,52],[1,0,0],Accumulation), RAIN_24H;
    "TPRATE-Accum3h-Prob", "SFC", "qpf-3h", "3 h Precipitation", Precip, Precip, 3, grib!([0,1,52],[1,0,0],Accumulation), QPF_3H;
    "TPRATE-Accum48h-Prob", "SFC", "qpf-48h", "48 h Precipitation", Precip, Precip, 48, grib!([0,1,52],[1,0,0],Accumulation), QPF_48H;
    "TPRATE-Accum6h-Prob", "SFC", "qpf-6h", "6 h Precipitation", Precip, Precip, 6, grib!([0,1,52],[1,0,0],Accumulation), QPF_6H;
    "TPRATE-Accum72h-Prob", "SFC", "qpf-72h", "72 h Precipitation", Precip, Precip, 72, grib!([0,1,52],[1,0,0],Accumulation), QPF_48H;
    "WCF-Min24h-Prob", "AGL-2m", "chill-min-24h", "24 h Minimum 2 m Wind Chill", Temp, TempDiff, 24, grib!([0,0,13],[103,0,2],Minimum), CHILL_MIN_24H;
    "WCF-Prob", "AGL-2m", "chill", "2 m Wind Chill", Temp, TempDiff, 0, grib!([0,0,13],[103,0,2],Instant), NONE;
    "WIND-Max12h-Prob", "AGL-10m", "wind-max-12h", "12 h Maximum 10 m Wind Speed", Wind, Wind, 12, grib!([0,2,1],[103,0,10],Maximum), WIND_MAX_12H;
    "WIND-Prob", "AGL-10m", "wind", "10 m Wind Speed", Wind, Wind, 0, grib!([0,2,1],[103,0,10],Instant), NONE;
    }
}
