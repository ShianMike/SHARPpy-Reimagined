//! MOGREPS pressure fields are 4-D, up to a gigabyte per object. The public
//! files use a v1 chunk tree ordered by realization, pressure, row and column.
//! Walk only branches intersecting the selected planes and coalesce the tiles.
use super::{options, Data, Forecast};
use crate::model_http::{Error, ModelClient, ObjectIdentity};
use hdf5_reader::{
    btree_v1::{BTreeV1Key, BTreeV1Node},
    filters::apply_pipeline_with_limit,
    io::Cursor,
    messages::{filter_pipeline::FilterDescription, layout::DataLayout, HdfMessage},
    object_header::ObjectHeader,
    ByteOrder, Datatype, Hdf5File, RangeRequestStorage,
};
use std::{
    collections::HashSet,
    ops::Range,
    sync::{Arc, Mutex},
};

const TILE: usize = 128;
const NODE: u64 = 4096;
const METADATA: u64 = 128 * 1024;
const BUDGET: u64 = 96 << 20;

fn invalid(e: impl ToString) -> Error {
    Error::Invalid(e.to_string())
}

struct Remote<'a> {
    url: &'a str,
    identity: ObjectIdentity,
    timeout: f64,
    stop: &'a (dyn Fn() -> Result<bool, String> + Sync),
}

impl Remote<'_> {
    async fn get(&self, span: Range<u64>) -> Result<Vec<u8>, Error> {
        if span.end > self.identity.length
            || span.start >= span.end
            || span.end - span.start > 4 << 20
        {
            return Err(invalid("Invalid MOGREPS file offset"));
        }
        ModelClient::shared()
            .fetch_version(
                self.url,
                self.timeout,
                (span.end - span.start) as usize,
                Some((span.start, span.end - 1)),
                Some(&self.identity),
                self.stop,
            )
            .await
    }

    async fn batch(&self, spans: &[Range<u64>]) -> Result<Vec<Vec<u8>>, Error> {
        let fetch = |i: usize| async move {
            if let Some(r) = spans.get(i) {
                self.get(r.clone()).await
            } else {
                Ok(Vec::new())
            }
        };
        let (a, b, c, d) = tokio::try_join!(fetch(0), fetch(1), fetch(2), fetch(3))?;
        Ok(vec![a, b, c, d])
    }

    async fn header(&self, f: Forecast) -> Result<Header, Error> {
        // Coordinate datasets can be placed near the end of the HDF5 object.
        let len = self.identity.length;
        let blocks = Arc::new(Mutex::new(Vec::<(u64, Vec<u8>)>::new()));
        let requested = Arc::new(Mutex::new(None));
        for _ in 0..16 {
            let store = blocks.clone();
            let missing = requested.clone();
            let storage = RangeRequestStorage::new(len, move |pos, size| {
                let blocks = store.lock().unwrap();
                for (start, b) in blocks.iter() {
                    if let Some(i) = pos.checked_sub(*start) {
                        if let Some(slice) = b.get(i as usize..(i as usize).saturating_add(size)) {
                            return Ok(slice.to_vec());
                        }
                    }
                }
                if size <= METADATA as usize {
                    missing.lock().unwrap().get_or_insert(pos);
                }
                Err(hdf5_reader::error::Error::OffsetOutOfBounds(pos))
            });
            let result = Header::read(f, storage);
            let Some(pos) = requested.lock().unwrap().take() else {
                return result;
            };
            let data = self
                .get(pos..(pos.saturating_add(METADATA)).min(len))
                .await?;
            blocks.lock().unwrap().push((pos, data));
        }
        Err(invalid("MOGREPS header exceeds read budget"))
    }
}
struct Header {
    root: u64,
    coordinates: Vec<f32>,
    ids: Vec<i32>,
    filters: Vec<FilterDescription>,
}

impl Header {
    fn read(f: Forecast, storage: RangeRequestStorage) -> Result<Self, Error> {
        let file =
            Hdf5File::from_storage_with_options(Arc::new(storage), options()).map_err(invalid)?;
        let (data, ids) = f.open(&file).map_err(invalid)?;
        let sb = file.superblock();
        let pressure = f.parameter.axis().is_some();
        let dims: &[_] = if pressure {
            &[1, 1, 128, 128]
        } else {
            &[1, 128, 128]
        };
        if (sb.offset_size, sb.length_size) != (8, 8)
            || !matches!(
                data.dtype(),
                Datatype::FloatingPoint {
                    size: 4,
                    byte_order: ByteOrder::LittleEndian
                }
            )
            || data.chunks().as_deref() != Some(dims)
        {
            return Err(invalid("Unexpected MOGREPS pressure layout"));
        }
        let mut pressure_hpa = Vec::new();
        if let Some(kind) = f.parameter.axis() {
            use super::Axis;
            let (key, unit, count) = kind.metadata();
            let axis = file.dataset(key).map_err(invalid)?;
            if axis.shape() != [count]
                || axis
                    .attribute("units")
                    .and_then(|a| a.read_string())
                    .map_err(invalid)?
                    != unit
            {
                return Err(invalid("Unexpected MOGREPS vertical or threshold axis"));
            }
            let values: Vec<f32> = match kind {
                Axis::Threshold | Axis::Percentile => axis
                    .read_array::<i32>()
                    .map_err(invalid)?
                    .iter()
                    .map(|&x| x as f32)
                    .collect(),
                _ => axis
                    .read_array::<f32>()
                    .map_err(invalid)?
                    .iter()
                    .copied()
                    .collect(),
            };
            for x in values {
                let p = match kind {
                    Axis::Pressure | Axis::WetBulbPressure => x * 0.01,
                    Axis::Soil => x * 1000.,
                    _ => x,
                };
                let max = match kind {
                    Axis::Pressure | Axis::WetBulbPressure => 1100.,
                    Axis::Soil => 5000.,
                    Axis::Height => 10000.,
                    Axis::Threshold => 100000.,
                    Axis::Percentile => 100.,
                };
                if !(0.1..=max).contains(&p) || pressure_hpa.contains(&p) {
                    return Err(invalid("Invalid MOGREPS axis coordinate"));
                }
                pressure_hpa.push(p);
            }
        }
        let header = ObjectHeader::parse_at_storage_with_limit(
            file.storage(),
            data.address(),
            8,
            8,
            1 << 20,
        )
        .map_err(invalid)?;
        let mut root = None;
        let mut filters = vec![];
        for message in header.messages {
            match message {
                HdfMessage::DataLayout(d) => {
                    if let DataLayout::Chunked {
                        address,
                        chunk_indexing: None,
                        ..
                    } = d.layout
                    {
                        root = Some(address)
                    }
                }
                HdfMessage::FilterPipeline(p) => filters = p.filters,
                _ => {}
            }
        }
        Ok(Self {
            root: root.ok_or_else(|| invalid("Missing MOGREPS chunk tree"))?,
            coordinates: pressure_hpa,
            ids,
            filters,
        })
    }
}

#[derive(Debug)]
struct Tile {
    address: u64,
    size: u32,
    mask: u32,
    member: usize,
    level: usize,
    y: usize,
    x: usize,
}

#[derive(Clone, Copy)]
enum Slice {
    Plane(usize),
    Column { x: usize, y: usize },
}

impl Slice {
    // Chunk keys are sorted lexicographically: realization, [level,] y, x, byte.
    fn positions(self, members: Range<usize>, pressure: bool, levels: usize) -> Vec<Vec<u64>> {
        match self {
            Self::Plane(level) => members
                .map(|id| {
                    if pressure {
                        vec![id as u64, level as u64]
                    } else {
                        vec![id as u64]
                    }
                })
                .collect(),
            Self::Column { x, y } => (0..levels)
                .map(|level| {
                    let mut key = vec![members.start as u64];
                    if pressure {
                        key.push(level as u64);
                    }
                    key.extend([(y / TILE * TILE) as u64, (x / TILE * TILE) as u64]);
                    key
                })
                .collect(),
        }
    }
}

fn offsets(key: &BTreeV1Key, rank: usize) -> Result<&[u64], Error> {
    match key {
        BTreeV1Key::RawData { offsets, .. } if offsets.len() == rank + 1 => Ok(offsets),
        _ => Err(invalid("Invalid MOGREPS chunk key")),
    }
}

async fn tiles(
    remote: &Remote<'_>,
    header: &Header,
    members: Range<usize>,
    slice: Slice,
    width: usize,
    height: usize,
) -> Result<Vec<Tile>, Error> {
    let mut pending = vec![header.root];
    let mut visited = HashSet::new();
    let mut found = HashSet::new();
    let mut tiles = Vec::new();
    let pressure = !header.coordinates.is_empty();
    let rank = if pressure { 4 } else { 3 };
    let levels = header.coordinates.len().max(1);
    let keys = slice.positions(members.clone(), pressure, levels);
    let prefix = keys[0].len();
    let count = match slice {
        Slice::Plane(_) => members.len() * width.div_ceil(TILE) * height.div_ceil(TILE),
        Slice::Column { .. } => levels,
    };
    while !pending.is_empty() {
        if visited.len() + pending.len() > 256 {
            return Err(invalid("MOGREPS chunk index exceeds read budget"));
        }
        let mut next = vec![];
        for batch in pending.chunks(4) {
            let mut spans = vec![];
            for &addr in batch {
                if !visited.insert(addr) {
                    return Err(invalid("Duplicate MOGREPS index node"));
                }
                spans.push(addr..addr.saturating_add(NODE).min(remote.identity.length));
            }
            for bytes in remote.batch(&spans).await?.into_iter().take(batch.len()) {
                let node = BTreeV1Node::parse(&mut Cursor::new(&bytes), 8, 8, Some(rank as u32))
                    .map_err(invalid)?;
                for (i, &address) in node.children.iter().enumerate() {
                    let key = &node.keys[i];
                    let lower = offsets(key, rank)?;
                    if node.level > 0 {
                        let upper = offsets(&node.keys[i + 1], rank)?;
                        // The upper key is exclusive. Include a boundary if the next node
                        // starts part way through the requested realization and level.
                        if keys
                            .iter()
                            .any(|key| lower[..prefix] <= key[..] && key[..] <= upper[..prefix])
                        {
                            next.push(address)
                        }
                    } else if keys.iter().any(|key| lower[..prefix] == key[..]) {
                        let member = lower[0] as usize;
                        let level = if pressure { lower[1] as usize } else { 0 };
                        let (y, x) = (lower[rank - 2] as usize, lower[rank - 1] as usize);
                        if y >= height
                            || x >= width
                            || y % TILE != 0
                            || x % TILE != 0
                            || !found.insert((member, level, y, x))
                        {
                            return Err(invalid("Invalid MOGREPS tile location"));
                        }
                        let BTreeV1Key::RawData {
                            chunk_size: size,
                            filter_mask: mask,
                            ..
                        } = *key
                        else {
                            unreachable!()
                        };
                        if size == 0
                            || size > 128 << 10
                            || address.saturating_add(u64::from(size)) > remote.identity.length
                        {
                            return Err(invalid("Invalid MOGREPS tile size"));
                        }
                        tiles.push(Tile {
                            address,
                            size,
                            mask,
                            member: member - members.start,
                            level,
                            y,
                            x,
                        });
                    }
                }
            }
        }
        pending = next;
    }
    if tiles.len() != count {
        return Err(invalid("Incomplete MOGREPS pressure grid"));
    }
    tiles.sort_unstable_by_key(|t| t.address);
    Ok(tiles)
}

type TileGroup = (Range<u64>, Range<usize>);

fn groups(tiles: &[Tile]) -> Result<Vec<TileGroup>, Error> {
    let mut groups = Vec::<TileGroup>::new();
    for (i, t) in tiles.iter().enumerate() {
        let end = t.address + u64::from(t.size);
        if let Some((span, items)) = groups.last_mut() {
            if t.address < span.end {
                return Err(invalid("Overlapping MOGREPS tiles"));
            }
            if t.address - span.end <= 32 * 1024 && end - span.start <= 4 << 20 {
                span.end = end;
                items.end = i + 1;
                continue;
            }
        }
        groups.push((t.address..end, i..i + 1));
    }
    if groups.len() > 128 || groups.iter().map(|(s, _)| s.end - s.start).sum::<u64>() > BUDGET {
        return Err(invalid("MOGREPS pressure download exceeds read budget"));
    }
    Ok(groups)
}

/// One run realization at a single native grid cell. Surface variables
/// return one value and no pressure axis. Pressure levels are in file order.
pub struct Column {
    pub realization: i32,
    pub pressure_hpa: Vec<f32>,
    pub values: Vec<f32>,
}

impl<'a> Remote<'a> {
    async fn open(
        url: &'a str,
        timeout: f64,
        stop: &'a (dyn Fn() -> Result<bool, String> + Sync),
    ) -> Result<Self, Error> {
        let identity = ModelClient::shared()
            .identity(url, timeout, stop)
            .await?
            .ok_or_else(|| invalid("Missing MOGREPS object identity"))?;
        if identity.length > 2 << 30 {
            return Err(invalid("Unexpected MOGREPS file size"));
        }
        Ok(Self {
            url,
            identity,
            timeout,
            stop,
        })
    }

    async fn read(
        &self,
        header: &Header,
        members: Range<usize>,
        slice: Slice,
        width: usize,
        height: usize,
    ) -> Result<Vec<f32>, Error> {
        let tiles = tiles(self, header, members.clone(), slice, width, height).await?;
        let size = match slice {
            Slice::Plane(_) => members.len() * width * height,
            Slice::Column { .. } => header.coordinates.len().max(1),
        };
        let mut values = vec![f32::NAN; size];
        for batch in groups(&tiles)?.chunks(4) {
            let spans: Vec<_> = batch.iter().map(|(s, _)| s.clone()).collect();
            let data = self.batch(&spans).await?;
            for ((range, items), bytes) in batch.iter().zip(data) {
                if bytes.len() != (range.end - range.start) as usize {
                    return Err(invalid("Short MOGREPS range"));
                }
                for t in &tiles[items.clone()] {
                    let start = (t.address - range.start) as usize;
                    let decoded = apply_pipeline_with_limit(
                        &bytes[start..start + t.size as usize],
                        &header.filters,
                        t.mask,
                        4,
                        None,
                        Some(TILE * TILE * 4),
                    )
                    .map_err(invalid)?;
                    if decoded.len() != TILE * TILE * 4 {
                        return Err(invalid("Truncated MOGREPS tile"));
                    }
                    if let Slice::Column { x, y } = slice {
                        let offset = (y % TILE * TILE + x % TILE) * 4;
                        values[t.level] =
                            f32::from_le_bytes(decoded[offset..offset + 4].try_into().unwrap());
                        continue;
                    }
                    for row in 0..TILE.min(height - t.y) {
                        let dst = (t.member * height + t.y + row) * width + t.x;
                        let src = row * TILE * 4;
                        for (v, b) in values[dst..dst + TILE.min(width - t.x)]
                            .iter_mut()
                            .zip(decoded[src..].as_chunks::<4>().0)
                        {
                            *v = f32::from_le_bytes(*b);
                        }
                    }
                }
            }
        }
        Ok(values)
    }
}

impl Forecast {
    pub async fn column(
        self,
        url: &str,
        [x, y]: [usize; 2],
        member: usize,
        timeout: f64,
        stop: &(dyn Fn() -> Result<bool, String> + Sync),
    ) -> Result<Column, Error> {
        let (width, height, total) = self.grid.dimensions();
        if member >= total || x >= width || y >= height {
            return Err(invalid("Invalid MOGREPS point or member"));
        }
        let remote = Remote::open(url, timeout, stop).await?;
        let header = remote.header(self).await?;
        let values = remote
            .read(
                &header,
                member..member + 1,
                Slice::Column { x, y },
                width,
                height,
            )
            .await?;
        Ok(Column {
            realization: header.ids[member],
            pressure_hpa: header.coordinates,
            values,
        })
    }

    /// Read one plane by its physical coordinate. Use hPa, metres, soil
    /// depth in mm, a visibility threshold in metres or a percentile.
    /// Surface parameters have no level, so their chunks use a shorter key.
    pub async fn plane(
        self,
        url: &str,
        coordinate: Option<u16>,
        member: Option<usize>,
        timeout: f64,
        stop: &(dyn Fn() -> Result<bool, String> + Sync),
    ) -> Result<Data, Error> {
        if self.parameter.axis().is_some() != coordinate.is_some() {
            return Err(invalid("Coordinate does not match MOGREPS parameter"));
        }
        let (width, height, total) = self.grid.dimensions();
        if member.is_some_and(|n| n >= total) {
            return Err(invalid("Invalid MOGREPS member"));
        }
        let members = member.map_or(0..total, |id| id..id + 1);
        let remote = Remote::open(url, timeout, stop).await?;
        let header = remote.header(self).await?;
        let level = if let Some(coordinate) = coordinate {
            header
                .coordinates
                .iter()
                .position(|&p| (p - f32::from(coordinate)).abs() < 0.001)
                .ok_or_else(|| invalid("Missing MOGREPS plane"))?
        } else {
            0
        };
        let mut values = remote
            .read(&header, members.clone(), Slice::Plane(level), width, height)
            .await?;
        self.scale(&mut values);
        Ok(Data {
            ids: header.ids[members].to_vec(),
            values,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mogreps::{Grid, Parameter::*};

    #[test]
    fn columns_match_one_spatial_tile_across_all_levels_and_one_realization() {
        let point = Slice::Column { x: 640, y: 923 };
        assert_eq!(Slice::Plane(0).positions(2..3, false, 1), [vec![2]]);
        assert_eq!(point.positions(2..3, false, 1), [vec![2, 896, 640]]);
        assert_eq!(
            point.positions(2..3, true, 2),
            [vec![2, 0, 896, 640], vec![2, 1, 896, 640]]
        );
        assert_eq!(
            Slice::Plane(7).positions(0..2, true, 33),
            [vec![0, 7], vec![1, 7]]
        );
    }

    #[test]
    fn ranges_are_bounded_and_reject_overlapping_tiles() {
        let tile = |address| Tile {
            address,
            size: 4000,
            mask: 0,
            member: 0,
            level: 0,
            y: 0,
            x: 0,
        };
        assert!(groups(&[tile(20), tile(3800)]).is_err());
        let result = groups(&[tile(20), tile(4020), tile(150000)]).unwrap();
        assert_eq!(result, [(20..8020, 0..2), (150000..154000, 2..3)]);
    }

    #[tokio::test]
    #[ignore = "downloads a 500 hPa slice from the Met Office S3 archive"]
    async fn read_published_pressure_planes() {
        for (grid, key, member) in [(Grid::Uk, "uk", None), (Grid::Global, "global", Some(4))] {
            let url=format!("https://met-office-{key}-ensemble-model-data.s3.eu-west-2.amazonaws.com/{key}-ensemble/2026/12/30/T0000Z/20261230T0600Z-PT0006H00M-geopotential_height_on_pressure_levels.nc");
            let f = Forecast {
                grid,
                parameter: Height,
                reference_time: 1798588800,
                forecast_hour: 6,
            };
            let data = f
                .plane(&url, Some(500), member, 30., &|| Ok(false))
                .await
                .unwrap();
            let (w, h, m) = grid.dimensions();
            let id = member.unwrap_or(m - 1);
            let cell = [w / 2 + 3, h / 2 + 11];
            let column = f.column(&url, cell, id, 30., &|| Ok(false)).await.unwrap();
            let i = column.pressure_hpa.iter().position(|&p| p == 500.).unwrap();
            let j = id - member.unwrap_or(0);
            assert_eq!(column.realization, data.ids[j]);
            assert_eq!(
                column.values[i],
                data.values[(j * h + cell[1]) * w + cell[0]]
            );
            for parameter in [SpecificHumidity, Pressure] {
                let url = url.replace(Height.file_name(), parameter.file_name());
                let field = Forecast { parameter, ..f }
                    .column(&url, cell, id, 30., &|| Ok(false))
                    .await
                    .unwrap();
                assert_eq!(field.realization, column.realization);
                if parameter == Pressure {
                    assert!(field.pressure_hpa.is_empty());
                    assert!((60000.0..110000.0).contains(&field.values[0]));
                } else {
                    assert_eq!(field.pressure_hpa, column.pressure_hpa);
                    assert!((0.0..0.04).contains(&field.values[i]));
                }
            }
            assert_eq!(data.ids.len(), if member.is_some() { 1 } else { m });
            assert_eq!(data.values.len(), data.ids.len() * w * h);
            assert!(data
                .values
                .chunks_exact(w * h)
                .all(|v| (4300.0..6500.0).contains(&v[w * h / 2])));
        }
    }
}
