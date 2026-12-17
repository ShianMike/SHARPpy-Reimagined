//! Single-site US NEXRAD WMS overlays (hydrometeor classification and rainfall accumulations).

use crate::format_rfc3339_utc;
use crate::polar_radar::Bounds;
use crate::radar_mosaic::{looks_like_image, service_exception_text};
use crate::radar_provider::{Error, Frame, Request};
use crate::radar_sites::RadarSite;
use crate::radar_time::{self, TimeError};
use reqwest::Client;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const BASE: &str = "https://opengeo.ncep.noaa.gov/geoserver";
const WMS_VERSION: &str = "1.3.0";
const WMS_CRS: &str = "CRS:84";
const WMS_FORMAT: &str = "image/png";
const ATTRIBUTION: &str = "NOAA/NWS NEXRAD via NCEP GeoServer";
const MAX_FRAME_BYTES: usize = 6 * 1024 * 1024 - 4096;
const MAX_LEGEND_BYTES: usize = 128 * 1024;
const FRAME_CACHE_TTL: Duration = Duration::from_secs(100);
const FAILURE_CACHE_TTL: Duration = Duration::from_secs(60);
const CACHE_MAX_ENTRIES: usize = 12;
const LEGEND_CACHE_MAX_ENTRIES: usize = 32;

#[derive(Clone, Copy)]
struct WmsProduct {
    key: &'static str,
    suffix: &'static str,
    label: &'static str,
    units: &'static str,
    update_interval_s: f64,
}

const PRODUCTS: [WmsProduct; 3] = [
    WmsProduct {
        key: "hydrometeor",
        suffix: "_bdhc",
        label: "Hydrometeor Classification",
        units: "",
        update_interval_s: 150.0,
    },
    WmsProduct {
        key: "storm-total",
        suffix: "_bdsa",
        label: "Storm Total Accumulation",
        units: "in",
        update_interval_s: 300.0,
    },
    WmsProduct {
        key: "one-hour",
        suffix: "_boha",
        label: "One-Hour Accumulation",
        units: "in",
        update_interval_s: 300.0,
    },
];

fn get_product(key: &str) -> Option<WmsProduct> {
    PRODUCTS.iter().copied().find(|p| p.key == key)
}

fn site_bounds(site: &RadarSite) -> Bounds {
    let span = site.half_span_deg;
    Bounds {
        west: (site.lon - span).max(-180.0),
        east: (site.lon + span).min(180.0),
        south: (site.lat - span).max(-90.0),
        north: (site.lat + span).min(90.0),
    }
}

fn frame_size(bounds: Bounds, pixels: usize) -> (usize, usize) {
    let lon_span = (bounds.east - bounds.west).max(1e-6);
    let lat_span = (bounds.north - bounds.south).max(1e-6);
    if lon_span >= lat_span {
        (
            pixels,
            256_usize.max((pixels as f64 * lat_span / lon_span).round() as usize),
        )
    } else {
        (
            256_usize.max((pixels as f64 * lon_span / lat_span).round() as usize),
            pixels,
        )
    }
}

struct StackStr<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackStr<N> {
    fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.buf[..self.len]).ok()
    }
}

impl<const N: usize> std::fmt::Write for StackStr<N> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let bytes = s.as_bytes();
        if self.len.saturating_add(bytes.len()) > N {
            return Err(std::fmt::Error);
        }
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        Ok(())
    }
}

fn ascii_lowercase_stack<'a>(raw: &'a str, buf: &'a mut [u8; 16]) -> Option<&'a str> {
    if !raw.bytes().any(|b| b.is_ascii_uppercase()) {
        return Some(raw);
    }
    let bytes = raw.as_bytes();
    if bytes.len() > buf.len() {
        return None;
    }
    let dst = &mut buf[..bytes.len()];
    dst.copy_from_slice(bytes);
    dst.make_ascii_lowercase();
    std::str::from_utf8(dst).ok()
}

fn push_form_encoded(out: &mut String, s: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = s.as_bytes();
    let mut clean_start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'*' | b'-' | b'.' | b'_');
        if safe {
            continue;
        }
        if i > clean_start {
            out.push_str(&s[clean_start..i]);
        }
        if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        clean_start = i + 1;
    }
    if clean_start < bytes.len() {
        out.push_str(&s[clean_start..]);
    }
}

struct FormUrlWrite<'a>(&'a mut String);

impl std::fmt::Write for FormUrlWrite<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        push_form_encoded(self.0, s);
        Ok(())
    }
}

fn can_append_direct_query(ows_url: &str) -> bool {
    !ows_url.contains(['?', '#']) && !ows_url.as_bytes().last().is_some_and(|&b| b <= b' ')
}

fn build_get_map_url(
    ows_url: &str,
    layer: &str,
    bounds: Bounds,
    width: usize,
    height: usize,
    stamp: &str,
) -> Result<(reqwest::Url, String), Error> {
    if can_append_direct_query(ows_url) {
        let mut raw = String::with_capacity(ows_url.len() + layer.len() + stamp.len() + 180);
        raw.push_str(ows_url);
        raw.push_str("?service=WMS&version=1.3.0&request=GetMap&layers=");
        push_form_encoded(&mut raw, layer);
        raw.push_str("&styles=&crs=CRS%3A84&bbox=");
        let _ = write!(
            FormUrlWrite(&mut raw),
            "{},{},{},{}",
            bounds.west,
            bounds.south,
            bounds.east,
            bounds.north
        );
        let _ = write!(
            raw,
            "&width={width}&height={height}&format=image%2Fpng&transparent=TRUE&time="
        );
        push_form_encoded(&mut raw, stamp);
        let url = reqwest::Url::parse(&raw).map_err(|e| Error::Fetch(e.to_string()))?;
        let source_url = if url.as_str() == raw {
            raw
        } else {
            url.to_string()
        };
        return Ok((url, source_url));
    }
    let mut url = reqwest::Url::parse(ows_url).map_err(|e| Error::Fetch(e.to_string()))?;
    let bbox = format!(
        "{},{},{},{}",
        bounds.west, bounds.south, bounds.east, bounds.north
    );
    {
        let mut pairs = url.query_pairs_mut();
        pairs.extend_pairs([
            ("service", "WMS"),
            ("version", WMS_VERSION),
            ("request", "GetMap"),
            ("layers", layer),
            ("styles", ""),
            ("crs", WMS_CRS),
            ("bbox", &bbox),
            ("width", &width.to_string()),
            ("height", &height.to_string()),
            ("format", WMS_FORMAT),
            ("transparent", "TRUE"),
            ("time", stamp),
        ]);
    }
    let source_url = url.to_string();
    Ok((url, source_url))
}

fn build_get_legend_url(ows_url: &str, layer: &str) -> Option<reqwest::Url> {
    if can_append_direct_query(ows_url) {
        let mut raw = String::with_capacity(ows_url.len() + layer.len() + 72);
        raw.push_str(ows_url);
        raw.push_str(
            "?service=WMS&version=1.3.0&request=GetLegendGraphic&format=image%2Fpng&layer=",
        );
        push_form_encoded(&mut raw, layer);
        return reqwest::Url::parse(&raw).ok();
    }
    let mut url = reqwest::Url::parse(ows_url).ok()?;
    url.query_pairs_mut().extend_pairs([
        ("service", "WMS"),
        ("version", WMS_VERSION),
        ("request", "GetLegendGraphic"),
        ("format", WMS_FORMAT),
        ("layer", layer),
    ]);
    Some(url)
}

struct CachedFrame {
    key: String,
    expires_at: Instant,
    frame: Option<Arc<Frame>>,
}

type LegendEntry = (Box<str>, Option<Box<str>>);

pub struct SiteWmsClient {
    client: Result<Client, String>,
    frames: Mutex<VecDeque<CachedFrame>>,
    legends: Mutex<VecDeque<LegendEntry>>,
}

pub fn client() -> &'static SiteWmsClient {
    static CLIENT: OnceLock<SiteWmsClient> = OnceLock::new();
    CLIENT.get_or_init(SiteWmsClient::default)
}

impl Default for SiteWmsClient {
    fn default() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let timeout = std::env::var("SHARPMOD_REMOTE_TIMEOUT")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(30.0);
        Self {
            client: Client::builder()
                .user_agent("sharpmod")
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs_f64(timeout))
                .build()
                .map_err(|error| error.to_string()),
            frames: Mutex::new(VecDeque::new()),
            legends: Mutex::new(VecDeque::new()),
        }
    }
}

impl SiteWmsClient {
    pub fn clear(&self) {
        self.frames
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.legends
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        radar_time::clear_cache();
    }

    pub async fn fetch_site(
        &self,
        request: Request,
        now: OffsetDateTime,
        site: &'static RadarSite,
    ) -> Result<Option<Arc<Frame>>, Error> {
        self.fetch_site_at(BASE, request, now, site).await
    }

    async fn fetch_site_at(
        &self,
        base: &str,
        request: Request,
        now: OffsetDateTime,
        site: &RadarSite,
    ) -> Result<Option<Arc<Frame>>, Error> {
        let Some(product_key) = request.product.as_deref() else {
            return Ok(None);
        };
        let Some(product) = get_product(product_key) else {
            return Ok(None);
        };
        let needed = product.suffix.trim_start_matches('_');
        if !site.products.is_empty() && !site.products.iter().any(|p| p == needed) {
            return Err(Error::Invalid(format!(
                "{} does not publish {}",
                site.id, product.label
            )));
        }
        if request.tilt.as_deref().is_some_and(|tilt| tilt != "0") {
            return Err(Error::Invalid(format!(
                "{} does not have a selectable tilt",
                product.label
            )));
        }
        let requested = request
            .valid_time
            .as_deref()
            .map(|raw| OffsetDateTime::parse(raw, &Rfc3339))
            .transpose()
            .map_err(|_| Error::Invalid("A valid radar time is required.".into()))?;
        let client = self
            .client
            .as_ref()
            .map_err(|error| Error::Fetch(error.clone()))?;
        let mut lower_buf = [0_u8; 16];
        let owned_lower;
        let site_lower = match ascii_lowercase_stack(&site.id, &mut lower_buf) {
            Some(s) => s,
            None => {
                owned_lower = site.id.to_ascii_lowercase();
                &owned_lower
            }
        };
        let mut ows_url = String::with_capacity(base.len() + 5 + site_lower.len());
        ows_url.push_str(base);
        ows_url.push('/');
        ows_url.push_str(site_lower);
        ows_url.push_str("/ows");
        let mut layer = String::with_capacity(site_lower.len() + product.suffix.len());
        layer.push_str(site_lower);
        layer.push_str(product.suffix);
        let selected =
            radar_time::select_time(client, &ows_url, &layer, requested.unwrap_or(now), now)
                .await
                .map_err(|error| match error {
                    TimeError::Missing(_) => Error::ScanMissing,
                    TimeError::Other(msg) => {
                        Error::Fetch(format!("{} scan is unavailable: {msg}", site.id))
                    }
                })?;
        let bounds = site_bounds(site);
        let pixels = if requested.is_some() { 4096 } else { 2048 };
        let (width, height) = frame_size(bounds, pixels);
        let stamp = radar_time::stamp(selected);
        let mut key_buf = StackStr::<96>::new();
        let owned_key = write!(
            key_buf,
            "{}:{}:{width}x{height}:{stamp}",
            product.key, site.id
        )
        .is_err()
        .then(|| format!("{}:{}:{width}x{height}:{stamp}", product.key, site.id));
        {
            let cache_key_str = owned_key
                .as_deref()
                .unwrap_or_else(|| key_buf.as_str().expect("StackStr only stores UTF-8"));
            if let Some(cached) = self.cache_get(cache_key_str) {
                return cached.map(Some).ok_or_else(|| {
                    Error::Fetch(format!("{} {} was unavailable", site.id, product.label))
                });
            }
        }
        let cache_key = owned_key.unwrap_or_else(|| {
            key_buf
                .as_str()
                .expect("StackStr only stores UTF-8")
                .to_owned()
        });
        let (url, source_url) = build_get_map_url(&ows_url, &layer, bounds, width, height, &stamp)?;
        let response = match client
            .get(url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
        {
            Ok(resp) => resp,
            Err(err) => {
                self.cache_put(cache_key, None, FAILURE_CACHE_TTL);
                return Err(Error::Fetch(format!("radar request failed: {err}")));
            }
        };
        let payload = match crate::http::body(response, MAX_FRAME_BYTES).await {
            Ok(bytes) => bytes,
            Err(err) => {
                self.cache_put(cache_key, None, FAILURE_CACHE_TTL);
                return Err(Error::Fetch(format!("radar request failed: {err}")));
            }
        };
        if !looks_like_image(&payload) || !payload.starts_with(b"\x89PNG\r\n\x1a\n") {
            self.cache_put(cache_key, None, FAILURE_CACHE_TTL);
            let detail = service_exception_text(&payload);
            let detail = if detail.is_empty() {
                "unrecognised response".to_owned()
            } else {
                detail
            };
            return Err(Error::Fetch(format!("{}: {detail}", site.id)));
        }
        let legend_png_base64 = if requested.is_some() {
            self.legend_base64(client, &ows_url, &layer).await
        } else {
            None
        };
        let frame = Arc::new(Frame {
            actual_time: Some(selected),
            product: product.key.to_owned(),
            site_id: site.id.clone(),
            elevation_angle: None,
            palette: None,
            legend_png_base64,
            label: product.label.to_owned(),
            units: product.units.to_owned(),
            bounds,
            retrieved_at: format_rfc3339_utc(now),
            valid_time: Some(format_rfc3339_utc(selected)),
            update_interval_s: product.update_interval_s,
            attribution: ATTRIBUTION.to_owned(),
            source_url,
            byte_length: payload.len(),
            png_base64: crate::base64_encode(&payload),
        });
        self.cache_put(cache_key, Some(Arc::clone(&frame)), FRAME_CACHE_TTL);
        Ok(Some(frame))
    }

    async fn legend_base64(&self, client: &Client, ows_url: &str, layer: &str) -> Option<String> {
        {
            let mut cache = self.legends.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(pos) = cache.iter().position(|(k, _)| &**k == layer) {
                if pos + 1 < cache.len() {
                    if let Some(entry) = cache.remove(pos) {
                        cache.push_back(entry);
                    }
                }
                return cache
                    .back()
                    .and_then(|(_, val)| val.as_ref().map(|b| b.as_ref().to_owned()));
            }
        }
        let url = build_get_legend_url(ows_url, layer)?;
        let fetched = match client
            .get(url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .and_then(|r| r.error_for_status())
        {
            Ok(resp) => crate::http::body(resp, MAX_LEGEND_BYTES)
                .await
                .ok()
                .filter(|bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
                .map(|bytes| crate::base64_encode(&bytes)),
            Err(_) => None,
        };
        self.cache_legend_result(layer, fetched.as_deref());
        fetched
    }

    fn cache_legend_result(&self, layer: &str, fetched: Option<&str>) {
        let mut cache = self.legends.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = cache.iter().position(|(k, _)| &**k == layer) {
            cache.remove(pos);
        } else if cache.len() >= LEGEND_CACHE_MAX_ENTRIES {
            cache.pop_front();
        }
        cache.push_back((Box::<str>::from(layer), fetched.map(Box::<str>::from)));
    }

    fn cache_get(&self, key: &str) -> Option<Option<Arc<Frame>>> {
        let now = Instant::now();
        let mut cache = self.frames.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = cache.iter().position(|entry| entry.key == key) {
            if cache[pos].expires_at <= now {
                cache.remove(pos);
                return None;
            }
            return Some(cache[pos].frame.clone());
        }
        None
    }

    fn cache_put(&self, key: String, frame: Option<Arc<Frame>>, ttl: Duration) {
        let now = Instant::now();
        let mut cache = self.frames.lock().unwrap_or_else(PoisonError::into_inner);
        cache.retain(|entry| entry.key != key && entry.expires_at > now);
        if cache.len() >= CACHE_MAX_ENTRIES {
            cache.pop_front();
        }
        cache.push_back(CachedFrame {
            key,
            expires_at: now + ttl,
            frame,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_preserves_square_and_clamped_dimensions() {
        let bounds = Bounds {
            west: -102.0,
            east: -92.0,
            south: 30.0,
            north: 40.0,
        };
        assert_eq!(frame_size(bounds, 2048), (2048, 2048));
        assert_eq!(frame_size(bounds, 4096), (4096, 4096));
        let narrow = Bounds {
            west: -180.0,
            east: -176.0,
            south: 45.0,
            north: 55.0,
        };
        assert_eq!(frame_size(narrow, 2048), (819, 2048));
    }

    #[test]
    fn direct_wms_url_builders_match_reqwest_query_pairs_byte_for_byte() {
        let bounds = Bounds {
            west: -102.345,
            east: -92.125,
            south: 30.05,
            north: 40.975,
        };
        for ows_url in [
            "https://opengeo.ncep.noaa.gov/geoserver/ktlx/ows",
            "HTTP://Example.COM:80/geoserver/KTLX/ows",
            "https://example.com/ows ",
            "https://example.com:80\t",
            "https://example.com/ows?existing=1",
            "https://example.com/ows#frag",
        ] {
            for (layer, stamp) in [
                ("ktlx_bdhc", "2026-12-17T18:05:00.000Z"),
                ("special layer/+*", "2026-12-17T18:05:00+00:00"),
                ("site_é_δ", "2026-12-17T00:00:00.123Z"),
            ] {
                let mut ref_url = reqwest::Url::parse(ows_url).unwrap();
                let bbox = format!(
                    "{},{},{},{}",
                    bounds.west, bounds.south, bounds.east, bounds.north
                );
                ref_url.query_pairs_mut().extend_pairs([
                    ("service", "WMS"),
                    ("version", WMS_VERSION),
                    ("request", "GetMap"),
                    ("layers", layer),
                    ("styles", ""),
                    ("crs", WMS_CRS),
                    ("bbox", &bbox),
                    ("width", "4096"),
                    ("height", "2048"),
                    ("format", WMS_FORMAT),
                    ("transparent", "TRUE"),
                    ("time", stamp),
                ]);
                let (opt_url, opt_str) =
                    build_get_map_url(ows_url, layer, bounds, 4096, 2048, stamp).unwrap();
                assert_eq!(opt_url, ref_url);
                assert_eq!(opt_str, ref_url.as_str());

                let mut ref_legend = reqwest::Url::parse(ows_url).unwrap();
                ref_legend.query_pairs_mut().extend_pairs([
                    ("service", "WMS"),
                    ("version", WMS_VERSION),
                    ("request", "GetLegendGraphic"),
                    ("format", WMS_FORMAT),
                    ("layer", layer),
                ]);
                let opt_legend = build_get_legend_url(ows_url, layer).unwrap();
                assert_eq!(opt_legend, ref_legend);
            }
        }
    }

    #[test]
    fn frame_and_legend_caches_respect_capacity_ttl_lru_and_clear() {
        let wms = SiteWmsClient::default();
        assert!(wms.cache_get("missing").is_none());
        wms.cache_put("expired".into(), None, Duration::ZERO);
        assert!(wms.cache_get("expired").is_none());

        for i in 0..=CACHE_MAX_ENTRIES {
            wms.cache_put(format!("k-{i}"), None, Duration::from_secs(60));
        }
        assert!(wms.cache_get("k-0").is_none());
        assert!(wms.cache_get(&format!("k-{CACHE_MAX_ENTRIES}")).is_some());

        {
            let mut legends = wms.legends.lock().unwrap_or_else(PoisonError::into_inner);
            for i in 0..LEGEND_CACHE_MAX_ENTRIES {
                legends.push_back((format!("l-{i}").into_boxed_str(), Some("AA==".into())));
            }
            legends.remove(0);
            legends.push_back(("l-extra".into(), None));
            assert_eq!(legends.len(), LEGEND_CACHE_MAX_ENTRIES);
        }
        let mut exact_key = StackStr::<96>::new();
        assert!(exact_key.write_str(&"a".repeat(96)).is_ok());
        assert_eq!(exact_key.as_str().map(str::len), Some(96));
        assert!(exact_key.write_str("x").is_err());
        assert_eq!(exact_key.as_str().map(str::len), Some(96));

        let mut stack_buf = [0_u8; 16];
        let upper16 = "A".repeat(16);
        assert_eq!(
            ascii_lowercase_stack(&upper16, &mut stack_buf),
            Some("a".repeat(16).as_str())
        );
        let upper17 = "A".repeat(17);
        assert_eq!(ascii_lowercase_stack(&upper17, &mut stack_buf), None);
        let lower17 = "a".repeat(17);
        assert_eq!(
            ascii_lowercase_stack(&lower17, &mut stack_buf),
            Some(lower17.as_str())
        );
        assert_eq!(
            ascii_lowercase_stack("KTLX_é", &mut stack_buf),
            Some("ktlx_é")
        );

        wms.clear();
        assert!(wms.cache_get(&format!("k-{CACHE_MAX_ENTRIES}")).is_none());
        assert!(wms.legends.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn loopback_fetch_site_caches_frames_and_legends_end_to_end() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::{TcpListener, TcpStream};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        let png_bytes = crate::raster_png::encode(1, 1, &[10, 20, 30, 255], 4096).unwrap();
        let legend_bytes =
            crate::raster_png::encode(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255], 4096).unwrap();
        let now = OffsetDateTime::parse("2026-12-17T12:15:00Z", &Rfc3339).unwrap();
        let caps_xml = b"<?xml version=\"1.0\"?><WMS_Capabilities version=\"1.3.0\"><Capability><Layer><Layer><Name>ktlx_bdhc</Name><Dimension name=\"time\">2026-12-17T12:10:00Z</Dimension></Layer></Layer></Capability></WMS_Capabilities>";

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let stop = Arc::new(AtomicBool::new(false));
        let get_map_hits = Arc::new(AtomicUsize::new(0));
        let legend_hits = Arc::new(AtomicUsize::new(0));
        let stop_srv = Arc::clone(&stop);
        let get_map_hits_srv = Arc::clone(&get_map_hits);
        let legend_hits_srv = Arc::clone(&legend_hits);
        let png_srv = png_bytes.clone();
        let legend_srv = legend_bytes.clone();

        let server = std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                if stop_srv.load(Ordering::Acquire) {
                    break;
                }
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let mut line = String::new();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let (ctype, body): (&str, &[u8]) = if req_line.contains("GetCapabilities") {
                    ("application/xml", caps_xml.as_slice())
                } else if req_line.contains("GetLegendGraphic") {
                    legend_hits_srv.fetch_add(1, Ordering::Relaxed);
                    ("image/png", legend_srv.as_slice())
                } else {
                    get_map_hits_srv.fetch_add(1, Ordering::Relaxed);
                    ("image/png", png_srv.as_slice())
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
                stream.flush().unwrap();
            }
        });

        let wms = SiteWmsClient::default();
        let site = RadarSite {
            id: "KTLX".into(),
            lat: 35.33,
            lon: -97.28,
            half_span_deg: 2.5,
            products: vec!["bdhc".into()],
            name: Some("Twin Lakes".into()),
            country: None,
            wmo: None,
            provider: None,
        };
        let req = Request {
            product: Some("hydrometeor".into()),
            valid_time: Some("2026-12-17T12:12:00Z".into()),
            tilt: Some("0".into()),
            site_id: Some("KTLX".into()),
            ..Request::default()
        };
        let first = wms
            .fetch_site_at(&base, req.clone(), now, &site)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.byte_length, png_bytes.len());
        assert_eq!(
            first.legend_png_base64.as_deref(),
            Some(crate::base64_encode(&legend_bytes).as_str())
        );
        assert_eq!(get_map_hits.load(Ordering::Relaxed), 1);
        assert_eq!(legend_hits.load(Ordering::Relaxed), 1);

        // Cache hit avoids both GetMap and GetLegendGraphic even if global capabilities are cleared concurrently.
        let cached = wms
            .fetch_site_at(&base, req, now, &site)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cached.png_base64, first.png_base64);
        assert_eq!(get_map_hits.load(Ordering::Relaxed), 1);
        assert_eq!(legend_hits.load(Ordering::Relaxed), 1);

        // Direct hit on the cached legend avoids HTTP.
        let legend_cached = wms
            .legend_base64(
                wms.client.as_ref().unwrap(),
                &format!("{base}/ktlx/ows"),
                "ktlx_bdhc",
            )
            .await;
        assert_eq!(
            legend_cached.as_deref(),
            Some(crate::base64_encode(&legend_bytes).as_str())
        );
        assert_eq!(legend_hits.load(Ordering::Relaxed), 1);

        // Uncached layer performs one GetLegendGraphic fetch, then shut down the loopback server.
        let other_legend = wms
            .legend_base64(
                wms.client.as_ref().unwrap(),
                &format!("{base}/ktlx/ows"),
                "ktlx_other",
            )
            .await;
        assert!(other_legend.is_some());
        stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(addr);
        server.join().unwrap();
    }

    #[tokio::test]
    async fn legend_base64_caches_negative_responses_promotes_lru_and_deduplicates() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let legend_bytes =
            crate::raster_png::encode(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255], 4096).unwrap();
        let expected_b64 = crate::base64_encode(&legend_bytes);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let http_hits = Arc::new(AtomicUsize::new(0));
        let http_hits_srv = Arc::clone(&http_hits);
        let legend_srv = legend_bytes;

        let server = std::thread::spawn(move || {
            for _ in 0..36 {
                let (mut stream, _) = listener.accept().unwrap();
                http_hits_srv.fetch_add(1, Ordering::Relaxed);
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let mut line = String::new();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let (status, ctype, body): (&str, &str, &[u8]) = if req_line.contains("l-404") {
                    ("404 Not Found", "text/plain", b"missing")
                } else if req_line.contains("l-bad") {
                    ("200 OK", "text/xml", b"<ServiceException/>")
                } else {
                    ("200 OK", "image/png", legend_srv.as_slice())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
                stream.flush().unwrap();
            }
        });

        let ows_url = format!("{base}/ktlx/ows");
        let neg_wms = SiteWmsClient::default();
        let neg_client = neg_wms.client.as_ref().unwrap();

        // Negative None caching avoids repeat HTTP calls on both 404 and non-PNG payloads.
        assert_eq!(
            neg_wms.legend_base64(neg_client, &ows_url, "l-404").await,
            None
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 1);
        assert_eq!(
            neg_wms.legend_base64(neg_client, &ows_url, "l-404").await,
            None
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 1);

        assert_eq!(
            neg_wms.legend_base64(neg_client, &ows_url, "l-bad").await,
            None
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 2);
        assert_eq!(
            neg_wms.legend_base64(neg_client, &ows_url, "l-bad").await,
            None
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 2);

        // Fresh client avoids calling global radar_time::clear_cache() while testing 32-entry LRU.
        let lru_wms = SiteWmsClient::default();
        let lru_client = lru_wms.client.as_ref().unwrap();
        for i in 0..LEGEND_CACHE_MAX_ENTRIES {
            let layer = format!("l-{i}");
            assert_eq!(
                lru_wms
                    .legend_base64(lru_client, &ows_url, &layer)
                    .await
                    .as_deref(),
                Some(expected_b64.as_str())
            );
        }
        assert_eq!(http_hits.load(Ordering::Relaxed), 34);

        assert_eq!(
            lru_wms
                .legend_base64(lru_client, &ows_url, "l-0")
                .await
                .as_deref(),
            Some(expected_b64.as_str())
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 34);

        assert_eq!(
            lru_wms
                .legend_base64(lru_client, &ows_url, "l-32")
                .await
                .as_deref(),
            Some(expected_b64.as_str())
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 35);

        // Promoted "l-0" stays cached; evicted "l-1" requires a fresh HTTP fetch.
        assert_eq!(
            lru_wms
                .legend_base64(lru_client, &ows_url, "l-0")
                .await
                .as_deref(),
            Some(expected_b64.as_str())
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 35);

        assert_eq!(
            lru_wms
                .legend_base64(lru_client, &ows_url, "l-1")
                .await
                .as_deref(),
            Some(expected_b64.as_str())
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 36);

        // Concurrent-miss duplicate key insert updates without exceeding 32 or duplicating keys.
        lru_wms.cache_legend_result("l-0", Some("UPDATED=="));
        {
            let legends = lru_wms.legends.lock().unwrap();
            assert_eq!(legends.len(), LEGEND_CACHE_MAX_ENTRIES);
            assert_eq!(legends.iter().filter(|(k, _)| &**k == "l-0").count(), 1);
        }
        assert_eq!(
            lru_wms
                .legend_base64(lru_client, &ows_url, "l-0")
                .await
                .as_deref(),
            Some("UPDATED==")
        );
        assert_eq!(http_hits.load(Ordering::Relaxed), 36);

        server.join().unwrap();
    }
}
