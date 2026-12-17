use flate2::{read::GzDecoder, write::GzEncoder, Compression, GzBuilder};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub enum BridgeCacheError {
    TooLarge,
    Io(io::Error),
    Json(serde_json::Error),
}

impl From<io::Error> for BridgeCacheError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for BridgeCacheError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

pub fn is_regular_entry(meta: &Metadata) -> bool {
    let regular = !meta.file_type().is_symlink();
    #[cfg(windows)]
    let regular = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        regular && (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) == 0
    };
    regular
}

pub fn mtime_epoch_seconds(meta: &Metadata) -> f64 {
    let Ok(modified) = meta.modified() else {
        return 0.0;
    };
    match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(err) => -err.duration().as_secs_f64(),
    }
}

pub fn now_epoch_seconds() -> f64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(err) => -err.duration().as_secs_f64(),
    }
}

pub fn decompress_gzip_bounded<R: Read>(
    reader: R,
    max_bytes: usize,
) -> Result<Vec<u8>, BridgeCacheError> {
    let decoder = GzDecoder::new(reader);
    let mut limited = decoder.take(max_bytes as u64 + 1);
    let mut out = Vec::new();
    limited.read_to_end(&mut out)?;
    if out.len() > max_bytes {
        return Err(BridgeCacheError::TooLarge);
    }
    Ok(out)
}

pub fn compress_gzip_level1(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder: GzEncoder<Vec<u8>> = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::fast());
    encoder.write_all(data)?;
    encoder.finish()
}

pub struct LiteralValue(pub Value);

impl<'de> Deserialize<'de> for LiteralValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = LiteralValue;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any valid JSON value")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::Bool(v)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::Number(v.into())))
            }
            fn visit_i128<E: de::Error>(self, v: i128) -> Result<Self::Value, E> {
                serde_json::Number::from_i128(v)
                    .map(|n| LiteralValue(Value::Number(n)))
                    .ok_or_else(|| E::custom("number out of range"))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::Number(v.into())))
            }
            fn visit_u128<E: de::Error>(self, v: u128) -> Result<Self::Value, E> {
                serde_json::Number::from_u128(v)
                    .map(|n| LiteralValue(Value::Number(n)))
                    .ok_or_else(|| E::custom("number out of range"))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| LiteralValue(Value::Number(n)))
                    .ok_or_else(|| E::custom("number out of range"))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::String(v.to_owned())))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::String(v)))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::Null))
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                Deserialize::deserialize(d)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(LiteralValue(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
                while let Some(elem) = seq.next_element::<LiteralValue>()? {
                    items.push(elem.0);
                }
                Ok(LiteralValue(Value::Array(items)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = serde_json::Map::new();
                while let Some((key, value)) = map.next_entry::<String, LiteralValue>()? {
                    values.insert(key, value.0);
                }
                Ok(LiteralValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(V)
    }
}

pub fn deserialize_literal_json_str(text: &str) -> Result<Value, serde_json::Error> {
    serde_json::from_str::<LiteralValue>(text).map(|v| v.0)
}

pub fn deserialize_literal_json_slice(bytes: &[u8]) -> Result<Value, serde_json::Error> {
    serde_json::from_slice::<LiteralValue>(bytes).map(|v| v.0)
}

pub fn deserialize_literal_json_map(
    bytes: &[u8],
) -> Result<serde_json::Map<String, Value>, serde_json::Error> {
    match deserialize_literal_json_slice(bytes)? {
        Value::Object(map) => Ok(map),
        _ => Err(de::Error::custom("expected a JSON object")),
    }
}

pub fn deserialize_literal_value<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Value, D::Error> {
    LiteralValue::deserialize(deserializer).map(|v| v.0)
}

pub fn deserialize_literal_value_vec<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Value>, D::Error> {
    Vec::<LiteralValue>::deserialize(deserializer)
        .map(|items| items.into_iter().map(|v| v.0).collect())
}

pub fn deserialize_literal_value_map<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<std::collections::HashMap<String, Value>, D::Error> {
    std::collections::HashMap::<String, LiteralValue>::deserialize(deserializer)
        .map(|items| items.into_iter().map(|(k, v)| (k, v.0)).collect())
}

pub fn deserialize_literal_opt_json_map<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Map<String, Value>>, D::Error> {
    match Option::<LiteralValue>::deserialize(deserializer)? {
        None => Ok(None),
        Some(LiteralValue(Value::Object(map))) => Ok(Some(map)),
        Some(_) => Err(de::Error::custom("expected a JSON object or null")),
    }
}

fn parse_literal_json_object(decoded: &[u8]) -> Option<serde_json::Map<String, Value>> {
    match deserialize_literal_json_slice(decoded).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

pub fn read_gzip_json_object_from_bytes(
    compressed: &[u8],
    max_bytes: usize,
) -> Option<serde_json::Map<String, Value>> {
    let decoded = decompress_gzip_bounded(compressed, max_bytes).ok()?;
    parse_literal_json_object(&decoded)
}

pub fn read_live_cache_file(
    path: &Path,
    ttl_seconds: f64,
    now_secs: f64,
    max_bytes: usize,
) -> Option<serde_json::Map<String, Value>> {
    let lmeta = fs::symlink_metadata(path).ok()?;
    if !is_regular_entry(&lmeta) || !lmeta.is_file() {
        return None;
    }
    if ttl_seconds.is_nan() {
        return None;
    }
    if now_secs - mtime_epoch_seconds(&lmeta) >= ttl_seconds {
        return None;
    }
    let file = File::open(path).ok()?;
    let decoded = decompress_gzip_bounded(file, max_bytes).ok()?;
    parse_literal_json_object(&decoded)
}

#[derive(Clone, Debug)]
pub struct CachedFileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub mtime_secs: f64,
}

pub fn collect_live_cache_entries(
    search_root: &Path,
    exclude: &Path,
) -> io::Result<Vec<CachedFileEntry>> {
    let Ok(root_meta) = fs::symlink_metadata(search_root) else {
        return Ok(Vec::new());
    };
    if !is_regular_entry(&root_meta) || !root_meta.is_dir() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    let mut pending = vec![search_root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(children) = fs::read_dir(&dir) else {
            continue;
        };
        for entry_res in children {
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            if path == exclude {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !is_regular_entry(&meta) {
                continue;
            }
            if meta.is_dir() {
                pending.push(path);
            } else if meta.is_file() {
                let name = entry.file_name();
                if name.to_string_lossy().ends_with(".json.gz") {
                    entries.push(CachedFileEntry {
                        path,
                        size: meta.len(),
                        mtime_secs: mtime_epoch_seconds(&meta),
                    });
                }
            }
        }
    }
    entries.sort_by(|a, b| {
        a.mtime_secs
            .total_cmp(&b.mtime_secs)
            .then_with(|| a.size.cmp(&b.size))
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(entries)
}

pub fn write_bytes_atomically(path: &Path, payload: &[u8], unique_suffix: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let temp = path.with_file_name(format!(
        "{}.{}.part",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "cache".to_string()),
        unique_suffix
    ));
    let mut handle = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(err) = handle.write_all(payload) {
        drop(handle);
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    drop(handle);
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
}

pub fn glob_matches(pattern: &str, text: &str) -> bool {
    // Storage scans usually ask for "*" or a literal suffix. Keep the
    // general matcher for classes, wildcards and Unicode case conversion.
    if let Some(suffix) = pattern.strip_prefix('*') {
        if suffix.is_empty() {
            return true;
        }
        if !suffix.contains(['*', '?', '[']) {
            #[cfg(not(windows))]
            return text.ends_with(suffix);
            #[cfg(windows)]
            if suffix.is_ascii() && text.is_ascii() {
                return text.len() >= suffix.len()
                    && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix);
            }
        }
    }

    #[cfg(windows)]
    let (p_owned, t_owned) = (pattern.to_lowercase(), text.to_lowercase());
    #[cfg(not(windows))]
    let (p_owned, t_owned) = (pattern.to_string(), text.to_string());

    let p: Vec<char> = p_owned.chars().collect();
    let t: Vec<char> = t_owned.chars().collect();
    glob_match_chars(&p, &t)
}

fn glob_match_chars(p: &[char], t: &[char]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        '*' => {
            let mut rest = 1;
            while rest < p.len() && p[rest] == '*' {
                rest += 1;
            }
            for i in 0..=t.len() {
                if glob_match_chars(&p[rest..], &t[i..]) {
                    return true;
                }
            }
            false
        }
        '?' => !t.is_empty() && glob_match_chars(&p[1..], &t[1..]),
        '[' => {
            if t.is_empty() {
                return false;
            }
            if let Some(end_offset) = p[1..].iter().position(|&c| c == ']') {
                let class_slice = &p[1..1 + end_offset];
                if !class_slice.is_empty() {
                    let (negate, items) = if class_slice[0] == '!' || class_slice[0] == '^' {
                        (true, &class_slice[1..])
                    } else {
                        (false, class_slice)
                    };
                    let ch = t[0];
                    let mut matched = false;
                    let mut i = 0;
                    while i < items.len() {
                        if i + 2 < items.len() && items[i + 1] == '-' {
                            if items[i] <= ch && ch <= items[i + 2] {
                                matched = true;
                            }
                            i += 3;
                        } else {
                            if items[i] == ch {
                                matched = true;
                            }
                            i += 1;
                        }
                    }
                    let pass = if negate { !matched } else { matched };
                    return pass && glob_match_chars(&p[2 + end_offset..], &t[1..]);
                }
            }
            t[0] == '[' && glob_match_chars(&p[1..], &t[1..])
        }
        ch => !t.is_empty() && t[0] == ch && glob_match_chars(&p[1..], &t[1..]),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScannedStorageFile {
    pub path: PathBuf,
    pub size: u64,
    pub ready: bool,
}

pub fn scan_storage_files(
    root: &Path,
    patterns: &[String],
    partial_cutoff_epoch_secs: f64,
) -> io::Result<Vec<ScannedStorageFile>> {
    let root_meta = match fs::symlink_metadata(root) {
        Ok(m) => m,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    if !is_regular_entry(&root_meta) {
        return Ok(Vec::new());
    }
    let boundary = match fs::canonicalize(root) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };

    let mut result = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(parent) = pending.pop() {
        let Ok(resolved_parent) = fs::canonicalize(&parent) else {
            continue;
        };
        if !resolved_parent.starts_with(&boundary) {
            continue;
        }
        let children = match fs::read_dir(&parent) {
            Ok(rd) => rd,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err),
        };
        for child_res in children {
            let child = match child_res {
                Ok(c) => c,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err),
            };
            let child_path = child.path();
            let info = match fs::symlink_metadata(&child_path) {
                Ok(m) => m,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err),
            };
            if !is_regular_entry(&info) {
                continue;
            }
            if info.is_dir() {
                pending.push(child_path);
            } else if info.is_file() {
                let name = child.file_name().to_string_lossy().into_owned();
                if patterns.iter().any(|pat| glob_matches(pat, &name)) {
                    let ready = !name.ends_with(".part")
                        || mtime_epoch_seconds(&info) < partial_cutoff_epoch_secs;
                    result.push(ScannedStorageFile {
                        path: child_path,
                        size: info.len(),
                        ready,
                    });
                }
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gzip_round_trip_and_bomb_limit() {
        let payload = br#"{"status":"ok","items":[1,2,3]}"#;
        let gz = compress_gzip_level1(payload).expect("compress");
        let parsed = read_gzip_json_object_from_bytes(&gz, 1024).expect("parse");
        assert_eq!(parsed.get("status").and_then(|v| v.as_str()), Some("ok"));
        assert!(matches!(
            decompress_gzip_bounded(&gz[..], 8),
            Err(BridgeCacheError::TooLarge)
        ));
        let arr_gz = compress_gzip_level1(b"[1,2]").expect("compress arr");
        assert!(read_gzip_json_object_from_bytes(&arr_gz, 1024).is_none());
    }

    #[test]
    fn raw_value_sentinel_maps_round_trip_unchanged() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sharpmod_raw_val_cache_{nanos}"));
        let cache_path = root.join("entry.json.gz");

        for inner_text in ["null", "not-json"] {
            let mut sentinel = serde_json::Map::new();
            sentinel.insert(
                "$serde_json::private::RawValue".to_owned(),
                Value::String(inner_text.to_owned()),
            );
            let mut expected = serde_json::Map::new();
            expected.insert("a".to_owned(), Value::Object(sentinel.clone()));

            let payload = serde_json::to_vec(&Value::Object(expected.clone())).expect("serialize");
            let compressed = compress_gzip_level1(&payload).expect("compress");
            assert_eq!(
                read_gzip_json_object_from_bytes(&compressed, 1024),
                Some(expected.clone())
            );

            write_bytes_atomically(&cache_path, &compressed, inner_text).expect("atomic write");
            let now = now_epoch_seconds() + 1.0;
            assert_eq!(
                read_live_cache_file(&cache_path, 3600.0, now, 1024),
                Some(expected)
            );

            // Top-level single-key sentinel object also round-trips untouched.
            let top_payload =
                serde_json::to_vec(&Value::Object(sentinel.clone())).expect("serialize top");
            let top_gz = compress_gzip_level1(&top_payload).expect("compress top");
            assert_eq!(
                read_gzip_json_object_from_bytes(&top_gz, 1024),
                Some(sentinel)
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cached_contour_coordinates_round_trip_exactly() {
        let position = [-126.88231999999999_f64, 35.602684999999994_f64];
        let payload = serde_json::to_vec(&serde_json::json!({"position": position}))
            .expect("serialize coordinates");
        let compressed = compress_gzip_level1(&payload).expect("compress");
        let cached = read_gzip_json_object_from_bytes(&compressed, 1024).expect("parse");
        let coordinates = cached["position"].as_array().expect("coordinates");
        assert_eq!(coordinates.len(), position.len());
        for (value, expected) in coordinates.iter().zip(position) {
            assert_eq!(
                value.as_f64().expect("coordinate").to_bits(),
                expected.to_bits()
            );
        }
    }

    #[test]
    fn storage_suffixes_keep_platform_case_and_glob_semantics() {
        assert!(glob_matches("*", ""));
        assert!(glob_matches("*.part", ".part"));
        assert!(!glob_matches("*.json.gz", ".gz"));
        assert!(glob_matches("*.png", "降水.png"));
        assert_eq!(glob_matches("*.png", "frame.PNG"), cfg!(windows));
        assert_eq!(glob_matches("*k", "sampleK"), cfg!(windows));
        assert!(glob_matches("*.[jp]?g", "frame.jpg"));
        assert!(!glob_matches("*.[jp]?g", "frame.svg"));
        assert!(glob_matches("*x*.png", "ax7.png"));
    }

    #[test]
    fn glob_and_storage_scanner_filter_symlinks_and_parts() {
        assert!(glob_matches("*.json.gz", "frame.json.gz"));
        assert!(!glob_matches("*.json.gz", "frame.png"));
        assert!(glob_matches("a?c", "abc"));

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sharpmod_scan_test_{nanos}"));
        let sub = root.join("sub");
        fs::create_dir_all(&sub).expect("mkdir");
        fs::write(sub.join("a.png"), b"12345").expect("write png");
        fs::write(sub.join("b.part"), b"12").expect("write part");

        let scanned = scan_storage_files(&root, &["*.png".to_string(), "*.part".to_string()], 0.0)
            .expect("scan");
        assert_eq!(scanned.len(), 2);
        let png = scanned.iter().find(|f| f.path.ends_with("a.png")).unwrap();
        let part = scanned.iter().find(|f| f.path.ends_with("b.part")).unwrap();
        assert!(png.ready);
        assert_eq!(png.size, 5);
        assert!(!part.ready);

        #[cfg(unix)]
        {
            let link_path = root.join("sym.png");
            std::os::unix::fs::symlink(sub.join("a.png"), &link_path).expect("symlink");
            let after = scan_storage_files(&root, &["*.png".to_string()], 0.0).expect("scan2");
            assert_eq!(after.len(), 1);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn live_cache_collector_ignores_symlinks_and_cycles() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sharpmod_live_sym_test_{nanos}"));
        let cache = root.join("cache");
        let outside = root.join("outside");
        fs::create_dir_all(&cache).expect("mkdir cache");
        fs::create_dir_all(&outside).expect("mkdir outside");
        let keep = cache.join("keep.json.gz");
        let excluded = cache.join("excluded.json.gz");
        let out_file = outside.join("outside.json.gz");
        fs::write(&keep, b"123").expect("write keep");
        fs::write(&excluded, b"456").expect("write excluded");
        fs::write(&out_file, b"789").expect("write outside");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&out_file, cache.join("link.json.gz")).expect("file sym");
            std::os::unix::fs::symlink(&outside, cache.join("ext_dir")).expect("dir sym");
            std::os::unix::fs::symlink(&cache, cache.join("cycle")).expect("cycle sym");
        }

        let got = collect_live_cache_entries(&cache, &excluded).expect("collect");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, keep);
        let _ = fs::remove_dir_all(&root);
    }
}
