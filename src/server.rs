//! Handler MCP: daftar tool (skema persis dari versi TS, di `tools.json`)
//! dan dispatcher pemanggilan tool. Setiap hasil dikembalikan sebagai satu
//! blok teks `JSON.stringify(obj, null, 2)`; error tool menjadi `isError`.

use crate::js::{self, get, put, JsResult, Obj};
use crate::{bus, commandcenter as cc, commodity, kopdes, livetrains, motis, mudik, nusantara, validate};
use once_cell::sync::Lazy;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{json, Value};
use std::sync::Arc;

pub const PUBLIC_URL: &str = "https://nmcp.i-o.my.id/mcp";

/// Skema tool hasil `tools/list` server TS (sumber kebenaran deskripsi + inputSchema).
/// Tool komoditas & Kopdes disembunyikan sejak v2.3.0 (tidak dipakai lagi): tidak muncul di
/// `tools/list` dan ditolak saat dipanggil. Kode dan skemanya tetap; hapus nama dari daftar ini
/// (dan kembalikan ke `HEALTH_TOOLS` di main.rs) untuk memunculkannya lagi.
pub const HIDDEN: [&str; 9] = [
    "search_food_prices", "search_minerals", "search_fishing_ports", "search_commodity_datasets",
    "commodity_polygons", "commodity_summary", "search_kopdes", "kopdes_summary", "kopdes_near",
];

static TOOLS: Lazy<Vec<Value>> = Lazy::new(|| {
    let all: Vec<Value> = serde_json::from_str(include_str!("../tools.json")).expect("tools.json valid");
    all.into_iter().filter(|t| !HIDDEN.contains(&t["name"].as_str().unwrap_or(""))).collect()
});

static TOOL_LIST: Lazy<Vec<Tool>> = Lazy::new(|| {
    TOOLS
        .iter()
        .map(|t| {
            let schema = t["inputSchema"].as_object().cloned().unwrap_or_default();
            Tool::new(
                t["name"].as_str().unwrap().to_string(),
                t["description"].as_str().unwrap().to_string(),
                Arc::new(schema),
            )
        })
        .collect()
});

#[derive(Clone, Default)]
pub struct Nusantara;

impl ServerHandler for Nusantara {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_tool_list_changed().build())
            .with_server_info(Implementation::new("nusantara-mcp", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult { tools: TOOL_LIST.clone(), ..Default::default() })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.as_ref();
        let Some(tool) = TOOLS.iter().find(|t| t["name"] == name) else {
            return Err(ErrorData::invalid_params(format!("Tool {name} not found"), None));
        };
        let args = request.arguments.unwrap_or_default();
        let result = match validate::validate(name, &tool["inputSchema"], &args) {
            Err(msg) => CallToolResult::error(vec![ContentBlock::text(msg)]),
            Ok(a) => match dispatch(name, &a).await {
                Ok(v) => CallToolResult::success(vec![ContentBlock::text(js::stringify_pretty(&v))]),
                Err(e) => CallToolResult::error(vec![ContentBlock::text(e.message)]),
            },
        };
        Ok(result.into())
    }
}

// ---------- akses argumen (sudah tervalidasi) ----------

fn st<'a>(a: &'a Obj, k: &str) -> Option<&'a str> {
    a.get(k).and_then(|v| v.as_str())
}
fn nm(a: &Obj, k: &str) -> Option<f64> {
    a.get(k).and_then(|v| v.as_f64())
}
fn bl(a: &Obj, k: &str) -> Option<bool> {
    a.get(k).and_then(|v| v.as_bool())
}

/// `{ k1: src[s1], k2: src[s2], ... }` (field tanpa nilai tidak dicetak).
fn pick(src: &Value, fields: &[(&str, &str)]) -> Value {
    let mut o = Obj::new();
    for (k, s) in fields {
        put(&mut o, k, src.get(*s).cloned());
    }
    Value::Object(o)
}

fn first50(d: &Value, key: &str, fields: &[(&str, &str)]) -> Value {
    Value::Array(js::arr_or_empty(d.get(key)).iter().take(50).map(|x| pick(x, fields)).collect())
}

fn obj(pairs: Vec<(&str, Option<Value>)>) -> Value {
    let mut o = Obj::new();
    for (k, v) in pairs {
        put(&mut o, k, v);
    }
    Value::Object(o)
}

/// `{ total: items.length, [key]: items }`
fn total_and(key: &str, items: Vec<Value>) -> Value {
    let mut o = Obj::new();
    o.insert("total".into(), json!(items.len()));
    o.insert(key.into(), Value::Array(items));
    Value::Object(o)
}

async fn dispatch(name: &str, a: &Obj) -> JsResult<Value> {
    Ok(match name {
        "get_ships" => {
            let d = nusantara::get_ships(&nusantara::parse_bbox(st(a, "bbox").unwrap_or(""))?, nm(a, "zoom").unwrap_or(6.0)).await?;
            obj(vec![
                ("total", d.get("total").cloned()),
                ("truncated", d.get("truncated").cloned()),
                ("sources", d.get("sources").cloned()),
                (
                    "ships",
                    Some(first50(&d, "ships", &[
                        ("id", "id"), ("name", "name"), ("lat", "lat"), ("lon", "lon"), ("sog_kn", "sog"),
                        ("cog", "cog"), ("type", "type"), ("typeLabel", "typeLabel"), ("flag", "flag"),
                        ("destination", "dest"), ("mmsi", "mmsi"), ("sources", "sources"),
                    ])),
                ),
            ])
        }
        "get_planes" => {
            let d = nusantara::get_planes(&nusantara::parse_bbox(st(a, "bbox").unwrap_or(""))?).await?;
            obj(vec![
                ("total", d.get("total").cloned()),
                ("sources", d.get("sources").cloned()),
                (
                    "planes",
                    Some(first50(&d, "planes", &[
                        ("hex", "hex"), ("callsign", "callsign"), ("flight", "flight"), ("reg", "reg"),
                        ("type", "type"), ("lat", "lat"), ("lon", "lon"), ("alt_ft", "alt_ft"), ("gs_kt", "gs_kt"),
                        ("track", "track"), ("origin", "origin"), ("destination", "dest"),
                        ("on_ground", "on_ground"), ("sources", "sources"),
                    ])),
                ),
            ])
        }
        "get_ports" => {
            let d = nusantara::get_ports().await?;
            let mut ports = js::arr_or_empty(d.get("ports")).to_vec();
            if let Some(q) = st(a, "query").filter(|q| !q.is_empty()) {
                let q = js::lower(q);
                ports.retain(|p| js::lower_v(p.get("name")).contains(&q));
            }
            json!({ "total": ports.len(), "ports": ports })
        }
        "get_airports" => {
            let d = nusantara::get_airports().await?;
            let mut airports = js::arr_or_empty(d.get("airports")).to_vec();
            if let Some(q) = st(a, "query").filter(|q| !q.is_empty()) {
                let q = js::lower(q);
                airports.retain(|x| {
                    let parts = ["name", "city", "iata", "icao"].map(|k| x.get(k));
                    js::lower(&js::join(&parts, " ")).contains(&q)
                });
            }
            json!({ "total": airports.len(), "airports": airports })
        }
        "search_trains" => {
            let hits = nusantara::search_trains(st(a, "query").unwrap_or(""), st(a, "type"), nm(a, "limit").unwrap_or(20.0))?;
            total_and("trains", hits)
        }
        "get_train" => {
            let code = st(a, "code").unwrap_or("");
            match nusantara::get_train(code)? {
                None => json!({ "found": false, "code": code }),
                Some(t) => json!({ "found": true, "train": t }),
            }
        }
        "plan_trip" => {
            motis::plan_trip(motis::TripOpts {
                from: st(a, "from").unwrap_or(""),
                to: st(a, "to").unwrap_or(""),
                time: st(a, "time"),
                num_itineraries: nm(a, "numItineraries").unwrap_or(5.0),
                max_transfers: nm(a, "maxTransfers"),
            })
            .await?
        }
        "geocode_place" => {
            let c = motis::geocode_candidates(st(a, "query").unwrap_or(""), nm(a, "limit").unwrap_or(5.0) as usize).await;
            json!({ "total": c.len(), "candidates": c })
        }
        "search_food_prices" => {
            let markets = commodity::search_food_prices(&commodity::FoodOpts {
                query: st(a, "query"),
                commodity: st(a, "commodity"),
                lat: nm(a, "lat"),
                lon: nm(a, "lon"),
                radius_km: nm(a, "radius_km"),
                limit: nm(a, "limit").unwrap_or(20.0),
            })?;
            json!({
                "total": markets.len(),
                "markets": markets,
                "note": "Harga dalam Rupiah per satuan WFP; tanggal harga tertera per komoditas (data terakhir 2026-11-15).",
            })
        }
        "search_minerals" => {
            total_and("minerals", commodity::search_minerals(st(a, "query"), st(a, "type"), nm(a, "limit").unwrap_or(20.0))?)
        }
        "search_fishing_ports" => total_and(
            "ports",
            commodity::search_fishing_ports(st(a, "query"), st(a, "status"), nm(a, "limit").unwrap_or(20.0))?,
        ),
        "search_commodity_datasets" => total_and(
            "datasets",
            commodity::search_datasets(st(a, "query"), st(a, "commodity"), bl(a, "hasCoordinates"), nm(a, "limit").unwrap_or(20.0))?,
        ),
        "commodity_polygons" => {
            commodity::query_polygons(st(a, "layer").unwrap_or(""), st(a, "bbox").unwrap_or(""), nm(a, "limit").unwrap_or(10.0)).await?
        }
        "get_live_trains" => livetrains::get_live_trains(st(a, "query"), nm(a, "limit").unwrap_or(20.0)),
        "get_live_train" => livetrains::get_live_train(st(a, "code").unwrap_or("")),
        "commodity_summary" => {
            commodity::commodity_summary(st(a, "place").unwrap_or(""), nm(a, "radius_km").unwrap_or(25.0)).await?
        }
        "search_kopdes" => kopdes::search_kopdes(&kopdes::SearchOpts {
            query: st(a, "query").unwrap_or(""),
            provinsi: st(a, "provinsi"),
            gerai_only: bl(a, "gerai_only").unwrap_or(false),
            min_omzet: nm(a, "min_omzet"),
            limit: nm(a, "limit").unwrap_or(10.0),
        })?,
        "kopdes_summary" => kopdes::kopdes_summary(st(a, "provinsi"), st(a, "kabupaten"), st(a, "kecamatan"))?,
        "kopdes_near" => kopdes::kopdes_near(
            nm(a, "lat").unwrap_or(0.0),
            nm(a, "lon").unwrap_or(0.0),
            nm(a, "radius_km").unwrap_or(25.0),
            nm(a, "limit").unwrap_or(10.0),
        )?,
        "nearest_transit" => {
            crate::transit::nearest_transit(st(a, "place").unwrap_or(""), nm(a, "radius_km").unwrap_or(10.0)).await?
        }
        "list_bus_services" => bus::list_bus_services().await?,
        "list_bus_koridor" | "bus_routes" => bus::list_bus_koridor(st(a, "service").unwrap_or(""), st(a, "code")).await?,
        "get_live_buses" => {
            bus::get_live_buses(st(a, "service").unwrap_or(""), st(a, "code"), st(a, "koridor"), nm(a, "limit").unwrap_or(50.0)).await?
        }
        "get_live_akap" => bus::get_live_akap(st(a, "bbox"), st(a, "q"), nm(a, "limit").unwrap_or(50.0)).await?,
        "nusantara_status" => {
            let health = nusantara::get_health()
                .await
                .unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }));
            json!({
                "backend_ok": get(Some(&health), "ok") == Some(&Value::Bool(true)),
                "backend": health,
                "ports_total": 676,
                "airports_total": 82,
                "trains_total": nusantara::load_trains()?.len(),
                "bus_services": ["brt", "tbs", "kspn", "perintis", "akap"],
                "app": "https://nusantara.i-o.my.id",
                "mcp": PUBLIC_URL,
            })
        }
        "cc_news" => cc::cc_news(st(a, "kategori"), st(a, "q"), nm(a, "limit")).await?,
        "cc_weather" => cc::cc_weather(nm(a, "lat").unwrap_or(0.0), nm(a, "lon").unwrap_or(0.0)).await?,
        "cc_geoportal_layers" => cc::cc_geoportal_layers().await?,
        "cc_geoportal_features" => {
            let bbox = nusantara::parse_bbox(st(a, "bbox").unwrap_or(""))?;
            cc::cc_geoportal_features(st(a, "layer").unwrap_or(""), &bbox, nm(a, "limit").unwrap_or(20.0)).await?
        }
        "cc_data_sources" => cc::cc_data_sources(st(a, "q")).await?,
        "cc_oncall_network" => cc::cc_oncall().await?,
        "cc_guide" => cc::cc_guide(st(a, "topik")).await?,
        "mudik_jalur" => mudik::mudik_jalur(st(a, "q")).await?,
        "mudik_titik" => {
            mudik::mudik_titik(&mudik::TitikOpts {
                q: st(a, "q"),
                kategori: st(a, "kategori"),
                jalur: st(a, "jalur"),
                lat: nm(a, "lat"),
                lon: nm(a, "lon"),
                radius_km: nm(a, "radius_km"),
                limit: nm(a, "limit").unwrap_or(20.0),
            })
            .await?
        }
        _ => unreachable!("tool {name} ada di tools.json tapi tidak ditangani"),
    })
}

#[cfg(test)]
mod tests {
    use super::{HIDDEN, TOOLS};

    #[test]
    fn tool_tersembunyi_tidak_terdaftar() {
        let names: Vec<&str> = TOOLS.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names.len(), 26);
        assert!(HIDDEN.iter().all(|h| !names.contains(h)));
        assert!(names.contains(&"plan_trip") && names.contains(&"mudik_titik"));
    }
}
