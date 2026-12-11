//! Moda & transit terdekat di satu tempat.
//!
//! Menggabungkan empat sumber:
//!   - Stasiun kereta: data/stations.json (995 stasiun 168Railway/GAPEKA).
//!   - Halte MOTIS: /api/v6/map/stops per bbox — bus, kereta regional,
//!     pesawat, dll. beserta modanya (data GTFS di instance MOTIS).
//!   - Pelabuhan (676) & bandara (82): backend NUSANTARA /api/ports,
//!     /api/airports (cache 24 jam di memori).
//!   - Kendaraan live di sekitar: kereta GPS (cache WebSocket 168Railway),
//!     kapal + pesawat (backend NUSANTARA per bbox).
//!
//! Semua jarak dihitung haversine dari titik tempat (hasil geocode).

use crate::data::load_json;
use crate::geo::haversine_km;
use crate::js::{self, get, nn, s, JsError, JsResult, Obj};
use crate::{livetrains, motis, nusantara};
use indexmap::IndexMap;
use once_cell::sync::{Lazy, OnceCell};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn dist(lat: f64, lon: f64, item_lat: f64, item_lon: f64) -> f64 {
    js::round(haversine_km(lat, lon, item_lat, item_lon) * 10.0) / 10.0
}

fn dist_of(lat: f64, lon: f64, item: &Value) -> f64 {
    dist(lat, lon, js::to_number(item.get("lat")), js::to_number(item.get("lon")))
}

fn cmp(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

// ---------- stasiun ----------

static STATIONS: OnceCell<Vec<Value>> = OnceCell::new();

fn stations() -> JsResult<&'static [Value]> {
    STATIONS
        .get_or_try_init(|| {
            load_json("stations.json")
                .and_then(|v| v.get("stations").and_then(|s| s.as_array()).cloned())
                .ok_or_else(|| JsError::new("data/stations.json tidak ditemukan"))
        })
        .map(|v| v.as_slice())
}

// ---------- pelabuhan & bandara (cache 24 jam) ----------

const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
type Cached = tokio::sync::Mutex<Option<(Instant, Vec<Value>)>>;
static PORTS: Lazy<Cached> = Lazy::new(Default::default);
static AIRPORTS: Lazy<Cached> = Lazy::new(Default::default);

async fn cached(cell: &Cached, key: &str, fetch: impl std::future::Future<Output = JsResult<Value>>) -> JsResult<Vec<Value>> {
    let mut c = cell.lock().await;
    if let Some((at, items)) = c.as_ref() {
        if at.elapsed() <= CACHE_TTL {
            return Ok(items.clone());
        }
    }
    let d = fetch.await?;
    let items = js::arr_or_empty(d.get(key)).to_vec();
    *c = Some((Instant::now(), items.clone()));
    Ok(items)
}

/// Item dalam radius + jarak, terdekat dulu, maks `limit`.
fn nearest<'a>(lat: f64, lon: f64, items: &'a [Value], radius: f64, limit: usize) -> Vec<(&'a Value, f64)> {
    let mut v: Vec<(&Value, f64)> = items
        .iter()
        .map(|it| (it, dist_of(lat, lon, it)))
        .filter(|(_, d)| *d <= radius)
        .collect();
    v.sort_by(|a, b| cmp(a.1, b.1));
    v.truncate(limit);
    v
}

fn single_nearest(lat: f64, lon: f64, items: &[Value]) -> Option<(&Value, f64)> {
    let mut v: Vec<(&Value, f64)> = items.iter().map(|it| (it, dist_of(lat, lon, it))).collect();
    v.sort_by(|a, b| cmp(a.1, b.1));
    v.into_iter().next()
}

fn pick(item: &Value, fields: &[(&str, &str)], distance: f64) -> Value {
    let mut o = Obj::new();
    for (out_key, src_key) in fields {
        js::put(&mut o, out_key, item.get(*src_key).cloned());
    }
    o.insert("distance_km".into(), js::num(distance));
    Value::Object(o)
}

fn with_iata(item: &Value, distance: f64) -> Value {
    let mut o = Obj::new();
    js::put(&mut o, "name", item.get("name").cloned());
    o.insert("iata".into(), nn(item.get("iata")).cloned().unwrap_or(Value::Null));
    o.insert("distance_km".into(), js::num(distance));
    Value::Object(o)
}

// ---------- tool utama ----------

pub async fn nearest_transit(place: &str, radius_km: f64) -> JsResult<Value> {
    let radius = radius_km.min(100.0).max(1.0);
    let p = motis::resolve_place(place).await?;
    let (plat, plon) = (motis::lat(&p), motis::lon(&p));
    let d_lat = radius / 111.0;
    let d_lon = radius / (111.0 * libm::cos((plat * std::f64::consts::PI) / 180.0));
    let min = format!("{},{}", js::to_fixed(plat - d_lat, 4), js::to_fixed(plon - d_lon, 4));
    let max = format!("{},{}", js::to_fixed(plat + d_lat, 4), js::to_fixed(plon + d_lon, 4));
    let bbox = [plat - d_lat, plon - d_lon, plat + d_lat, plon + d_lon];

    let live_trains = livetrains::get_live_trains(None, 50.0)["trains"].clone();
    let (stops_res, ports_res, airports_res, ships_res, planes_res) = tokio::join!(
        motis::map_stops(&min, &max),
        cached(&PORTS, "ports", nusantara::get_ports()),
        cached(&AIRPORTS, "airports", nusantara::get_airports()),
        nusantara::get_ships(&bbox, 8.0),
        nusantara::get_planes(&bbox),
    );

    // --- halte MOTIS per moda ---
    let mut motis_by_mode = Obj::new();
    if let Ok(stops) = &stops_res {
        let mut by_mode: IndexMap<String, Vec<(&Value, f64)>> = IndexMap::new();
        for st in stops {
            let modes = js::arr(st.get("modes"));
            let unknown = [s("UNKNOWN")];
            let modes = if modes.is_empty() { &unknown[..] } else { modes };
            for m in modes {
                by_mode.entry(js::to_string(Some(m))).or_default().push((st, dist_of(plat, plon, st)));
            }
        }
        for (mode, mut arr) in by_mode {
            arr.sort_by(|a, b| cmp(a.1, b.1));
            let nearest5: Vec<Value> = arr
                .iter()
                .take(5)
                .map(|(st, d)| pick(st, &[("name", "name"), ("stop_id", "stopId")], *d))
                .collect();
            motis_by_mode.insert(mode, json!({"total": arr.len(), "nearest": nearest5}));
        }
    }

    // --- stasiun / pelabuhan / bandara terdekat ---
    let all_stations = stations()?;
    let rail_near: Vec<Value> = nearest(plat, plon, all_stations, radius, 5)
        .into_iter()
        .map(|(st, d)| pick(st, &[("name", "name"), ("code", "code")], d))
        .collect();
    let rail_closest = single_nearest(plat, plon, all_stations);

    let mut ports_near = Vec::new();
    let mut port_closest = None;
    if let Ok(ports) = &ports_res {
        ports_near = nearest(plat, plon, ports, radius, 3)
            .into_iter()
            .map(|(x, d)| pick(x, &[("name", "name")], d))
            .collect();
        port_closest = single_nearest(plat, plon, ports).map(|(x, d)| pick(x, &[("name", "name")], d));
    }

    let mut airports_near = Vec::new();
    let mut airport_closest = None;
    if let Ok(airports) = &airports_res {
        airports_near = nearest(plat, plon, airports, radius, 3)
            .into_iter()
            .map(|(x, d)| with_iata(x, d))
            .collect();
        airport_closest = single_nearest(plat, plon, airports).map(|(x, d)| with_iata(x, d));
    }

    // --- kendaraan live di sekitar ---
    let mut live = Obj::new();
    {
        // LiveTrain memakai `lng` (konvensi SEPOOR), bukan `lon`.
        let mut trains: Vec<(Value, f64)> = js::arr(Some(&live_trains))
            .iter()
            .map(|t| {
                let d = dist(plat, plon, js::to_number(t.get("lat")), js::to_number(t.get("lng")));
                (pick(t, &[("code", "code"), ("name", "name")], d), d)
            })
            .filter(|(_, d)| *d <= radius)
            .collect();
        trains.sort_by(|a, b| cmp(a.1, b.1));
        live.insert("trains".into(), Value::Array(trains.into_iter().take(5).map(|x| x.0).collect()));
    }
    if let Ok(ships_v) = &ships_res {
        let ships = js::arr_or_empty(ships_v.get("ships"));
        let mut near: Vec<(Value, f64)> = ships
            .iter()
            .map(|x| {
                let d = dist_of(plat, plon, x);
                let mut o = Obj::new();
                js::put(&mut o, "name", x.get("name").cloned());
                o.insert("type".into(), nn(x.get("type")).cloned().unwrap_or(Value::Null));
                o.insert("distance_km".into(), js::num(d));
                (Value::Object(o), d)
            })
            .filter(|(_, d)| *d <= radius)
            .collect();
        near.sort_by(|a, b| cmp(a.1, b.1));
        live.insert("ships".into(), Value::Array(near.into_iter().take(3).map(|x| x.0).collect()));
        live.insert(
            "ships_total_in_area".into(),
            nn(ships_v.get("total")).cloned().unwrap_or(json!(ships.len())),
        );
    }
    if let Ok(planes_v) = &planes_res {
        let planes = js::arr_or_empty(planes_v.get("planes"));
        let mut near: Vec<(Value, f64)> = planes
            .iter()
            .map(|x| {
                let d = dist_of(plat, plon, x);
                (pick(x, &[("callsign", "callsign"), ("flight", "flight")], d), d)
            })
            .filter(|(_, d)| *d <= radius)
            .collect();
        near.sort_by(|a, b| cmp(a.1, b.1));
        live.insert("planes".into(), Value::Array(near.into_iter().take(3).map(|x| x.0).collect()));
        live.insert(
            "planes_total_in_area".into(),
            nn(planes_v.get("total")).cloned().unwrap_or(json!(planes.len())),
        );
    }

    let mut modes_available: Vec<String> = Vec::new();
    if !rail_near.is_empty() {
        modes_available.push("KERETA".into());
    }
    if motis_by_mode.contains_key("BUS") {
        modes_available.push("BUS".into());
    }
    if !airports_near.is_empty() {
        modes_available.push("PESAWAT".into());
    }
    if !ports_near.is_empty() {
        modes_available.push("KAPAL".into());
    }
    for m in js::keys(&motis_by_mode) {
        if m != "BUS" && !modes_available.contains(m) {
            modes_available.push(m.clone());
        }
    }

    let mut notes: Vec<String> = Vec::new();
    let closest_note = |label: &str, c: &Value| {
        format!(
            "{label} terdekat ({}) {} km — di luar radius {} km.",
            js::to_string(c.get("name")),
            js::to_string(c.get("distance_km")),
            js::num_to_string(radius)
        )
    };
    if rail_near.is_empty() {
        if let Some((st, d)) = rail_closest {
            notes.push(closest_note("Stasiun kereta", &pick(st, &[("name", "name")], d)));
        }
    }
    if airports_near.is_empty() {
        if let Some(c) = &airport_closest {
            notes.push(closest_note("Bandara", c));
        }
    }
    if ports_near.is_empty() {
        if let Some(c) = &port_closest {
            notes.push(closest_note("Pelabuhan", c));
        }
    }
    if stops_res.is_err() {
        notes.push("Halte MOTIS tidak bisa diambil saat ini (data bus/kereta MOTIS).".into());
    }

    let mut place_o = Obj::new();
    for k in ["name", "lat", "lon", "type", "source"] {
        js::put(&mut place_o, k, get(Some(&p), k).cloned());
    }
    Ok(json!({
        "place": place_o,
        "radius_km": js::num(radius),
        "modes_available": modes_available,
        "rail_stations": rail_near,
        "motis_stops_by_mode": motis_by_mode,
        "ports": ports_near,
        "airports": airports_near,
        "live_nearby": live,
        "notes": notes,
    }))
}
