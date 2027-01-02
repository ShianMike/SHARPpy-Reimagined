//! Published ensemble quantities. Surface fields are distinct from pressure levels.
use super::{Model, Model::*};
use sharpmod_weather::model_http::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Variable {
    Pe(PearpField),
    Native(&'static super::native::Field),
    Temperature,
    Dewpoint,
    Humidity,
    Pressure,
    Mslp,
    Gust,
    Speed,
    U(u16),
    V(u16),
    Terrain,
    Height(u16),
    Omega(u16),
    AirTemp(u16),
    LevelRh(u16),
    LevelQ(u16),
    Precipitation,
    ThreeHourRain,
    PrecipRate,
    SnowRate,
    SnowDepth,
    Water,
    Reflectivity,
    MixedCape,
    MixedCin,
    SurfaceCin,
    SurfaceCape,
    UnstableCape,
}

pub(crate) use super::pearp::fields::{PearpField, Period};
use Variable::*;

impl Variable {
    pub(crate) fn pressure_level(self) -> Option<u16> {
        match self {
            Height(p) | Omega(p) | AirTemp(p) | LevelRh(p) | LevelQ(p) | U(p) | V(p) if p > 0 => {
                Some(p)
            }
            _ => None,
        }
    }

    pub(super) fn valid(self, value: f32) -> bool {
        match self {
            Native(field) => field.valid(value),
            Pe(quantity) => quantity.valid(value),
            Temperature | Dewpoint | AirTemp(_) => (120.0..=360.0).contains(&value),
            LevelQ(_) => (0.0..=0.1).contains(&value),
            Humidity | LevelRh(_) => (0.0..=150.0).contains(&value),
            Pressure => (20_000.0..=115_000.0).contains(&value),
            Mslp => (75_000.0..=115_000.0).contains(&value),
            U(_) | V(_) => (-240.0..=240.0).contains(&value),
            Speed | Gust => (0.0..=240.0).contains(&value),
            Terrain => (-900.0..=10000.0).contains(&value),
            Height(_) => (-900.0..=50000.0).contains(&value),
            Omega(_) => value.is_finite(),
            SnowDepth => (0.0..=150.0).contains(&value),
            Precipitation | ThreeHourRain => (0.0..=5000.0).contains(&value),
            PrecipRate | SnowRate => (0.0..=2.0).contains(&value),
            Water => (0.0..=180.0).contains(&value),
            MixedCape | SurfaceCape | UnstableCape => (0.0..=35000.0).contains(&value),
            MixedCin | SurfaceCin => (-10000.0..=10000.0).contains(&value),
            Reflectivity => (-100.0..=110.0).contains(&value),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Product {
    pub key: &'static str,
    pub inputs: &'static [Variable],
}

impl Model {
    pub(super) fn has_mslp(self) -> bool {
        self != Icon
    }
    pub(super) fn met_office(self) -> bool {
        matches!(self, Mogreps | MogrepsUk)
    }

    pub(super) fn products(self) -> Vec<Product> {
        let mut rows = Vec::new();
        let mut add =
            |key: &'static str, inputs: &'static [Variable]| rows.push(Product { key, inputs });
        add("tmp-2m", &[Temperature]);
        add("temp-spread", &[Temperature]);
        let dewpoint = !matches!(self, Aigefs | Hgefs | IconEu);
        if dewpoint {
            add(
                "dpt-2m",
                if matches!(self, Gefs | Reps | Pearp) {
                    &[Temperature, Humidity]
                } else {
                    &[Dewpoint]
                },
            );
            add("rh-2m", &[Humidity]);
        }
        if self.has_mslp() {
            add("mslp", &[Mslp]);
        }
        if matches!(self, Icon | IconEu | IconD2 | Mogreps | MogrepsUk | Pearp) {
            add("gust", &[Gust]);
        }
        if matches!(self, Reps | Naefs | Mogreps | MogrepsUk) {
            add("wind-10m", &[Speed]);
        } else {
            add("wind-10m", &[U(0), V(0)]);
        }
        add("tmp-2m-wind", &[Temperature]);
        if dewpoint {
            add(
                "dpt-2m-wind",
                if matches!(self, Gefs | Reps | Pearp) {
                    &[Temperature, Humidity]
                } else {
                    &[Dewpoint]
                },
            );
            add(
                "thetae-2m",
                if matches!(self, Gefs | Reps | Pearp) {
                    &[Pressure, Temperature, Humidity]
                } else {
                    &[Pressure, Temperature, Dewpoint]
                },
            );
        }
        match self {
            Gefs => {
                add("qpf-3h", &[Precipitation]);
                add("qpf-6h", &[Precipitation]);
                add("mucape", &[UnstableCape]);
            }
            Aigefs | Hgefs => add("qpf-6h", &[Precipitation]),
            Mogreps | MogrepsUk => {
                add("qpf-1h", &[Precipitation]);
                if self == Mogreps {
                    add("qpf-3h", &[Precipitation]);
                }
                add("prate", &[PrecipRate]);
                add("prate-snow", &[SnowRate]);
                add("sbcape", &[SurfaceCape]);
                add("sbcin", &[SurfaceCin]);
                add("mucape", &[UnstableCape]);
            }
            Pearp => {
                add("apcp", &[Precipitation]);
                add("qpf-3h", &[Precipitation]);
                add("qpf-6h", &[Precipitation]);
                add("prate", &[Precipitation]);
                add("prate-snow", &[Precipitation]);
                add("mucape", &[UnstableCape]);
            }
            Naefs => {}
            _ => add("apcp", &[Precipitation]),
        }
        if matches!(self, Gefs | IconEu | IconD2 | Pearp) {
            add("pwat", &[Water]);
        }
        if matches!(self, Gefs | IconD2 | Reps | Pearp) {
            add("snod", &[SnowDepth]);
        }
        if matches!(self, IconD2 | MogrepsUk) {
            add("refc", &[Reflectivity]);
        }
        if matches!(self, IconEu | IconD2 | Mogreps | MogrepsUk) {
            add("mlcape", &[MixedCape]);
        }
        if matches!(self, IconD2 | Mogreps | MogrepsUk) {
            add("mlcin", &[MixedCin]);
        }
        super::pressure::append(self, &mut rows, true);
        if self.levels().contains(&700) {
            rows.push(Product {
                key: "lapse-700-500",
                inputs: &[AirTemp(700), AirTemp(500), Height(700), Height(500)],
            });
        }
        if self.levels().contains(&500) {
            rows.push(Product {
                key: "hgt-anom-500",
                inputs: &[Height(500)],
            });
        }
        super::intervals::append(self, &mut rows);
        if self == Pearp {
            rows.extend_from_slice(super::pearp::products::UPPER);
            rows.extend_from_slice(super::pearp::products::EXTRA);
        } else {
            if !matches!(self, Aigefs | Hgefs) {
                rows.push(Product {
                    key: "pres-sfc",
                    inputs: &[Pressure],
                });
            }
            super::pressure::append(self, &mut rows, false);
            super::native::append(self, &mut rows);
        }
        rows
    }
}

impl Product {
    pub(super) fn first_hour(self, model: Model) -> u32 {
        if model == Pearp {
            return match self.inputs[0] {
                Precipitation => self.window().max(3),
                Gust => 3,
                Pe(q) if q.forecast_only() => 3,
                _ => 0,
            };
        }
        if self.interval(model) > 0 {
            return self.interval(model);
        }
        if let Native(field) = self.inputs[0] {
            return field.first(model);
        }
        if model == MogrepsUk
            && (self.inputs[0].pressure_level().is_some() || self.key == "lapse-700-500")
        {
            return 1;
        }
        match self.key {
            "apcp" if model == Reps => 3,
            "gust" if matches!(model, Icon | IconEu) => 1,
            _ if model == MogrepsUk
                && matches!(
                    self.inputs[0],
                    PrecipRate
                        | SnowRate
                        | Gust
                        | MixedCin
                        | SurfaceCin
                        | MixedCape
                        | SurfaceCape
                        | UnstableCape
                        | Reflectivity
                        | U(1..)
                        | AirTemp(_)
                ) =>
            {
                1
            }
            _ => 0,
        }
    }

    /// Width of the requested accumulation or PEARP mean rate in hours.
    pub(super) fn window(self) -> u32 {
        match self.key {
            "qpf-1h" => 1,
            "qpf-48h" => 48,
            "qpf-24h" => 24,
            "qpf-12h" => 12,
            "qpf-6h" => 6,
            "qpf-3h" | "prate" | "prate-snow" | "prate-rain" => 3,
            _ => 0,
        }
    }

    pub(super) fn available(self, model: Model, hour: u32) -> bool {
        hour >= self.first_hour(model)
            && (!matches!(self.inputs[0],Native(f) if !f.available(model,hour)))
            && match (model, self.key) {
                (Pearp, "terrain" | "sea-ice") => hour == 0,
                (Pearp, "visibility-1h" | "visibility-hydro-1h" | "ptype-1h" | "ptype-max-1h") => {
                    hour <= 48
                }
                (Mogreps, "qpf-1h") => hour <= 132,
                (Gefs, "qpf-3h") => hour <= 240 && hour % 6 == 3,
                (Gefs, "qpf-6h") => hour.is_multiple_of(6),
                _ => true,
            }
    }

    pub(super) fn available_at(self, model: Model, cycle: u8, hour: u32) -> bool {
        if !self.available(model, hour) || !self.interval_available(model, cycle, hour) {
            return false;
        }
        if model == Icon
            && !hour.is_multiple_of(6)
            && self.inputs.iter().any(|v| matches!(v, Pressure | Humidity))
        {
            return false;
        }
        // DWD's 06/18 UTC European runs have no geopotential height
        // and carry temperature and wind on two isobars only every 6 h.
        if model == IconEu && !cycle.is_multiple_of(12) {
            if self
                .inputs
                .iter()
                .any(|v| matches!(v, Height(_) | Water | AirTemp(300)))
            {
                return false;
            }
            if matches!(self.inputs[0], AirTemp(_) | U(1..) | MixedCape)
                && (hour == 0 || !hour.is_multiple_of(6))
            {
                return false;
            }
            if self.key == "prate-snow" {
                return false;
            }
            if matches!(self.key, "snow-convective" | "snow-large-scale") && !hour.is_multiple_of(6)
            {
                return false;
            }
        }
        true
    }

    pub(super) fn distribution(self) -> bool {
        matches!(self.inputs[0],Native(q) if q.distribution())
    }

    pub(super) fn permits(self, model: Model, id: u8) -> bool {
        if self.distribution() || !model.member_range().contains(&id) {
            return false;
        }
        // The Canadian bias-corrected files lack these planes.
        if model == Naefs
            && id > 30
            && self.inputs.iter().any(|v| {
                matches!(v, Dewpoint | Humidity | Omega(_))
                    || matches!(v,Native(q) if q.naefs_gefs_only())
            })
        {
            return false;
        }
        true
    }

    pub(super) fn valid_request(
        self,
        model: Model,
        cycle: u8,
        hour: u32,
        require_interval: bool,
    ) -> bool {
        if !require_interval && hour == 0 {
            return model.limit(cycle) > 0;
        }
        model.accepts(cycle, hour) && (!require_interval || self.available_at(model, cycle, hour))
    }

    pub(super) fn with_wind(self) -> bool {
        matches!(self.key, "tmp-2m-wind" | "dpt-2m-wind" | "thetae-2m")
    }

    pub(super) fn components(self, model: Model) -> Vec<Variable> {
        let mut inputs = self.inputs.to_vec();
        if self.with_wind() {
            inputs.extend([U(0), V(0)]);
            if model.has_mslp() {
                inputs.push(Mslp);
            }
        }
        inputs
    }

    pub(super) fn lookup(model: Model, key: &str) -> Result<(Self, super::sources::Field), Error> {
        use super::sources::Field;
        let (name, field) = if key == "temp-spread" {
            (key, Field::Spread)
        } else if let Some((name, id)) = key.rsplit_once("-member-") {
            if name == "temp-spread" || id.len() != 2 || !id.bytes().all(|v| v.is_ascii_digit()) {
                return Err(Error::Invalid("Invalid ensemble member".into()));
            }
            let member = id
                .parse::<u8>()
                .ok()
                .filter(|v| model.member_range().contains(v))
                .ok_or_else(|| Error::Invalid("Unknown ensemble member".into()))?;
            (name, Field::Member(member))
        } else {
            (key, Field::Mean)
        };
        model
            .products()
            .into_iter()
            .find(|p| p.key == name && !matches!(field,Field::Member(n) if !p.permits(model,n)))
            .map(|p| (p, field))
            .ok_or_else(|| Error::Invalid("Unknown ensemble parameter".into()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn product_lookup_does_not_require_an_initial_frame() {
        for (model, key, first) in [
            (Naefs, "tmp-2m", 3),
            (Aigefs, "qpf-6h-member-05", 6),
            (Mogreps, "qpf-1h", 1),
            (Mogreps, "qpf-3h", 3),
        ] {
            let (product, _) = Product::lookup(model, key).unwrap();
            assert!(product.valid_request(model, 0, 0, false));
            assert!(!product.valid_request(model, 0, 0, true));
            assert!(product.valid_request(model, 0, first, true));
            assert!(!product.valid_request(model, 5, 0, false));
        }
    }

    #[test]
    fn gefs_published_intervals_and_members() {
        use super::super::sources::Field;
        let (short, field) = Product::lookup(Gefs, "qpf-3h-member-00").unwrap();
        assert_eq!(field, Field::Member(0));
        let (long, field) = Product::lookup(Gefs, "qpf-6h-member-30").unwrap();
        assert_eq!(field, Field::Member(30));
        assert!(Product::lookup(Gefs, "tmp-2m-member-31").is_err());
        assert!(Product::lookup(Gefs, "temp-spread-member-01").is_err());
        let hours = [0, 3, 6, 237, 240, 243, 246, 384];
        assert_eq!(
            hours.map(|h| short.available(Gefs, h)),
            [false, true, false, true, false, false, false, false]
        );
        assert_eq!(
            hours.map(|h| long.available(Gefs, h)),
            [false, false, true, false, true, false, true, true]
        );
    }

    #[test]
    fn mogreps_rain_period_changes_after_hour_132() {
        for (key, hours) in [
            ("qpf-1h", [true, false, false]),
            ("qpf-3h", [true, true, true]),
        ] {
            let (product, _) = Product::lookup(Mogreps, key).unwrap();
            assert_eq!(
                [132, 135, 240].map(|h| product.valid_request(Mogreps, 0, h, true)),
                hours
            );
        }
        assert!(Product::lookup(MogrepsUk, "qpf-3h")
            .unwrap()
            .0
            .valid_request(MogrepsUk, 0, 3, true));
    }

    #[test]
    fn every_parameter_has_a_distinct_key_and_a_source_on_its_first_lead() {
        use super::super::{sources::Field, Selection, ALL};
        for model in ALL {
            let mut keys = std::collections::HashSet::new();
            let run = time::OffsetDateTime::from_unix_timestamp(1798588800).unwrap();
            let hours = model.hours(0);
            for product in model.products() {
                assert!(
                    keys.insert(product.key),
                    "{model:?} duplicate {}",
                    product.key
                );
                let hour = hours
                    .iter()
                    .copied()
                    .find(|&h| product.available_at(model, 0, h))
                    .unwrap_or_else(|| panic!("{model:?} {} has no valid lead", product.key));
                let selected = Selection { model, run, hour };
                let mut fields = vec![if product.key == "temp-spread" {
                    Field::Spread
                } else {
                    Field::Mean
                }];
                if !product.distribution() && product.key != "temp-spread" {
                    let last = model
                        .member_range()
                        .rev()
                        .find(|&id| product.permits(model, id))
                        .unwrap();
                    fields.push(Field::Member(last));
                }
                for target in fields {
                    let (s, field) = selected.constituent(target);
                    for component in product.components(model) {
                        let url = s.variable_url(field, component).unwrap_or_else(|e| {
                            panic!("{model:?} {} {component:?} {e:?}", product.key)
                        });
                        assert!(url.starts_with("https://") && !url.contains(' '), "{url}");
                    }
                }
            }
        }
    }

    #[test]
    fn schedule_and_variant_limits_follow_the_source_inventory() {
        let leads = |model, key, cycle, h| {
            Product::lookup(model, key)
                .unwrap()
                .0
                .valid_request(model, cycle, h, true)
        };
        assert!(leads(IconEu, "hgt-wind-500", 0, 6));
        assert!(!leads(IconEu, "hgt-wind-500", 6, 6));
        assert!(leads(IconEu, "tmp-500", 6, 6));
        assert!(!leads(IconEu, "tmp-500", 6, 3));
        assert!(!leads(IconEu, "tmp-300", 6, 6));
        assert!(leads(Reps, "frzr-12h-p10", 6, 12));
        assert!(!leads(Reps, "frzr-12h-p10", 6, 15));
        assert!(Product::lookup(Reps, "frzr-12h-p10-member-01").is_err());
        for key in ["cloud-total", "lw-up", "lw-up-top"] {
            assert!(!leads(Naefs, key, 0, 3));
            assert!(leads(Naefs, key, 0, 6));
            assert!(Product::lookup(Naefs, &format!("{key}-member-30")).is_ok());
            assert!(Product::lookup(Naefs, &format!("{key}-member-31")).is_err());
        }
        assert!(Product::lookup(Naefs, "tmp-2m-member-50").is_ok());
        assert!(Product::lookup(Naefs, "omega-850-member-50").is_err());
    }

    #[test]
    fn reject_absent_variables_and_members() {
        for (model, key) in [
            (Icon, "mslp"),
            (IconEu, "hgt-wind-700"),
            (Hgefs, "tmp-2m-member-62"),
            (MogrepsUk, "temp-spread-member-02"),
            (IconD2, "dpt-2m-member-00"),
            (Aigefs, "dpt-2m"),
            (Naefs, "hgt-wind-300"),
        ] {
            assert!(Product::lookup(model, key).is_err(), "{model:?} {key}");
        }
    }
}
