//! Klien MOTIS — trip planner antar-moda.
//!
//! MOTIS adalah routing engine (OSM + GTFS) yang Asca jalankan sendiri di
//! https://gtmt.nginovasi.id (Basic auth). Server ini memakainya untuk:
//!   - geocode: nama tempat -> koordinat / stop ID (MOTIS punya geocoder
//!     sendiri yang kenal halte + moda; cadangan Photon lalu Nominatim)
//!   - plan: rute dari A ke B, antar-moda (jalan, bus, kereta, pesawat, ...)
//!
//! Kredensial MOTIS TIDAK ada di repo ini. Isi lewat env (lihat README):
//!   MOTIS_API_BASE (default https://gtmt.nginovasi.id)
//!   MOTIS_USER, MOTIS_PASS — dibaca dari file .env di server (mode 600).
//!
//! Catatan tarif: GTFS yang dipakai MOTIS saat ini tidak berisi data tarif,
//! jadi `withFares=true` mengembalikan fares null; harga ditandai belum tersedia.
//! Perjalanan di-dedupe lalu diurutkan menurut skor kepraktisan (lihat
//! `rank_itineraries`); indeks 0 = rekomendasi.
//!
//! Tempat (`Place`) disimpan sebagai objek JSON karena urutan dan ada-tidaknya
//! field-nya berbeda per sumber (MOTIS/Photon/Nominatim), persis seperti di TS.

use crate::http;
use crate::js::{self, get, idx, nn, put, s, JsError, JsResult, Obj};
use base64::Engine as _;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static MOTIS_BASE: Lazy<String> =
    Lazy::new(|| std::env::var("MOTIS_API_BASE").unwrap_or_else(|_| "https://gtmt.nginovasi.id".into()));

const UA: &str = "nusantara-mcp/1.1";

fn motis_headers() -> Vec<(&'static str, String)> {
    let mut h = vec![("user-agent", UA.to_string())];
    let user = std::env::var("MOTIS_USER").unwrap_or_default();
    let pass = std::env::var("MOTIS_PASS").unwrap_or_default();
    if !user.is_empty() && !pass.is_empty() {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        h.push(("authorization", format!("Basic {token}")));
    }
    h
}

async fn get_json(url: &str, headers: &[(&str, String)], timeout_ms: u64) -> JsResult<Value> {
    http::get_json(url, headers, timeout_ms, |st| format!("HTTP {st} untuk {url}")).await
}

fn is_number(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(_)))
}

fn upper(v: Option<&Value>, default: &str) -> Value {
    s(&js::to_string(Some(nn(v).unwrap_or(&s(default)))).to_uppercase())
}

/// `lat`/`lon` sebuah Place (angka).
pub fn lat(p: &Value) -> f64 {
    js::to_number(p.get("lat"))
}
pub fn lon(p: &Value) -> f64 {
    js::to_number(p.get("lon"))
}

// ---------- geocoding ----------

async fn geocode_motis(text: &str, num_results: usize) -> JsResult<Vec<Value>> {
    let url = format!(
        "{}/api/v1/geocode?{}",
        *MOTIS_BASE,
        http::query(&[("text", text.into()), ("numResults", num_results.to_string())])
    );
    let d = get_json(&url, &motis_headers(), 30000).await?;
    let arr = if d.is_array() { Some(&d) } else { nn(get(Some(&d), "results")) };
    Ok(js::arr(arr)
        .iter()
        .filter(|r| is_number(r.get("lat")) && is_number(r.get("lon")))
        .map(|r| {
            let mut o = Obj::new();
            put(&mut o, "name", r.get("name").cloned());
            put(&mut o, "lat", r.get("lat").cloned());
            put(&mut o, "lon", r.get("lon").cloned());
            o.insert("type".into(), nn(r.get("type")).cloned().unwrap_or(s("STOP")));
            put(&mut o, "stopId", r.get("id").cloned());
            put(&mut o, "modes", r.get("modes").cloned());
            o.insert("source".into(), s("motis"));
            Value::Object(o)
        })
        .collect())
}

async fn geocode_photon(text: &str, limit: usize) -> JsResult<Vec<Value>> {
    let url = format!(
        "https://photon.komoot.io/api/?{}",
        http::query(&[("q", text.into()), ("limit", limit.to_string())])
    );
    let d = get_json(&url, &[("user-agent", UA.into())], 30000).await?;
    let mut out = Vec::new();
    for f in js::arr_or_empty(get(Some(&d), "features")) {
        let props = get(Some(f), "properties");
        let parts: Vec<&Value> = ["name", "city", "state"]
            .iter()
            .filter_map(|k| get(props, k))
            .filter(|v| js::truthy(Some(v)))
            .collect();
        let joined = parts.iter().map(|v| js::join_part(v)).collect::<Vec<_>>().join(", ");
        let coords = get(get(Some(f), "geometry"), "coordinates");
        let mut o = Obj::new();
        o.insert("name".into(), s(if joined.is_empty() { text } else { &joined }));
        put(&mut o, "lon", idx(coords, 0).cloned());
        put(&mut o, "lat", idx(coords, 1).cloned());
        o.insert("type".into(), upper(get(props, "osm_value"), "place"));
        o.insert("source".into(), s("photon"));
        if is_number(o.get("lat")) && is_number(o.get("lon")) {
            out.push(Value::Object(o));
        }
    }
    Ok(out)
}

// Nominatim: kebijakan 1 request/detik + User-Agent yang jelas.
static LAST_NOMINATIM: Lazy<tokio::sync::Mutex<Option<Instant>>> = Lazy::new(|| tokio::sync::Mutex::new(None));

async fn geocode_nominatim(text: &str, limit: usize) -> JsResult<Vec<Value>> {
    {
        let mut last = LAST_NOMINATIM.lock().await;
        if let Some(t) = *last {
            let wait = Duration::from_millis(1100).saturating_sub(t.elapsed());
            tokio::time::sleep(wait).await;
        }
        *last = Some(Instant::now());
    }
    let url = format!(
        "https://nominatim.openstreetmap.org/search?{}",
        http::query(&[("q", text.into()), ("format", "json".into()), ("limit", limit.to_string())])
    );
    let d = get_json(&url, &[("user-agent", UA.into())], 30000).await?;
    let mut out = Vec::new();
    for r in js::arr(Some(&d)) {
        let la = js::to_number(r.get("lat"));
        let lo = js::to_number(r.get("lon"));
        if !la.is_finite() || !lo.is_finite() {
            continue;
        }
        let mut o = Obj::new();
        put(&mut o, "name", r.get("display_name").cloned());
        o.insert("lat".into(), js::num(la));
        o.insert("lon".into(), js::num(lo));
        o.insert("type".into(), upper(r.get("type"), "place"));
        o.insert("source".into(), s("nominatim"));
        out.push(Value::Object(o));
    }
    Ok(out)
}

// Cache sederhana: nama tempat yang sering dicari tidak perlu di-geocode ulang.
static PLACE_CACHE: Lazy<Mutex<HashMap<String, Value>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// "lat,lon" mentah: `^(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)$`
fn parse_lat_lon(t: &str) -> Option<(f64, f64)> {
    fn num_part(p: &str) -> Option<f64> {
        let body = p.strip_prefix('-').unwrap_or(p);
        let (i, f) = match body.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (body, None),
        };
        let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
        (digits(i) && f.is_none_or(digits)).then(|| js::str_to_number(p))
    }
    // `t` sudah di-trim; `\s*` di sekitar koma = whitespace JS.
    let (a, b) = t.split_once(',')?;
    Some((num_part(a.trim_end_matches(js::is_js_ws))?, num_part(b.trim_start_matches(js::is_js_ws))?))
}

/// Terjemahkan nama tempat menjadi titik yang bisa di-routing.
/// Urutan: MOTIS (kenal halte + moda) -> Photon -> Nominatim.
/// Terima juga "lat,lon" mentah dan stop ID MOTIS (indonesia..._...).
pub async fn resolve_place(text: &str) -> JsResult<Value> {
    let key = js::lower(js::trim(text));
    if let Some(p) = PLACE_CACHE.lock().unwrap().get(&key) {
        return Ok(p.clone());
    }
    let trimmed = js::trim(text);
    if let Some((la, lo)) = parse_lat_lon(trimmed) {
        let p = json!({"name": trimmed, "lat": js::num(la), "lon": js::num(lo), "type": "COORDS", "source": "motis"});
        PLACE_CACHE.lock().unwrap().insert(key, p.clone());
        return Ok(p);
    }
    for attempt in 0..3 {
        let hits = match attempt {
            0 => geocode_motis(text, 5).await,
            1 => geocode_photon(text, 5).await,
            _ => geocode_nominatim(text, 5).await,
        };
        if let Ok(hits) = hits {
            if let Some(first) = hits.into_iter().next() {
                PLACE_CACHE.lock().unwrap().insert(key, first.clone());
                return Ok(first);
            }
        }
    }
    Err(JsError::new(format!("Tempat tidak ditemukan: \"{text}\"")))
}

pub async fn geocode_candidates(text: &str, limit: usize) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for attempt in 0..3 {
        let hits = match attempt {
            0 => geocode_motis(text, limit).await,
            1 => geocode_photon(text, limit).await,
            _ => geocode_nominatim(text, limit).await,
        };
        if let Ok(hits) = hits {
            for p in hits {
                let k = format!("{},{}", js::to_fixed(lat(&p), 4), js::to_fixed(lon(&p), 4));
                if !seen.insert(k) {
                    continue;
                }
                out.push(p);
                if out.len() >= limit {
                    return out;
                }
            }
        }
        if !out.is_empty() {
            break; // sumber pertama yang kena sudah cukup
        }
    }
    out
}

// ---------- halte di sekitar (peta MOTIS) ----------

/// Semua halte dalam kotak area (min "lat,lon" sudut bawah-kanan,
/// max "lat,lon" sudut atas-kiri). Sumber: /api/v6/map/stops.
pub async fn map_stops(min: &str, max: &str) -> JsResult<Vec<Value>> {
    let url = format!(
        "{}/api/v6/map/stops?{}",
        *MOTIS_BASE,
        http::query(&[("min", min.into()), ("max", max.into())])
    );
    let d = get_json(&url, &motis_headers(), 30000).await?;
    let arr = if d.is_array() { Some(&d) } else { nn(get(Some(&d), "stops")) };
    Ok(js::arr(arr)
        .iter()
        .filter(|r| is_number(r.get("lat")) && is_number(r.get("lon")))
        .map(|r| {
            let mut o = Obj::new();
            put(&mut o, "name", r.get("name").cloned());
            o.insert("stopId".into(), nn(r.get("stopId")).cloned().unwrap_or(Value::Null));
            put(&mut o, "lat", r.get("lat").cloned());
            put(&mut o, "lon", r.get("lon").cloned());
            o.insert("modes".into(), nn(r.get("modes")).cloned().unwrap_or(json!([])));
            Value::Object(o)
        })
        .collect())
}

// ---------- routing ----------

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];

/// `new Date(v)` untuk string ISO (atau angka epoch ms).
fn parse_date(v: &Value) -> Option<DateTime<Utc>> {
    match v {
        Value::Null => Utc.timestamp_millis_opt(0).single(),
        Value::Bool(b) => Utc.timestamp_millis_opt(*b as i64).single(),
        Value::Number(n) => Utc.timestamp_millis_opt(js::value_f64(n) as i64).single(),
        Value::String(t) => {
            if let Ok(d) = DateTime::parse_from_rfc3339(t) {
                return Some(d.with_timezone(&Utc));
            }
            if let Ok(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
                return Some(d.and_hms_opt(0, 0, 0)?.and_utc());
            }
            // Tanpa offset: JS memakai zona waktu lokal proses.
            for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
                if let Ok(d) = NaiveDateTime::parse_from_str(t, f) {
                    return Local.from_local_datetime(&d).earliest().map(|d| d.with_timezone(&Utc));
                }
            }
            None
        }
        _ => None,
    }
}

/// `Intl.DateTimeFormat("id-ID", {timeZone: "Asia/Jakarta", day, month: "short", hour, minute})`,
/// mis. "08 Des, 07.05". Tanggal tidak valid dikembalikan apa adanya.
fn fmt_wib(v: Option<&Value>) -> Option<Value> {
    let Some(d) = v.and_then(parse_date) else {
        return v.cloned();
    };
    let wib = d.with_timezone(&FixedOffset::east_opt(7 * 3600).unwrap());
    use chrono::{Datelike, Timelike};
    Some(s(&format!(
        "{:02} {}, {:02}.{:02}",
        wib.day(),
        MONTHS[wib.month0() as usize],
        wib.hour(),
        wib.minute()
    )))
}

fn first_truthy(leg: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .map(|k| leg.get(*k))
        .find(|v| js::truthy(*v))
        .flatten()
        .cloned()
        .unwrap_or(Value::Null)
}

/// Jarak satu leg dalam meter: `distance` MOTIS (ada di leg WALK), atau
/// panjang `legGeometry` (haversine antartitik) bila tidak ada.
fn leg_distance_m(leg: &Value) -> Option<f64> {
    if let Some(d) = leg.get("distance").and_then(|v| v.as_f64()) {
        return Some(d);
    }
    let g = leg.get("legGeometry")?;
    let precision = g.get("precision").and_then(|p| p.as_u64()).unwrap_or(6) as u32;
    let line = crate::geo::decode_polyline(g.get("points")?.as_str()?, precision)?;
    if line.len() < 2 {
        return None;
    }
    Some(line.windows(2).map(|w| crate::geo::haversine_km(w[0].0, w[0].1, w[1].0, w[1].1) * 1000.0).sum())
}

fn summarize_itinerary(it: &Value) -> Value {
    let minutes = |v: Option<&Value>| js::num(js::round(nn(v).map(|x| js::to_number(Some(x))).unwrap_or(0.0) / 60.0));
    let mut walk_m = 0.0;
    let mut walk_s = 0.0;
    let legs: Vec<Value> = js::arr_or_empty(it.get("legs"))
        .iter()
        .map(|leg| {
            let dist = leg_distance_m(leg);
            if leg.get("mode").and_then(|m| m.as_str()) == Some("WALK") {
                walk_m += dist.unwrap_or(0.0);
                walk_s += js::to_number(leg.get("duration")).max(0.0);
            }
            let from = leg.get("from");
            let to = leg.get("to");
            let mut o = Obj::new();
            put(&mut o, "mode", leg.get("mode").cloned());
            o.insert("route".into(), first_truthy(leg, &["displayName", "routeShortName", "routeLongName"]));
            o.insert("agency".into(), first_truthy(leg, &["agencyName"]));
            o.insert("headsign".into(), first_truthy(leg, &["headsign"]));
            o.insert("from".into(), nn(get(from, "name")).cloned().unwrap_or(s("")));
            let dep = get(from, "departure");
            put(&mut o, "from_time", if js::truthy(dep) { fmt_wib(dep) } else { Some(Value::Null) });
            o.insert("to".into(), nn(get(to, "name")).cloned().unwrap_or(s("")));
            let arr = get(to, "arrival");
            put(&mut o, "to_time", if js::truthy(arr) { fmt_wib(arr) } else { Some(Value::Null) });
            o.insert("duration_min".into(), minutes(leg.get("duration")));
            if let Some(d) = dist {
                o.insert("jarak_m".into(), js::num(d.round()));
            }
            Value::Object(o)
        })
        .collect();
    let mut o = Obj::new();
    o.insert("duration_min".into(), minutes(it.get("duration")));
    o.insert("transfers".into(), nn(it.get("transfers")).cloned().unwrap_or(json!(0)));
    put(&mut o, "start", fmt_wib(it.get("startTime")));
    put(&mut o, "end", fmt_wib(it.get("endTime")));
    o.insert("jalan_m".into(), js::num(walk_m.round()));
    o.insert("jalan_mnt".into(), js::num((walk_s / 60.0).round()));
    o.insert("legs".into(), Value::Array(legs));
    Value::Object(o)
}

// ---------- ranking ----------

/// Beban jalan kaki: tiap 100 m dihitung 1 menit; tiap transit 10 menit.
fn skor(duration_min: f64, transfers: f64, jalan_m: f64) -> f64 {
    ((duration_min + 10.0 * transfers + jalan_m / 100.0) * 10.0).round() / 10.0
}

/// Tanda tangan rute: mode+rute+dari+ke tiap leg berurutan (jam tidak ikut).
fn signature(sum: &Value) -> String {
    js::arr_or_empty(sum.get("legs"))
        .iter()
        .map(|l| {
            ["mode", "route", "from", "to"]
                .iter()
                .map(|k| js::to_string(nn(l.get(*k))))
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect::<Vec<_>>()
        .join(" > ")
}

fn fmt_jarak(m: f64) -> String {
    if m >= 1000.0 {
        format!("{:.1} km", m / 1000.0).replace('.', ",")
    } else {
        format!("{} m", m.round() as i64)
    }
}

fn alasan(dur: f64, tr: f64, jalan_m: f64) -> String {
    let transit = if tr <= 0.0 { "tanpa transit".to_string() } else { format!("{} kali transit", tr as i64) };
    let jalan = if jalan_m <= 0.0 { "tanpa jalan kaki".to_string() } else { format!("jalan {}", fmt_jarak(jalan_m)) };
    format!("{} menit, {transit}, {jalan}", dur as i64)
}

pub(crate) struct Ranked {
    /// (indeks itinerary mentah MOTIS, ringkasan berlabel), urut menurut skor.
    pub order: Vec<(usize, Value)>,
    pub fastest: i64,
    pub fewest: i64,
}

/// Ringkas, buang duplikat (sama signature, jam beda; simpan yang paling awal
/// berangkat + `keberangkatan_lain`), lalu urutkan menurut skor rekomendasi.
/// Seri: transit lebih sedikit, jalan lebih pendek, durasi lebih singkat.
pub(crate) fn rank_itineraries(raw: &[Value]) -> Ranked {
    let start_ms = |i: usize| parse_date(raw[i].get("startTime").unwrap_or(&Value::Null)).map(|d| d.timestamp_millis());
    // grup per signature, urutan kemunculan pertama
    let mut groups: Vec<(String, Vec<(usize, Value)>)> = Vec::new();
    for (i, it) in raw.iter().enumerate() {
        let sum = summarize_itinerary(it);
        let sig = signature(&sum);
        match groups.iter_mut().find(|(g, _)| *g == sig) {
            Some((_, v)) => v.push((i, sum)),
            None => groups.push((sig, vec![(i, sum)])),
        }
    }
    let n = |v: &Value, k: &str| js::to_number(v.get(k));
    let mut kept: Vec<(usize, Value)> = groups
        .into_iter()
        .map(|(_, mut v)| {
            v.sort_by_key(|(i, _)| (start_ms(*i).unwrap_or(i64::MAX), *i));
            let lain: Vec<Value> = v.iter().skip(1).take(3).filter_map(|(_, s)| nn(s.get("start")).cloned()).collect();
            let (i, mut sum) = v.swap_remove(0);
            let sk = skor(n(&sum, "duration_min"), n(&sum, "transfers"), n(&sum, "jalan_m"));
            let o = sum.as_object_mut().unwrap();
            o.insert("skor".into(), js::num(sk));
            if !lain.is_empty() {
                o.insert("keberangkatan_lain".into(), Value::Array(lain));
            }
            (i, sum)
        })
        .collect();
    kept.sort_by(|(_, a), (_, b)| {
        let key = |v: &Value| [n(v, "skor"), n(v, "transfers"), n(v, "jalan_m"), n(v, "duration_min")];
        key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal)
    });
    // indeks tercepat & transit tersedikit pada urutan baru (seri: skor lebih baik = indeks lebih kecil)
    let mut fastest: i64 = -1;
    let mut fewest: i64 = -1;
    for (i, (_, v)) in kept.iter().enumerate() {
        if fastest < 0 || n(v, "duration_min") < n(&kept[fastest as usize].1, "duration_min") {
            fastest = i as i64;
        }
        if fewest < 0 || n(v, "transfers") < n(&kept[fewest as usize].1, "transfers") {
            fewest = i as i64;
        }
    }
    for (i, (_, v)) in kept.iter_mut().enumerate() {
        let i = i as i64;
        let label = if i == 0 {
            "paling praktis"
        } else if i == fastest {
            "tercepat"
        } else if i == fewest {
            "transit tersedikit"
        } else {
            "alternatif"
        };
        let txt = alasan(n(v, "duration_min"), n(v, "transfers"), n(v, "jalan_m"));
        let o = v.as_object_mut().unwrap();
        o.insert("label".into(), s(label));
        o.insert("alasan".into(), s(&txt));
    }
    Ranked { order: kept, fastest, fewest }
}

/// GeoJSON satu perjalanan untuk peta: satu LineString per segmen (geometri
/// `legGeometry` MOTIS, presisi bawaan 6). Segmen bus/kereta tanpa GTFS shapes
/// hanya berisi titik halte, jadi garisnya lurus antarhalte.
fn itinerary_geojson(it: &Value, from: &Value, to: &Value) -> Value {
    let r5 = |x: f64| (x * 1e5).round() / 1e5;
    let features: Vec<Value> = js::arr_or_empty(it.get("legs"))
        .iter()
        .filter_map(|leg| {
            let g = leg.get("legGeometry")?;
            let precision = g.get("precision").and_then(|p| p.as_u64()).unwrap_or(6) as u32;
            let line = crate::geo::decode_polyline(g.get("points")?.as_str()?, precision)?;
            if line.len() < 2 {
                return None;
            }
            let coords: Vec<Value> = line.iter().map(|(la, lo)| json!([r5(*lo), r5(*la)])).collect();
            let mut p = Obj::new();
            put(&mut p, "mode", leg.get("mode").cloned());
            let route = first_truthy(leg, &["displayName", "routeShortName", "routeLongName"]);
            if !route.is_null() {
                p.insert("rute".into(), route);
            }
            p.insert("dari".into(), nn(get(leg.get("from"), "name")).cloned().unwrap_or(s("")));
            p.insert("ke".into(), nn(get(leg.get("to"), "name")).cloned().unwrap_or(s("")));
            put(&mut p, "berangkat", fmt_wib(get(leg.get("from"), "departure")));
            put(&mut p, "tiba", fmt_wib(get(leg.get("to"), "arrival")));
            Some(json!({ "type": "Feature", "geometry": { "type": "LineString", "coordinates": coords }, "properties": p }))
        })
        .collect();
    let name = |v: &Value| nn(v.get("name")).or_else(|| nn(v.get("label"))).cloned().unwrap_or(Value::Null);
    json!({
        "type": "FeatureCollection",
        "properties": {
            "dari": name(from),
            "ke": name(to),
            "durasi_min": js::num(js::round(nn(it.get("duration")).map(|x| js::to_number(Some(x))).unwrap_or(0.0) / 60.0)),
            "transit": nn(it.get("transfers")).cloned().unwrap_or(json!(0)),
        },
        "features": features,
    })
}

pub struct TripOpts<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub time: Option<&'a str>,
    pub num_itineraries: f64,
    pub max_transfers: Option<f64>,
}

/// Stop ID hanya untuk hasil geocode bertipe STOP; tempat/alamat OSM (`node/…`, `way/…`)
/// dikirim sebagai koordinat karena MOTIS membalas 404 untuk ID OSM (BL6).
fn routing_point(p: &Value) -> String {
    match nn(p.get("stopId")).filter(|_| p.get("type").and_then(|t| t.as_str()) == Some("STOP")) {
        Some(id) => js::to_string(Some(id)),
        None => format!("{},{}", js::to_string(p.get("lat")), js::to_string(p.get("lon"))),
    }
}

pub async fn plan_trip(opts: TripOpts<'_>) -> JsResult<Value> {
    let (from, to) = tokio::try_join!(resolve_place(opts.from), resolve_place(opts.to))?;
    let mut params = vec![
        ("fromPlace", routing_point(&from)),
        ("toPlace", routing_point(&to)),
        ("numItineraries", js::num_to_string(opts.num_itineraries)),
        ("withFares", "true".to_string()),
    ];
    if let Some(t) = opts.time.filter(|t| !t.is_empty()) {
        params.push(("time", t.to_string()));
    }
    if let Some(m) = opts.max_transfers {
        params.push(("maxTransfers", js::num_to_string(m)));
    }
    let url = format!("{}/api/v6/plan?{}", *MOTIS_BASE, http::query(&params));
    let d = get_json(&url, &motis_headers(), 60000).await?;
    let raw = js::arr_or_empty(d.get("itineraries"));
    let ranked = rank_itineraries(raw);
    let itineraries: Vec<Value> = ranked
        .order
        .into_iter()
        .map(|(i, mut sum)| {
            let geo = itinerary_geojson(&raw[i], &from, &to);
            if !js::arr_or_empty(geo.get("features")).is_empty()
                && let Some(o) = sum.as_object_mut()
            {
                // untuk penanda [[rute:ID]] di chat Pantau Mudik (lihat rute.rs)
                o.insert("rute_id".into(), s(&crate::rute::save(geo)));
            }
            sum
        })
        .collect();
    // Catatan & indeks di depan: webhook memotong hasil tool di 8000 karakter,
    // jadi yang di belakang `itineraries` bisa tidak terbaca LLM.
    Ok(json!({
        "rekomendasi": if itineraries.is_empty() { -1 } else { 0 },
        "fastest": ranked.fastest,
        "fewest_transfers": ranked.fewest,
        "ranking_note": "Itineraries sudah diurutkan menurut skor = durasi_min + 10 x transit + jalan_m/100 (kecil = lebih praktis). Indeks 0 = rekomendasi (label 'paling praktis'). Pakai field label dan alasan apa adanya; jangan menyebut 'tercepat' kecuali label berkata begitu. Jarak jalan kaki ada di jalan_m (meter), jangan menaksir. Rute sama di jam lain ada di keberangkatan_lain.",
        "fares_note": "Tarif belum tersedia (data GTFS di MOTIS belum berisi tarif). JANGAN menulis baris tarif/harga sama sekali, termasuk 'Rp —' atau 'tarif: -'.",
        "from": from,
        "to": to,
        "itineraries": itineraries,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encoder polyline (kebalikan geo::decode_polyline) untuk fixture.
    fn enc(points: &[(f64, f64)], precision: u32) -> String {
        let scale = 10f64.powi(precision as i32);
        let (mut plat, mut plon, mut out) = (0i64, 0i64, String::new());
        for &(la, lo) in points {
            let (ila, ilo) = ((la * scale).round() as i64, (lo * scale).round() as i64);
            for d in [ila - plat, ilo - plon] {
                let mut v = if d < 0 { !(d << 1) } else { d << 1 } as u64;
                while v >= 0x20 {
                    out.push((((v & 0x1f) | 0x20) as u8 + 63) as char);
                    v >>= 5;
                }
                out.push((v as u8 + 63) as char);
            }
            plat = ila;
            plon = ilo;
        }
        out
    }

    fn walk(from: &str, to: &str, min: i64, m: f64) -> Value {
        json!({ "mode": "WALK", "duration": min * 60, "distance": m,
                "from": { "name": from }, "to": { "name": to } })
    }
    fn bus(route: &str, from: &str, to: &str, min: i64) -> Value {
        json!({ "mode": "BUS", "displayName": route, "duration": min * 60,
                "from": { "name": from }, "to": { "name": to },
                "legGeometry": { "points": enc(&[(-6.2433, 106.8017), (-6.2000, 106.8100)], 6), "precision": 6 } })
    }
    fn it(start: &str, dur: i64, transfers: i64, legs: Vec<Value>) -> Value {
        json!({ "startTime": format!("2026-12-29T{start}:00Z"), "duration": dur * 60,
                "transfers": transfers, "legs": legs })
    }

    /// Kasus Blok M -> Monas (29 Des 2026): urutan mentah MOTIS menaruh rute
    /// 6H + jalan 1,8 km di depan; koridor 1 langsung muncul 4x (jam beda).
    fn blok_m_monas() -> Vec<Value> {
        let k1 = |t| it(t, 44, 0, vec![walk("Blok M", "Blok M", 2, 120.0), bus("1", "Blok M", "Monumen Nasional", 42)]);
        vec![
            it("08:40", 56, 0, vec![
                walk("Blok M", "Halte 6H", 11, 800.0),
                bus("6H", "Halte 6H", "Halte Dekat Monas", 33),
                walk("Halte Dekat Monas", "Monas", 12, 1000.0),
            ]),
            k1("08:42"),
            it("08:43", 38, 3, vec![
                bus("6M", "Blok M Jalur 2", "Asean", 3),
                walk("Asean", "ASEAN", 4, 250.0),
                bus("HI - LB", "ASEAN", "Bundaran HI", 16),
                walk("Bundaran HI", "Kedutaan Besar Jepang", 2, 85.0),
                bus("1P", "Kedutaan Besar Jepang", "MH Thamrin 2", 2),
                walk("MH Thamrin 2", "MH Thamrin", 2, 22.0),
                bus("1", "MH Thamrin", "Monumen Nasional", 6),
            ]),
            k1("08:45"),
            k1("08:48"),
            k1("08:54"),
            k1("08:58"),
        ]
    }

    #[test]
    fn koridor_1_menang_dan_duplikat_dibuang() {
        let r = rank_itineraries(&blok_m_monas());
        let v: Vec<&Value> = r.order.iter().map(|(_, v)| v).collect();
        assert_eq!(v.len(), 3, "4 duplikat koridor 1 harus jadi satu");
        // indeks 0 = koridor 1, keberangkatan paling awal (raw idx 1)
        assert_eq!(r.order[0].0, 1);
        assert_eq!(v[0]["legs"][1]["route"], "1");
        assert_eq!(v[0]["transfers"], 0);
        assert_eq!(v[0]["jalan_m"], json!(120));
        assert_eq!(v[0]["skor"], json!(45.2));
        assert_eq!(v[0]["label"], "paling praktis");
        assert_eq!(v[0]["alasan"], "44 menit, tanpa transit, jalan 120 m");
        // jam lain maks 3, urut naik
        let lain: Vec<&str> = v[0]["keberangkatan_lain"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        assert_eq!(lain, vec!["29 Des, 15.45", "29 Des, 15.48", "29 Des, 15.54"]);
        // 56/0/jalan 1,8 km: 56 + 18 = 74; 38/3: 38 + 30 + 3,57 = 71,6
        assert_eq!(v[1]["duration_min"], json!(38));
        assert_eq!(v[1]["skor"], json!(71.6));
        assert_eq!(v[1]["label"], "tercepat");
        assert_eq!(v[2]["jalan_m"], json!(1800));
        assert_eq!(v[2]["skor"], json!(74));
        assert_eq!(v[2]["label"], "alternatif");
        assert_eq!(v[2]["alasan"], "56 menit, tanpa transit, jalan 1,8 km");
        assert!(v[2].get("keberangkatan_lain").is_none());
        assert_eq!((r.fastest, r.fewest), (1, 0));
        // tidak ada signature ganda
        let sigs: HashSet<String> = v.iter().map(|x| signature(x)).collect();
        assert_eq!(sigs.len(), v.len());
    }

    #[test]
    fn seri_skor_transit_lalu_jalan_lalu_durasi() {
        // A: 40 + 10*1 + 0 = 50 ; B: 50 + 0 + 0 = 50 -> B menang (transit lebih sedikit)
        // C: 45 + 0 + 500/100 = 50 -> setelah B (jalan lebih panjang), sebelum A
        let raw = vec![
            it("08:00", 40, 1, vec![bus("X", "a", "b", 20), bus("Y", "b", "c", 20)]),
            it("08:01", 50, 0, vec![bus("Z", "a", "c", 50)]),
            it("08:02", 45, 0, vec![walk("a", "a2", 5, 500.0), bus("W", "a2", "c", 40)]),
        ];
        let r = rank_itineraries(&raw);
        let idx: Vec<usize> = r.order.iter().map(|(i, _)| *i).collect();
        assert_eq!(idx, vec![1, 2, 0]);
        assert_eq!(r.order[2].1["label"], "tercepat");
        assert_eq!(r.fewest, 0);
    }

    #[test]
    fn jarak_dari_geometri_bila_tanpa_distance() {
        let raw = vec![it("08:00", 10, 0, vec![bus("1", "a", "b", 10)])];
        let r = rank_itineraries(&raw);
        let d = js::to_number(r.order[0].1["legs"][0].get("jarak_m"));
        let expect = crate::geo::haversine_km(-6.2433, 106.8017, -6.2000, 106.8100) * 1000.0;
        assert!((d - expect.round()).abs() < 1.0, "{d} vs {expect}");
        assert_eq!(r.order[0].1["jalan_m"], json!(0));
        assert_eq!(r.order[0].1["alasan"], "10 menit, tanpa transit, tanpa jalan kaki");
    }

    #[test]
    fn kosong() {
        let r = rank_itineraries(&[]);
        assert!(r.order.is_empty());
        assert_eq!((r.fastest, r.fewest), (-1, -1));
    }
}
