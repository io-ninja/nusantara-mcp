//! Data module Nusantara Command Center (djitm-platform) yang belum ada di
//! backend NUSANTARA: berita, cuaca, Geoportal, status sumber data, On Call
//! versi tamu, dan panduan fitur/metrik. Hanya GET ke endpoint publik
//! `${NUSANTARA_CC_BASE}/api/*`; tanpa kredensial, jadi On Call yang diterima
//! adalah snapshot tamu yang sudah disaring server (tanpa nomor HP).
//!
//! Env: NUSANTARA_CC_BASE (default https://djitm-platform.nginovasi.id/nusantara).

use crate::http;
use crate::js::{self, get, nn, put, s, JsResult, Obj};
use crate::nusantara::{bbox_str, Bbox};
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub static CC_BASE: Lazy<String> = Lazy::new(|| {
    std::env::var("NUSANTARA_CC_BASE")
        .unwrap_or_else(|_| "https://djitm-platform.nginovasi.id/nusantara".into())
        .trim_end_matches('/')
        .to_string()
});

static CACHE: Lazy<Mutex<HashMap<String, (Instant, Value)>>> = Lazy::new(|| Mutex::new(HashMap::new()));

const MIN: u64 = 60;

async fn cc_get(pathname: &str, ttl_secs: u64) -> JsResult<Value> {
    if let Some((at, data)) = CACHE.lock().unwrap().get(pathname) {
        if at.elapsed() < Duration::from_secs(ttl_secs) {
            return Ok(data.clone());
        }
    }
    let url = format!("{}{}", *CC_BASE, pathname);
    let headers = [
        ("user-agent", "nusantara-mcp/1.7".to_string()),
        ("x-requested-with", "XMLHttpRequest".to_string()),
    ];
    let mut data = http::get_json(&url, &headers, 30000, |st| format!("command center {st} untuk {pathname}")).await?;
    if let Some(o) = data.as_object_mut() {
        o.shift_remove("csrf"); // token sesi tamu milik nmcp, tidak berguna bagi agent
    }
    let mut cache = CACHE.lock().unwrap();
    if cache.len() > 300 {
        cache.clear();
    }
    cache.insert(pathname.to_string(), (Instant::now(), data.clone()));
    Ok(data)
}

/// `(arr ?? []).includes(x)` — array: kesamaan ketat; string: substring.
fn includes(v: Option<&Value>, x: &str) -> bool {
    match nn(v) {
        Some(Value::Array(a)) => a.iter().any(|e| e.as_str() == Some(x)),
        Some(Value::String(s)) => s.contains(x),
        _ => false,
    }
}

pub async fn cc_news(kategori: Option<&str>, q: Option<&str>, limit: Option<f64>) -> JsResult<Value> {
    let d = cc_get("/api/berita", 5 * MIN).await?;
    let q = q.map(|q| js::trim(&js::lower(q)).to_string()).filter(|q| !q.is_empty());
    let kategori = kategori.filter(|k| !k.is_empty());
    let items: Vec<&Value> = js::arr_or_empty(d.get("items"))
        .iter()
        .filter(|it| {
            kategori.is_none_or(|k| includes(it.get("kategori"), k))
                && q.as_ref().is_none_or(|q| {
                    js::lower(&format!("{} {}", js::to_string(it.get("judul")), js::to_string(it.get("ringkas"))))
                        .contains(q.as_str())
                })
        })
        .collect();
    let limit = limit.unwrap_or(10.0) as usize;
    let berita: Vec<Value> = items
        .iter()
        .take(limit)
        .map(|it| {
            let mut o = Obj::new();
            for (k, src) in [
                ("judul", "judul"),
                ("sumber", "sumberLabel"),
                ("terbit", "terbit"),
                ("kategori", "kategori"),
                ("ringkas", "ringkas"),
                ("link", "link"),
            ] {
                put(&mut o, k, it.get(src).cloned());
            }
            Value::Object(o)
        })
        .collect();
    let mut o = Obj::new();
    put(&mut o, "generated_at", d.get("generated_at").cloned());
    if kategori.is_none() && q.is_none() {
        put(&mut o, "kategori_tersedia", d.get("kategori").cloned());
    }
    o.insert("total_cocok".into(), json!(items.len()));
    o.insert("berita".into(), Value::Array(berita));
    put(&mut o, "feed_gagal", d.get("gagal").cloned());
    Ok(Value::Object(o))
}

/// WMO weather code → label (Open-Meteo)
fn wmo(code: &str) -> Option<&'static str> {
    Some(match code {
        "0" => "cerah",
        "1" => "cerah berawan",
        "2" => "berawan sebagian",
        "3" => "mendung",
        "45" => "kabut",
        "48" => "kabut beku",
        "51" => "gerimis ringan",
        "53" => "gerimis",
        "55" => "gerimis lebat",
        "61" => "hujan ringan",
        "63" => "hujan sedang",
        "65" => "hujan lebat",
        "80" => "hujan lokal ringan",
        "81" => "hujan lokal sedang",
        "82" => "hujan lokal lebat",
        "95" => "badai petir",
        "96" => "badai petir + es",
        "99" => "badai petir + es lebat",
        _ => return None,
    })
}

pub async fn cc_weather(lat: f64, lon: f64) -> JsResult<Value> {
    let r = |n: f64| js::num_to_string(js::round(n * 100.0) / 100.0); // 0,01° ≈ 1 km: berbagi cache
    let d = cc_get(&format!("/api/weather?lat={}&lon={}", r(lat), r(lon)), 10 * MIN).await?;
    let c = nn(d.get("current")).cloned().unwrap_or(json!({}));
    let code = c.get("weather_code");
    let code_s = js::to_string(code);
    let kondisi = match wmo(&code_s) {
        Some(l) => l.to_string(),
        None => format!("kode {code_s}"),
    };
    let mut o = Obj::new();
    for (k, src) in [("lat", "lat"), ("lon", "lon"), ("waktu", "time"), ("zona", "timezone")] {
        put(&mut o, k, d.get(src).cloned());
    }
    o.insert("kondisi".into(), s(&kondisi));
    for (k, src) in [
        ("suhu_c", "temperature_2m"),
        ("kelembapan_persen", "relative_humidity_2m"),
        ("hujan_mm", "precipitation"),
        ("angin_kmh", "wind_speed_10m"),
    ] {
        put(&mut o, k, c.get(src).cloned());
    }
    let source = nn(d.get("source")).map(|v| js::to_string(Some(v))).unwrap_or("Open-Meteo".into());
    o.insert("sumber".into(), s(&format!("{source} (model cuaca, bukan peringatan resmi BMKG)")));
    Ok(Value::Object(o))
}

pub async fn cc_geoportal_layers() -> JsResult<Value> {
    let d = cc_get("/api/geoportal", 10 * MIN).await?;
    let layers: Vec<Value> = js::arr_or_empty(d.get("layers"))
        .iter()
        .map(|l| {
            let mut o = Obj::new();
            for (k, src) in [("id", "id"), ("nama", "name"), ("geometri", "geometry"), ("jumlah_fitur", "count")] {
                put(&mut o, k, l.get(src).cloned());
            }
            Value::Object(o)
        })
        .collect();
    Ok(json!({ "layers": layers }))
}

pub async fn cc_geoportal_features(layer: &str, bbox: &Bbox, limit: f64) -> JsResult<Value> {
    let cat_v = cc_geoportal_layers().await?;
    let cat = js::arr(cat_v.get("layers"));
    let want = js::lower(layer);
    let l = cat
        .iter()
        .find(|x| x.get("id").and_then(|v| v.as_str()) == Some(layer))
        .or_else(|| cat.iter().find(|x| js::lower_v(x.get("nama")).contains(&want)));
    let Some(l) = l else {
        let names: Vec<Value> = cat.iter().map(|x| x.get("nama").cloned().unwrap_or(js::undefined_marker())).collect();
        return Ok(json!({ "error": format!("Layer \"{layer}\" tidak ada"), "layers": names }));
    };
    let path = format!("/api/geoportal/{}?bbox={}&z=10", js::to_string(l.get("id")), bbox_str(bbox));
    let d = cc_get(&path, 10 * MIN).await?;
    let feats = js::arr_or_empty(d.get("features"));
    let fitur: Vec<Value> = feats
        .iter()
        .take(limit as usize)
        .map(|f| {
            let g = get(Some(f), "geometry");
            let p = (get(g, "type").and_then(|t| t.as_str()) == Some("Point"))
                .then(|| get(g, "coordinates"))
                .flatten();
            let mut props = Obj::new();
            if let Some(src) = nn(f.get("properties")).and_then(|v| v.as_object()) {
                for k in js::keys(src) {
                    let v = &src[k.as_str()];
                    let skip = matches!(v, Value::Null) || v.as_str() == Some("-") || v.as_str() == Some("");
                    if !skip {
                        props.insert(k.clone(), v.clone());
                    }
                }
            }
            if js::truthy(p) {
                js::set_or_remove(&mut props, "lat", js::idx(p, 1).cloned());
                js::set_or_remove(&mut props, "lon", js::idx(p, 0).cloned());
                // key baru yang bernilai undefined tetap tidak dicetak
            }
            Value::Object(props)
        })
        .collect();
    let mut o = Obj::new();
    put(&mut o, "layer", l.get("nama").cloned());
    put(&mut o, "geometri", l.get("geometri").cloned());
    o.insert("jumlah_dalam_bbox".into(), json!(feats.len()));
    o.insert("terpotong".into(), json!(js::truthy(d.get("truncated"))));
    o.insert("fitur".into(), Value::Array(fitur));
    Ok(Value::Object(o))
}

pub async fn cc_data_sources(q: Option<&str>) -> JsResult<Value> {
    let d = cc_get("/api/sources", 10 * MIN).await?;
    let want = q.map(|q| js::trim(&js::lower(q)).to_string()).filter(|w| !w.is_empty());
    let sumber: Vec<Value> = js::arr_or_empty(d.get("sources"))
        .iter()
        .filter(|x| {
            want.as_ref().is_none_or(|w| {
                js::lower(&format!("{} {}", js::to_string(x.get("id")), js::to_string(x.get("label")))).contains(w.as_str())
            })
        })
        .map(|x| {
            let mut o = Obj::new();
            for (k, src) in [
                ("id", "id"),
                ("label", "label"),
                ("poll_detik", "poll"),
                ("cache_detik", "ttl"),
                ("url", "url"),
                ("sukses_terakhir", "last_success"),
            ] {
                put(&mut o, k, x.get(src).cloned());
            }
            Value::Object(o)
        })
        .collect();
    let mut o = Obj::new();
    o.insert("sumber".into(), Value::Array(sumber));
    if want.is_none() {
        put(&mut o, "referensi", d.get("references").cloned());
    }
    Ok(Value::Object(o))
}

pub async fn cc_oncall() -> JsResult<Value> {
    let d = cc_get("/api/oncall", 2 * MIN).await?;
    let n = |k: &str| d.get(k).and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let first30 = |k: &str| Value::Array(js::arr_or_empty(d.get(k)).iter().take(30).cloned().collect());
    let mut o = Obj::new();
    o.insert(
        "catatan".into(),
        s("Snapshot publik (tamu). Detail kontak dan data per akun hanya untuk pengguna yang login di Command Center."),
    );
    o.insert(
        "jumlah".into(),
        json!({
            "titik": n("points"),
            "entri": n("entries"),
            "permintaan": n("requests"),
            "armada": n("carriers"),
            "minat": n("interests"),
        }),
    );
    o.insert("titik".into(), first30("points"));
    o.insert("permintaan".into(), first30("requests"));
    o.insert("armada".into(), first30("carriers"));
    put(&mut o, "pilihan", d.get("lists").cloned());
    Ok(Value::Object(o))
}

pub async fn cc_guide(topik: Option<&str>) -> JsResult<Value> {
    let d = cc_get("/api/panduan", 10 * MIN).await?;
    let Some(topik) = topik.filter(|t| !t.is_empty()) else {
        return Ok(d);
    };
    let empty = Obj::new();
    let top = d.as_object().unwrap_or(&empty);
    let fitur = nn(d.get("fitur")).and_then(|f| f.as_object()).unwrap_or(&empty);
    let key = js::keys(top)
        .into_iter()
        .find(|k| k.as_str() == topik)
        .or_else(|| js::keys(fitur).into_iter().find(|k| k.as_str() == topik));
    let Some(key) = key else {
        let all: Vec<&String> = js::keys(top).into_iter().chain(js::keys(fitur)).collect();
        return Ok(json!({ "error": format!("Topik \"{topik}\" tidak ada"), "topik": all }));
    };
    let val = top.get(key.as_str()).or_else(|| fitur.get(key.as_str())).cloned();
    let mut o = Obj::new();
    put(&mut o, key, val);
    Ok(Value::Object(o))
}
