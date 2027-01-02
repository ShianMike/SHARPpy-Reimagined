//! Pressure levels are paired with the fields available at each centre.
//! The NOAA A and B files complement one another, so a pressure row
//! can need both files even for a single member.
use super::{
    parameters::{Product, Variable::*},
    Model,
    Model::*,
};
const CANADA: &[u16] = &[50, 100, 200, 250, 500, 700, 850, 925, 1000];
const AI: &[u16] = &[
    50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 850, 925, 1000,
];
const GEFS: &[u16] = &[
    1, 2, 3, 5, 7, 10, 20, 30, 50, 70, 100, 150, 200, 250, 300, 350, 400, 450, 500, 550, 600, 650,
    700, 750, 800, 850, 900, 925, 950, 975, 1000,
];
const UK: &[u16] = &[
    10, 20, 30, 40, 50, 70, 100, 125, 150, 175, 200, 225, 250, 275, 300, 325, 350, 375, 400, 450,
    500, 550, 600, 650, 700, 750, 800, 850, 900, 925, 950, 975, 1000,
];

impl Model {
    pub(super) fn levels(self) -> &'static [u16] {
        match self {
            Icon => &[],
            Pearp => &[200, 250, 300, 400, 500, 700, 800, 850, 925, 1000],
            IconEu => &[300, 500, 850],
            IconD2 => &[500, 700, 850, 950, 975, 1000],
            Reps => CANADA,
            Naefs => &[10, 50, 100, 200, 250, 500, 700, 850, 925, 1000],
            Gefs => GEFS,
            Mogreps | MogrepsUk => UK,
            Hgefs | Aigefs => AI,
        }
    }
}

macro_rules! field {
    ($key:literal,$p:literal,$($input:expr),*) => {
        Product { key: concat!($key, "-", stringify!($p)), inputs: &[$($input),*] }
    };
}

macro_rules! levels {
    ($($p:literal),*) => {
        fn products(level:u16, rows:&mut Vec<Product>, m:Model, wind:bool){
            match level {
                $($p => {
                    if wind {
                        rows.push(field!("hgt-wind",$p,U($p),V($p),Height($p)));
                        return;
                    }
                    rows.push(field!("tmp",$p,AirTemp($p)));
                    if matches!(m,Gefs|Aigefs|Hgefs|Mogreps|MogrepsUk) {
                        rows.push(field!("spfh",$p,LevelQ($p)));
                    }
                    if matches!(m,Reps|IconD2|Mogreps|MogrepsUk) || (m==Gefs && level>=10) {
                        rows.push(field!("rh",$p,LevelRh($p)));
                        rows.push(field!("dpt",$p,AirTemp($p),LevelRh($p)));
                    } else if matches!(m,Aigefs|Hgefs|Gefs) {
                        rows.push(field!("rh",$p,LevelQ($p),AirTemp($p)));
                        rows.push(field!("dpt",$p,AirTemp($p),LevelQ($p)));
                    }
                    if matches!(m,Gefs|Aigefs|Hgefs|IconD2) || (m==Naefs&&level==850) {
                        rows.push(field!("omega",$p,Omega($p)));
                    }
                    if m==IconEu && level!=300 {
                        rows.push(field!("wind",$p,U($p),V($p)));
                    }
                },)*
                _=>unreachable!("level missing from pressure catalog"),
            }
        }
    };
}
levels!(
    1, 2, 3, 5, 7, 10, 20, 30, 40, 50, 70, 100, 125, 150, 175, 200, 225, 250, 275, 300, 325, 350,
    375, 400, 450, 500, 550, 600, 650, 700, 750, 800, 850, 900, 925, 950, 975, 1000
);

pub(super) fn append(m: Model, rows: &mut Vec<Product>, wind: bool) {
    for &level in m.levels() {
        products(level, rows, m, wind);
    }
}
