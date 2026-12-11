//! Klien data NUSANTARA.
//!
//! Kapal/pesawat/pelabuhan/bandara diambil dari backend NUSANTARA
//! (proxy/proxy.py di repo io-ninja/nusantara) — default di mesin yang sama:
//! http://127.0.0.1:8094. Saat jalan di luar VPS, isi env NUSANTARA_API_BASE
//! (mis. https://nusantara.i-o.my.id).
//!
//! Kereta tidak ada di backend (datanya ter-embed di frontend), jadi server ini
//! memuat indeks ringkasnya sendiri dari data/trains-index.json (3.700 kereta
//! GAPEKA: kode, nama, relasi, jam berangkat/tiba, jumlah pemberhentian).

use crate::data::load_json;
use crate::http;
use crate::js::{self, JsError, JsResult};
use once_cell::sync::{Lazy, OnceCell};
use serde_json::Value;

pub static API_BASE: Lazy<String> =
    Lazy::new(|| std::env::var("NUSANTARA_API_BASE").unwrap_or_else(|_| "http://127.0.0.1:8094".into()));

pub async fn get_json(pathname: &str) -> JsResult<Value> {
    let url = format!("{}{}", *API_BASE, pathname);
    http::get_json(&url, &[("user-agent", "nusantara-mcp/1.0".into())], 30000, |st| {
        format!("backend {st} untuk {pathname}")
    })
    .await
}

/// S, W, N, E
pub type Bbox = [f64; 4];

pub fn parse_bbox(s: &str) -> JsResult<Bbox> {
    let parts: Vec<f64> = s.split(',').map(js::str_to_number).collect();
    if parts.len() != 4 || parts.iter().any(|n| n.is_nan()) {
        return Err(JsError::new("bbox harus format \"S,W,N,E\", contoh \"-11,95,6,141\""));
    }
    Ok([parts[0], parts[1], parts[2], parts[3]])
}

pub fn bbox_str(b: &Bbox) -> String {
    b.iter().map(|n| js::num_to_string(*n)).collect::<Vec<_>>().join(",")
}

pub async fn get_ships(bbox: &Bbox, zoom: f64) -> JsResult<Value> {
    get_json(&format!("/api/ships?bbox={}&z={}", bbox_str(bbox), js::num_to_string(zoom))).await
}

pub async fn get_planes(bbox: &Bbox) -> JsResult<Value> {
    get_json(&format!("/api/planes?bbox={}", bbox_str(bbox))).await
}

pub async fn get_ports() -> JsResult<Value> {
    get_json("/api/ports").await
}

pub async fn get_airports() -> JsResult<Value> {
    get_json("/api/airports").await
}

pub async fn get_health() -> JsResult<Value> {
    get_json("/health").await
}

// ---------- kereta (indeks lokal) ----------

static TRAINS: OnceCell<Vec<Value>> = OnceCell::new();

pub fn load_trains() -> JsResult<&'static [Value]> {
    TRAINS
        .get_or_try_init(|| {
            load_json("trains-index.json")
                .and_then(|raw| raw.get("trains").and_then(|t| t.as_array()).cloned())
                .ok_or_else(|| JsError::new("data/trains-index.json tidak ditemukan"))
        })
        .map(|v| v.as_slice())
}

fn lower_field(t: &Value, k: &str) -> String {
    js::lower_v(t.get(k))
}

pub fn search_trains(query: &str, ty: Option<&str>, limit: f64) -> JsResult<Vec<Value>> {
    let q = js::lower(js::trim(query));
    let all = load_trains()?;
    let max = limit.min(50.0).max(1.0) as usize;
    let hits = all.iter().filter(|t| {
        if let Some(ty) = ty.filter(|s| !s.is_empty()) {
            if t.get("type").and_then(|v| v.as_str()) != Some(ty) {
                return false;
            }
        }
        if q.is_empty() {
            return true;
        }
        let keys = ["code", "name", "relation", "from", "to", "from_code", "to_code"];
        js::lower(&js::join(&keys.map(|k| t.get(k)), " ")).contains(&q)
    });
    Ok(hits.take(max).cloned().collect())
}

pub fn get_train(code: &str) -> JsResult<Option<Value>> {
    let c = js::lower(js::trim(code));
    let all = load_trains()?;
    Ok(all
        .iter()
        .find(|t| lower_field(t, "code") == c)
        .or_else(|| all.iter().find(|t| lower_field(t, "code").starts_with(&c)))
        .cloned())
}
