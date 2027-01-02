//! Sparse, version-bound directory for unindexed GLOB025 objects. A probe
//! usually sees several GRIB headers. Keep their spans, never the whole file.
use super::{
    fields::{PearpField::*, Period},
    Variable, MEMBERS,
};
use crate::grib::ensemble_grid::{pearp_headers, PearpKey};
use sharpmod_weather::model_http::ObjectIdentity;
use std::{
    collections::{HashMap, VecDeque},
    ops::Range,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(super) struct Index(Mutex<HashMap<(PearpKey, u8), Range<u64>>>);

struct Entry {
    url: String,
    identity: ObjectIdentity,
    index: Arc<Index>,
}

static ARCHIVES: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

pub(in super::super) fn clear() {
    ARCHIVES.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

impl Index {
    pub(super) fn get(url: &str, identity: &ObjectIdentity) -> Arc<Self> {
        let mut archives = ARCHIVES.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(found) = archives
            .iter()
            .find(|e| e.url == url && e.identity == *identity)
        {
            return Arc::clone(&found.index);
        }
        let index = Arc::new(Self::default());
        archives.truncate(3);
        archives.push_front(Entry {
            url: url.to_owned(),
            identity: identity.clone(),
            index: index.clone(),
        });
        index
    }

    pub(super) fn observe(&self, hour: u32, start: u64, bytes: &[u8], length: u64) {
        let mut records = self.0.lock().unwrap_or_else(|p| p.into_inner());
        for (id, key, range) in pearp_headers(bytes, hour) {
            let end = start + range.end as u64;
            if end <= length && records.len() < 160 * MEMBERS {
                records.insert((key, id), start + range.start as u64..end);
            }
        }
    }

    pub(super) fn span(&self, key: PearpKey, id: u8) -> Option<Range<u64>> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&(key, id))
            .cloned()
    }

    pub(super) fn estimate(
        &self,
        key: PearpKey,
        var: Variable,
        length: u64,
        id: u8,
        hour: u32,
    ) -> u64 {
        let records = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let offset = |j| records.get(&(key, j)).map(|range| (j, range.start));
        let before = (1..id).rev().find_map(offset);
        let after = (id + 1..MEMBERS as u8).find_map(offset);
        if let (Some((a, left)), Some((b, right))) = (before, after) {
            return left + right.saturating_sub(left) * u64::from(id - a) / u64::from(b - a);
        }
        drop(records);
        // The control uses a different packing order and is typically smaller.
        let control = length / MEMBERS as u64
            * match hour {
                0 => 95,
                1..=48 => 94,
                _ => 97,
            }
            / 100;
        let stride = (length - control) / (MEMBERS - 1) as u64;
        let (base, size, col) = match (id, hour) {
            (0, 0) => (0, control, 0),
            (0, _) => (0, control, 1),
            (_, h) => (
                control + u64::from(id - 1) * stride,
                stride,
                match h {
                    0 => 2,
                    1..=48 => 3,
                    _ => 4,
                },
            ),
        };
        base + size * u64::from(hints(var)[col]) / 1000
    }
}

// Approximate thousandths of each member, measured from public GLOB025
// headers. Columns: control analysis/forecast, perturbed analysis/short/long.
// These seed only the first request. Search inside the member window on a
// miss and use only responses with a matching GRIB header and object ETag.
pub(super) fn hints(var: Variable) -> [u16; 5] {
    use Variable::*;
    match var {
        Temperature => [130, 198, 777, 601, 672],
        Humidity => [140, 205, 846, 656, 729],
        U(0) => [107, 181, 611, 585, 655],
        V(0) => [118, 190, 693, 593, 664],
        Pressure => [917, 869, 765, 553, 568],
        Mslp => [684, 694, 972, 980, 980],
        Water => [690, 699, 978, 985, 985],
        SnowDepth => [156, 314, 969, 978, 977],
        UnstableCape => [955, 968, 922, 944, 952],
        Pe(Inhibition) => [969, 977, 960, 954, 962],
        Pe(SkinTemp) => [3, 2, 3, 2, 2],
        Pe(MinTemp) => [0, 215, 0, 665, 739],
        Pe(MaxTemp) => [0, 227, 0, 677, 751],
        Pe(SnowWater) => [0, 0, 0, 0, 0],
        Pe(LargeRain) => [0, 31, 0, 131, 136],
        Pe(LargeSnow) => [0, 33, 0, 135, 143],
        Pe(ConvRain) => [0, 25, 0, 78, 80],
        Pe(ConvSnow) => [0, 30, 0, 84, 132],
        Pe(Ceiling) => [0, 911, 0, 794, 795],
        Pe(CloudBase) => [0, 939, 0, 875, 888],
        Pe(Boundary) => [84, 165, 590, 571, 591],
        Pe(PseudoTheta) => [660, 677, 900, 868, 880],
        Pe(Vorticity) => [670, 684, 939, 930, 937],
        Pe(Freezing) => [985, 989, 74, 63, 60],
        Pe(Shortwave) => [0, 97, 0, 274, 287],
        Pe(Longwave) => [0, 105, 0, 282, 348],
        Pe(NetShortwave) => [0, 50, 0, 199, 209],
        Pe(NetLongwave) => [0, 36, 0, 138, 195],
        Pe(TopLongwave) => [0, 71, 0, 218, 264],
        Pe(Sensible) => [0, 59, 0, 207, 221],
        Pe(Latent) => [0, 84, 0, 262, 276],
        Pe(Cloud(1)) => [50, 120, 341, 397, 450],
        Pe(Cloud(2)) => [69, 151, 400, 463, 536],
        Pe(Cloud(3)) => [59, 144, 347, 455, 528],
        Pe(Cloud(4)) => [69, 154, 449, 523, 543],
        Pe(Cloud(5)) => [76, 159, 491, 528, 586],
        Pe(GustEast(1)) => [0, 127, 0, 403, 457],
        Pe(GustEast(3)) => [0, 239, 0, 738, 826],
        Pe(GustNorth(1)) => [0, 135, 0, 447, 466],
        Pe(GustNorth(3)) => [0, 248, 0, 746, 835],
        Pe(Ground) => [23, 0, 151, 0, 0],
        Pe(SeaIce) => [153, 0, 936, 0, 0],
        Pe(SoilTemp) => [13, 9, 89, 9, 9],
        Pe(SurfaceWater) => [38, 16, 229, 15, 71],
        Pe(DeepWater) => [44, 21, 269, 74, 76],
        Pe(FlashDensity) => [0, 119, 0, 371, 412],
        Pe(CeilingPressure) => [0, 897, 0, 722, 713],
        Pe(LayerCape) => [973, 981, 988, 992, 992],
        Pe(PhaseType(Period::Average(1))) => [0, 276, 0, 904, 0],
        Pe(PhaseType(Period::Maximum(1))) => [0, 282, 0, 913, 0],
        Pe(PhaseType(Period::Maximum(3))) => [0, 295, 0, 959, 929],
        Pe(Phase | PhaseType(Period::Average(3))) => [0, 289, 0, 921, 921],
        Pe(Visibility(0, 1)) => [0, 257, 0, 755, 0],
        Pe(Visibility(201, 1)) => [0, 262, 0, 825, 0],
        Pe(Visibility(0, 3)) => [0, 266, 0, 828, 844],
        Pe(Visibility(201, 3)) => [0, 272, 0, 835, 918],
        Pe(CloudPressure(2)) => [0, 924, 0, 809, 811],
        Pe(CloudPressure(3)) => [0, 954, 0, 889, 903],
        Pe(CloudPressure(12)) => [0, 303, 0, 967, 966],
        Pe(East(50)) => [769, 756, 52, 47, 44],
        Pe(East(100)) => [781, 764, 63, 56, 52],
        Pe(East(500)) => [793, 773, 139, 115, 116],
        Pe(North(50)) => [804, 781, 208, 123, 124],
        Pe(North(100)) => [816, 789, 218, 183, 179],
        Pe(North(500)) => [827, 797, 259, 191, 187],
        Pe(Temp(10)) => [857, 819, 390, 331, 250],
        Pe(Temp(20)) => [866, 826, 439, 337, 257],
        Pe(Temp(50)) => [838, 805, 322, 249, 334],
        Pe(Temp(100)) => [848, 812, 332, 256, 341],
        Pe(Rh(10)) => [890, 850, 680, 503, 440],
        Pe(Rh(20)) => [903, 860, 751, 513, 508],
        Pe(Rh(50)) => [876, 840, 576, 437, 518],
        Pe(WetBulb(273)) => [929, 878, 833, 562, 576],
        Pe(WetBulb(274)) => [942, 888, 909, 647, 646],
        Pe(Liquid(10)) => [876, 833, 449, 368, 385],
        Pe(Liquid(20)) => [876, 834, 491, 393, 408],
        Pe(Ice(10)) => [876, 836, 547, 395, 411],
        Pe(Ice(20)) => [876, 838, 576, 436, 439],
        Pe(TropopauseU(1500)) => [700, 706, 44, 42, 39],
        Pe(TropopauseU(2000)) => [708, 711, 200, 178, 174],
        Pe(TropopauseV(1500)) => [715, 716, 315, 326, 329],
        Pe(TropopauseV(2000)) => [722, 721, 432, 388, 403],
        Pe(TropopauseZ(1500)) => [728, 726, 533, 494, 499],
        Pe(TropopauseZ(2000)) => [742, 736, 666, 638, 637],
        Pe(TropopauseTheta(1500)) => [755, 745, 826, 789, 790],
        Pe(TropopauseTheta(2000)) => [762, 751, 953, 939, 947],
        U(200) => [159, 317, 13, 19, 16],
        U(250) => [167, 322, 20, 25, 21],
        U(300) => [175, 328, 28, 31, 27],
        U(400) => [183, 334, 36, 36, 33],
        U(500) => [192, 340, 99, 86, 88],
        U(700) => [201, 346, 108, 93, 94],
        U(800) => [211, 353, 117, 100, 101],
        U(850) => [221, 361, 128, 108, 108],
        U(925) => [232, 369, 163, 152, 147],
        U(1000) => [243, 377, 174, 159, 155],
        V(200) => [255, 386, 186, 167, 163],
        V(250) => [263, 391, 193, 173, 169],
        V(300) => [270, 396, 235, 231, 232],
        V(400) => [278, 402, 242, 237, 238],
        V(500) => [286, 408, 251, 243, 244],
        V(700) => [295, 414, 275, 295, 299],
        V(800) => [305, 422, 284, 302, 306],
        V(850) => [316, 429, 295, 310, 314],
        V(925) => [327, 437, 305, 318, 321],
        V(1000) => [338, 445, 357, 344, 360],
        Height(200) => [437, 516, 506, 475, 480],
        Height(250) => [446, 523, 515, 481, 486],
        Height(300) => [455, 529, 524, 488, 492],
        Height(400) => [463, 535, 547, 534, 548],
        Height(500) => [473, 542, 556, 540, 555],
        Height(700) => [482, 548, 566, 547, 561],
        Height(800) => [491, 555, 623, 608, 605],
        Height(850) => [502, 563, 633, 615, 613],
        Height(925) => [512, 570, 644, 622, 621],
        Height(1000) => [523, 578, 655, 630, 629],
        Height(50) => [430, 511, 498, 470, 475],
        AirTemp(200) => [350, 453, 368, 352, 368],
        AirTemp(250) => [358, 459, 375, 357, 374],
        AirTemp(300) => [366, 465, 383, 363, 379],
        AirTemp(400) => [373, 470, 410, 372, 387],
        AirTemp(500) => [380, 475, 417, 377, 392],
        AirTemp(700) => [388, 481, 424, 382, 398],
        AirTemp(800) => [396, 487, 457, 411, 415],
        AirTemp(850) => [404, 493, 466, 418, 421],
        AirTemp(925) => [413, 499, 474, 424, 427],
        AirTemp(1000) => [421, 505, 483, 430, 433],
        LevelRh(200) => [534, 586, 704, 688, 679],
        LevelRh(250) => [545, 594, 715, 696, 687],
        LevelRh(300) => [556, 602, 726, 704, 695],
        LevelRh(400) => [569, 611, 739, 713, 704],
        LevelRh(500) => [581, 620, 786, 761, 762],
        LevelRh(700) => [594, 629, 799, 770, 771],
        LevelRh(800) => [607, 638, 812, 779, 780],
        LevelRh(850) => [620, 648, 860, 839, 852],
        LevelRh(925) => [634, 658, 873, 849, 861],
        LevelRh(1000) => [647, 668, 887, 859, 871],
        _ => [500; 5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Variable::Temperature;

    #[test]
    fn interpolates_between_perturbed_members_without_using_the_control() {
        let index = Index::default();
        let key = PearpKey::new(Temperature).unwrap();
        let estimate = |id| index.estimate(key, Temperature, 350_000_000, id, 6);
        let insert = |id, offset| {
            index
                .0
                .lock()
                .unwrap()
                .insert((key, id), offset..offset + 1);
        };
        insert(0, 1_000_000);
        insert(9, 96_000_000);
        let initial = estimate(5);
        assert!(super::super::member_window(350_000_000, 5)
            .unwrap()
            .contains(&initial));
        insert(1, 14_000_000);
        assert_eq!(estimate(5), 55_000_000);
        insert(7, 77_000_000);
        assert_eq!(estimate(5), 56_000_000);
    }

    #[test]
    fn an_archive_replacement_cannot_reuse_old_offsets() {
        let old = ObjectIdentity {
            etag: "one".into(),
            length: 999,
        };
        let new = ObjectIdentity {
            etag: "two".into(),
            length: 999,
        };
        let first = Index::get("f03", &old);
        assert!(Arc::ptr_eq(&first, &Index::get("f03", &old)));
        assert!(!Arc::ptr_eq(&first, &Index::get("f06", &old)));
        assert!(!Arc::ptr_eq(&first, &Index::get("f03", &new)));
    }
}
