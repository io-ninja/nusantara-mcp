//! Data komoditas — titik, katalog dataset, dan poligon ArcGIS live.
//!
//! Sumber data (sama seperti aplikasi KOMODITAS / NUSANTARA):
//!   - Titik pasar + harga: WFP Food Prices via HDX (223 pasar; harga per
//!     komoditas + tanggal; terakhir 2026-11-15). Kunci komoditas: beras,
//!     telur, gula, minyak, baput (bawang putih), bamer (bawang merah),
//!     cabai, rawit. Harga SELALU dikembalikan bersama tanggalnya.
//!   - Titik mineral logam (2.509) + pelabuhan perikanan (538): BIG Satu Peta.
//!   - Katalog 79 dataset: hasil riset dataset komoditas (datasets.csv).
//!   - Poligon (sawit, PITTI, IUP, budidaya, sawah): query LIVE ke ArcGIS
//!     REST per bbox — pola yang sama dipakai frontend KOMODITAS.

use crate::data::load_json;
use crate::geo::haversine_km;
use crate::http;
use crate::js::{self, get, idx, nn, s, JsError, JsResult, Obj};
use crate::motis;
use futures_util::future::join_all;
use once_cell::sync::OnceCell;
use serde_json::{json, Value};

static POINTS: OnceCell<Value> = OnceCell::new();
static DATASETS: OnceCell<Value> = OnceCell::new();
static LAYERS: OnceCell<Value> = OnceCell::new();

fn load(cell: &'static OnceCell<Value>, rel: &str) -> JsResult<&'static Value> {
    cell.get_or_try_init(|| load_json(rel).ok_or_else(|| JsError::new(format!("data/{rel} tidak ditemukan"))))
}

fn points(key: &str) -> JsResult<&'static [Value]> {
    Ok(js::arr(load(&POINTS, "commodity-points.json")?.get(key)))
}
fn datasets() -> JsResult<&'static [Value]> {
    Ok(js::arr(load(&DATASETS, "datasets.json")?.get("datasets")))
}
fn layers() -> JsResult<&'static [Value]> {
    Ok(js::arr(load(&LAYERS, "poly-layers.json")?.get("layers")))
}

fn clamp_limit(limit: f64, max: f64) -> usize {
    limit.min(max).max(1.0) as usize
}

fn str_at(row: &Value, i: usize) -> String {
    js::to_string(idx(Some(row), i))
}

fn num_at(row: &Value, i: usize) -> f64 {
    js::to_number(idx(Some(row), i))
}

fn round1(d: f64) -> f64 {
    js::round(d * 10.0) / 10.0
}

pub fn normalize_commodity(q: Option<&str>) -> Option<String> {
    let q = q.filter(|q| !q.is_empty())?;
    let key = js::lower(js::trim(q));
    let alias = match key.as_str() {
        "bawang putih" => "baput",
        "bawang merah" => "bamer",
        "cabai merah" => "cabai",
        "cabai rawit" => "rawit",
        "minyak goreng" => "minyak",
        "gula pasir" => "gula",
        "telur ayam" => "telur",
        _ => return Some(key),
    };
    Some(alias.to_string())
}

// ---------- pasar & harga ----------

pub struct FoodOpts<'a> {
    pub query: Option<&'a str>,
    pub commodity: Option<&'a str>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius_km: Option<f64>,
    pub limit: f64,
}

pub fn search_food_prices(o: &FoodOpts) -> JsResult<Vec<Value>> {
    let comm = normalize_commodity(o.commodity);
    let q = js::lower(js::trim(o.query.unwrap_or("")));
    let limit = clamp_limit(o.limit, 50.0);
    let mut out: Vec<(f64, Value)> = Vec::new();
    for m in points("pasar")? {
        let name = idx(Some(m), 0);
        let (lat, lon) = (num_at(m, 1), num_at(m, 2));
        let (province, regency) = (idx(Some(m), 3), idx(Some(m), 4));
        let prices = idx(Some(m), 5);
        if !q.is_empty() && !js::lower(&js::join(&[name, province, regency], " ")).contains(&q) {
            continue;
        }
        if let Some(c) = comm.as_ref().filter(|c| !c.is_empty()) {
            if !prices.and_then(|p| p.as_object()).is_some_and(|p| p.contains_key(c)) {
                continue;
            }
        }
        let mut price_obj = Obj::new();
        if let Some(p) = nn(prices).and_then(|p| p.as_object()) {
            for k in js::keys(p) {
                let v = p.get(k.as_str());
                let mut e = Obj::new();
                js::put(&mut e, "price_rp", idx(v, 0).cloned());
                js::put(&mut e, "date", idx(v, 1).cloned());
                price_obj.insert(k.clone(), Value::Object(e));
            }
        }
        let mut entry = Obj::new();
        js::put(&mut entry, "name", name.cloned());
        js::put(&mut entry, "province", province.cloned());
        js::put(&mut entry, "regency", regency.cloned());
        js::put(&mut entry, "lat", idx(Some(m), 1).cloned());
        js::put(&mut entry, "lon", idx(Some(m), 2).cloned());
        entry.insert("prices".into(), Value::Object(price_obj));
        let mut dist = 0.0;
        if let (Some(la), Some(lo)) = (o.lat, o.lon) {
            dist = round1(haversine_km(la, lo, lat, lon));
            // distance_km disisipkan setelah prices, seperti di TS
            entry.insert("distance_km".into(), js::num(dist));
            if o.radius_km.is_some_and(|r| dist > r) {
                continue;
            }
        }
        out.push((dist, Value::Object(entry)));
    }
    if o.lat.is_some() && o.lon.is_some() {
        out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
    Ok(out.into_iter().take(limit).map(|(_, v)| v).collect())
}

// ---------- mineral ----------

fn mineral_obj(m: &Value, dist: Option<f64>) -> Value {
    let mut o = Obj::new();
    for (k, i) in [("type", 2), ("location", 3), ("category", 4), ("lat", 0), ("lon", 1)] {
        js::put(&mut o, k, idx(Some(m), i).cloned());
    }
    if let Some(d) = dist {
        o.insert("distance_km".into(), js::num(d));
    }
    Value::Object(o)
}

pub fn search_minerals(query: Option<&str>, ty: Option<&str>, limit: f64) -> JsResult<Vec<Value>> {
    let q = js::lower(js::trim(query.unwrap_or("")));
    let t = js::lower(js::trim(ty.unwrap_or("")));
    let limit = clamp_limit(limit, 50.0);
    let mut out = Vec::new();
    for m in points("mineral")? {
        if !t.is_empty() && js::lower(&str_at(m, 2)) != t {
            continue;
        }
        let hay = js::join(&[idx(Some(m), 2), idx(Some(m), 3), idx(Some(m), 4)], " ");
        if !q.is_empty() && !js::lower(&hay).contains(&q) {
            continue;
        }
        out.push(mineral_obj(m, None));
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

// ---------- pelabuhan perikanan ----------

fn port_obj(p: &Value, dist: Option<f64>) -> Value {
    let mut o = Obj::new();
    for (k, i) in [("name", 2), ("type", 3), ("status", 4), ("operator", 5), ("lat", 0), ("lon", 1)] {
        js::put(&mut o, k, idx(Some(p), i).cloned());
    }
    if let Some(d) = dist {
        o.insert("distance_km".into(), js::num(d));
    }
    Value::Object(o)
}

pub fn search_fishing_ports(query: Option<&str>, status: Option<&str>, limit: f64) -> JsResult<Vec<Value>> {
    let q = js::lower(js::trim(query.unwrap_or("")));
    let st = js::lower(js::trim(status.unwrap_or("")));
    let limit = clamp_limit(limit, 50.0);
    let mut out = Vec::new();
    for p in points("pelabuhan")? {
        if !st.is_empty() && js::lower(&str_at(p, 4)) != st {
            continue;
        }
        let hay = js::join(&[idx(Some(p), 2), idx(Some(p), 3), idx(Some(p), 5)], " ");
        if !q.is_empty() && !js::lower(&hay).contains(&q) {
            continue;
        }
        out.push(port_obj(p, None));
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

// ---------- katalog dataset ----------

pub fn search_datasets(
    query: Option<&str>,
    commodity: Option<&str>,
    has_coordinates: Option<bool>,
    limit: f64,
) -> JsResult<Vec<Value>> {
    let q = js::lower(js::trim(query.unwrap_or("")));
    let c = js::lower(js::trim(commodity.unwrap_or("")));
    let limit = clamp_limit(limit, 50.0);
    let mut out = Vec::new();
    for d in datasets()? {
        if let Some(want) = has_coordinates {
            let has = js::lower_v(d.get("has_coordinates")).starts_with('y');
            if has != want {
                continue;
            }
        }
        let comm_cat = format!("{} {}", js::to_string(d.get("commodity")), js::to_string(d.get("category")));
        if !c.is_empty() && !js::lower(&comm_cat).contains(&c) {
            continue;
        }
        let keys = ["name", "commodity", "category", "source", "coverage"];
        if !q.is_empty() && !js::lower(&js::join(&keys.map(|k| d.get(k)), " ")).contains(&q) {
            continue;
        }
        out.push(d.clone());
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

// ---------- titik terdekat (berdasarkan jarak, bukan nama) ----------

fn near(
    rows: &[Value],
    lat: f64,
    lon: f64,
    radius_km: f64,
    limit: f64,
    build: fn(&Value, Option<f64>) -> Value,
) -> Vec<(f64, Value)> {
    let limit = clamp_limit(limit, 50.0);
    let mut out: Vec<(f64, Value)> = rows
        .iter()
        .filter_map(|m| {
            let d = haversine_km(lat, lon, num_at(m, 0), num_at(m, 1));
            (d <= radius_km).then(|| {
                let r = round1(d);
                (r, build(m, Some(r)))
            })
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(limit);
    out
}

// ---------- ringkasan komoditas satu tempat ----------

pub async fn commodity_summary(place: &str, radius_km: f64) -> JsResult<Value> {
    let radius = radius_km.min(100.0).max(1.0);
    let p = motis::resolve_place(place).await?;
    let (plat, plon) = (motis::lat(&p), motis::lon(&p));
    let d_lat = radius / 111.0;
    let d_lon = radius / (111.0 * libm::cos(plat * std::f64::consts::PI / 180.0));
    let bbox = format!(
        "{},{},{},{}",
        js::to_fixed(plat - d_lat, 4),
        js::to_fixed(plon - d_lon, 4),
        js::to_fixed(plat + d_lat, 4),
        js::to_fixed(plon + d_lon, 4)
    );

    // Poligon: semua layer paralel; satu layer gagal tidak menggagalkan yang lain.
    let ls = layers()?;
    let results = join_all(ls.iter().map(|l| {
        let key = js::to_string(l.get("key"));
        let bbox = bbox.clone();
        async move { query_polygons(&key, &bbox, 3.0).await }
    }))
    .await;
    let polygons: Vec<Value> = ls
        .iter()
        .zip(results)
        .map(|(l, r)| {
            let mut o = Obj::new();
            js::put(&mut o, "layer", l.get("key").cloned());
            js::put(&mut o, "label", l.get("label").cloned());
            match r {
                Ok(v) => {
                    js::put(&mut o, "count_in_area", v.get("total_in_bbox").cloned());
                    js::put(&mut o, "sample", v.get("features").cloned());
                    js::put(&mut o, "source", l.get("source").cloned());
                }
                Err(_) => {
                    o.insert("count_in_area".into(), Value::Null);
                    o.insert("sample".into(), json!([]));
                    js::put(&mut o, "source", l.get("source").cloned());
                    o.insert("error".into(), s("tidak bisa diambil saat ini"));
                }
            }
            Value::Object(o)
        })
        .collect();

    let markets = search_food_prices(&FoodOpts {
        query: None,
        commodity: None,
        lat: Some(plat),
        lon: Some(plon),
        radius_km: Some(radius),
        limit: 10.0,
    })?;
    let minerals_near = near(points("mineral")?, plat, plon, radius, 50.0, mineral_obj);
    let mut by_type = Obj::new();
    for (_, m) in &minerals_near {
        let ty = js::to_string(m.get("type"));
        let loc = m.get("location").cloned().unwrap_or(Value::Null);
        let g = by_type
            .entry(ty)
            .or_insert_with(|| json!({"count": 0, "locations": []}));
        let count = g["count"].as_i64().unwrap_or(0) + 1;
        g["count"] = json!(count);
        let locs = g["locations"].as_array_mut().unwrap();
        if locs.len() < 3 && !locs.contains(&loc) {
            locs.push(loc);
        }
    }
    let ports: Vec<Value> = near(points("pelabuhan")?, plat, plon, radius, 10.0, port_obj)
        .into_iter()
        .map(|(_, v)| v)
        .collect();

    let mut notes: Vec<Value> = Vec::new();
    if markets.is_empty() {
        notes.push(s("Tidak ada pasar WFP dalam radius ini (bukan berarti tidak ada pasar sama sekali — dataset WFP hanya mencakup 223 pasar)."));
    }
    if minerals_near.is_empty() {
        notes.push(s("Tidak ada titik mineral logam dalam radius ini."));
    }
    if ports.is_empty() {
        notes.push(s("Tidak ada pelabuhan perikanan (dataset BIG) dalam radius ini."));
    }
    notes.push(s("Harga pasar (bila ada) selalu disertai tanggalnya; data terakhir 2026-11-15."));

    let mut place_o = Obj::new();
    for k in ["name", "lat", "lon", "type", "source"] {
        js::put(&mut place_o, k, p.get(k).cloned());
    }
    Ok(json!({
        "place": place_o,
        "radius_km": js::num(radius),
        "bbox": bbox,
        "polygons": polygons,
        "markets": markets,
        "minerals_by_type": by_type,
        "fishing_ports": ports,
        "notes": notes,
    }))
}

// ---------- poligon ArcGIS live ----------

async fn arcgis_query(url: &str, params: &[(&str, String)]) -> JsResult<Value> {
    let full = format!("{url}?{}", http::query(params));
    let j = http::get_json(&full, &[("user-agent", "nusantara-mcp/1.2".into())], 30000, |st| {
        format!("ArcGIS HTTP {st}")
    })
    .await?;
    let err = j.get("error");
    if js::truthy(err) {
        let msg = get(err, "message");
        return Err(JsError::new(if js::truthy(msg) { js::to_string(msg) } else { "query ArcGIS gagal".into() }));
    }
    Ok(j)
}

pub async fn query_polygons(layer_key: &str, bbox: &str, limit: f64) -> JsResult<Value> {
    let ls = layers()?;
    let Some(layer) = ls.iter().find(|l| l.get("key").and_then(|k| k.as_str()) == Some(layer_key)) else {
        let keys: Vec<String> = ls.iter().map(|l| js::join_part(l.get("key").unwrap_or(&Value::Null))).collect();
        return Err(JsError::new(format!(
            "Layer tidak dikenal: \"{layer_key}\". Pilihan: {}",
            keys.join(", ")
        )));
    };
    let parts: Vec<f64> = bbox.split(',').map(js::str_to_number).collect();
    if parts.len() != 4 || parts.iter().any(|n| n.is_nan()) {
        return Err(JsError::new("bbox harus format \"S,W,N,E\", contoh \"-2,101,1,104\""));
    }
    let n2s = js::num_to_string;
    let geometry = format!("{},{},{},{}", n2s(parts[1]), n2s(parts[0]), n2s(parts[3]), n2s(parts[2]));
    let limit = clamp_limit(limit, 20.0);
    let base = [
        ("where", "1=1".to_string()),
        ("geometry", geometry),
        ("geometryType", "esriGeometryEnvelope".into()),
        ("inSR", "4326".into()),
        ("spatialRel", "esriSpatialRelIntersects".into()),
    ];
    let url = js::to_string(layer.get("url"));
    let mut count_params = base.to_vec();
    count_params.extend([("returnCountOnly", "true".into()), ("f", "json".into())]);
    let mut sample_params = base.to_vec();
    sample_params.extend([
        ("outFields", js::to_string(layer.get("fields"))),
        ("returnGeometry", "false".into()),
        ("resultRecordCount", limit.to_string()),
        ("f", "json".into()),
    ]);
    let (count_res, sample_res) =
        tokio::try_join!(arcgis_query(&url, &count_params), arcgis_query(&url, &sample_params))?;
    let features = js::arr_or_empty(sample_res.get("features"));
    Ok(json!({
        "layer": layer.get("key"),
        "label": layer.get("label"),
        "source": layer.get("source"),
        "source_url": url.replacen("/query", "", 1),
        "total_in_bbox": nn(count_res.get("count")).cloned().unwrap_or(Value::Null),
        "total_national": layer.get("total"),
        "returned": features.len(),
        "features": features.iter().map(|f| nn(f.get("attributes")).cloned().unwrap_or(json!({}))).collect::<Vec<_>>(),
    }))
}
