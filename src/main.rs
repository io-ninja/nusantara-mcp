//! NUSANTARA MCP server — Streamable HTTP (stateless), versi Rust (rmcp).
//!
//! Port dari versi TypeScript v1.7.3 (commit 76981be) dengan keluaran tool
//! yang identik. Mengekspos backend NUSANTARA (https://nusantara.i-o.my.id) sebagai
//! MCP tools: kapal, pesawat, pelabuhan, bandara (via proxy :8094), kereta
//! (indeks lokal + GPS live), trip planner MOTIS, komoditas, Kopdes, bus live,
//! data Command Center, dan Pantau Mudik.
//!
//! Jalankan (dari root repo, supaya folder data/ ditemukan):
//!   cargo build --release
//!   target/release/nusantara-mcp
//!   → http://127.0.0.1:8096/mcp  (endpoint MCP; GET /health untuk cek hidup)
//!
//! Env:
//!   PORT (default 8096), MCP_HOST (default 127.0.0.1),
//!   NUSANTARA_API_BASE (default http://127.0.0.1:8094),
//!   NUSANTARA_CC_BASE (default https://djitm-platform.nginovasi.id/nusantara),
//!   NUSANTARA_MUDIK_BASE (default https://djitm-platform.nginovasi.id/mudik),
//!
//! GET /rute/{id}: GeoJSON rute plan_trip (rute_id, 2 jam) untuk peta djitm.
//!   MOTIS_API_BASE, MOTIS_USER, MOTIS_PASS.

mod bus;
mod commandcenter;
mod commodity;
mod data;
mod djitm;
mod geo;
mod http;
mod js;
mod kopdes;
mod livetrains;
mod motis;
mod mudik;
mod nusantara;
mod rute;
mod server;
mod transit;
mod validate;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use serde_json::json;
use tower::ServiceExt as _;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Hostname (tanpa port) yang boleh dipakai di header Host — perlindungan
/// DNS rebinding. Loopback-only: yang bisa mencapai server ini hanyalah
/// Cloudflare Tunnel + localhost.
const ALLOWED_HOSTNAMES: [&str; 3] = ["nmcp.i-o.my.id", "localhost", "127.0.0.1"];

const HEALTH_TOOLS: [&str; 35] = [
    "get_ships", "get_planes", "get_ports", "get_airports", "search_trains", "get_train", "plan_trip",
    "geocode_place", "search_food_prices", "search_minerals", "search_fishing_ports",
    "search_commodity_datasets", "commodity_polygons", "commodity_summary", "search_kopdes",
    "kopdes_summary", "kopdes_near", "get_live_trains", "get_live_train", "nearest_transit",
    "list_bus_services", "list_bus_koridor", "bus_routes", "get_live_buses", "get_live_akap",
    "nusantara_status", "cc_news", "cc_weather", "cc_geoportal_layers", "cc_geoportal_features",
    "cc_data_sources", "cc_oncall_network", "cc_guide", "mudik_jalur", "mudik_titik",
];

fn json_response(status: StatusCode, body: serde_json::Value) -> Response {
    (status, [("content-type", "application/json")], js::stringify(&body)).into_response()
}

/// Sama dengan `validateHostHeader` di SDK TS: bandingkan hostname (port diabaikan).
fn check_host(req: &Request<Body>) -> Result<(), String> {
    let Some(host) = req.headers().get("host").and_then(|h| h.to_str().ok()) else {
        return Err("Missing Host header".into());
    };
    let hostname = url::Url::parse(&format!("http://{host}"))
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .ok_or_else(|| format!("Invalid Host header: {host}"))?;
    if ALLOWED_HOSTNAMES.contains(&hostname.as_str()) {
        Ok(())
    } else {
        Err(format!("Invalid Host: {hostname}"))
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8096);
    let host = std::env::var("MCP_HOST").unwrap_or_else(|_| "127.0.0.1".into());

    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts(); // diganti check_host di bawah
    let mcp = StreamableHttpService::new(
        || Ok(server::Nusantara),
        LocalSessionManager::default().into(),
        config,
    );

    let app = axum::Router::new().fallback(move |req: Request<Body>| {
        let mcp = mcp.clone();
        async move {
            let path = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("");
            if path == "/health" && req.method() == Method::GET {
                return json_response(
                    StatusCode::OK,
                    json!({ "ok": true, "mcp": "nusantara-mcp", "version": VERSION, "endpoint": "/mcp", "tools": HEALTH_TOOLS.as_slice() }),
                );
            }
            // geometri rute plan_trip untuk peta Pantau Mudik (djitm), lihat rute.rs
            if let Some(id) = path.strip_prefix("/rute/")
                && req.method() == Method::GET
            {
                if let Err(message) = check_host(&req) {
                    return json_response(StatusCode::FORBIDDEN, json!({ "error": message }));
                }
                return match rute::get(id) {
                    Some(geo) => json_response(StatusCode::OK, geo),
                    None => json_response(StatusCode::NOT_FOUND, json!({ "error": "rute tidak ditemukan atau sudah kedaluwarsa (2 jam)" })),
                };
            }
            if path == "/mcp" {
                if let Err(message) = check_host(&req) {
                    return json_response(
                        StatusCode::FORBIDDEN,
                        json!({ "jsonrpc": "2.0", "error": { "code": -32000, "message": message }, "id": null }),
                    );
                }
                return match mcp.oneshot(req).await {
                    Ok(res) => res.into_response(),
                    Err(e) => json_response(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": e.to_string() })),
                };
            }
            json_response(StatusCode::NOT_FOUND, json!({ "error": "not found", "mcp": "/mcp", "health": "/health" }))
        }
    });

    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    println!("nusantara-mcp: http://{host}:{port}/mcp");
    println!("health: http://{host}:{port}/health");
    // Panaskan cache GPS kereta sejak awal, supaya query pertama setelah
    // restart tidak mendapati cache kosong.
    livetrains::ensure_live_feed();
    axum::serve(listener, app).await
}
