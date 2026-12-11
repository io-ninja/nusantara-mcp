//! Posisi LIVE bus (MitraDarat FMS via backend NUSANTARA).
//!
//! MCP ini TIDAK PERNAH memanggil FMS langsung dan tidak pernah menangani
//! kredensial FMS: token JWT FMS (masa berlaku 2j24m) di-refresh oleh
//! backend, dan hanya IP VPS backend yang di-whitelist. Semua data diambil
//! dari backend NUSANTARA (proxy :8094) — endpoint /api/bus/*:
//!   - GET /api/bus/services — 5 layanan (BRT Nusantara, Teman Bus, KSPN,
//!     Perintis, AKAP) beserta daftar layanan/koridornya.
//!   - GET /api/bus/koridor?service=brt|tbs|kspn|perintis&code=... — koridor
//!     satu layanan (atau semua koridor bila tanpa code).
//!   - GET /api/bus/live?service=...&code=...&koridor=... — posisi live bus
//!     di satu koridor.
//!   - GET /api/bus/akap — posisi live bus AKAP se-Indonesia (opsional
//!     bbox + filter plat/nomor).
//!
//! PENTING — koordinat: di API mentah FMS, field latitude/longitude bus
//! BRT & Teman Bus TERTUKAR (lat berisi bujur, lon berisi lintang).
//! KSPN & AKAP mentahnya sudah benar (terverifikasi live 2026-12-08:
//! KSPN Manado CAB031 lat 1.532, lon 124.916). Backend mengoreksi
//! berdasarkan rentang koordinat Indonesia, jadi lat/lon di sini sudah
//! benar untuk semua layanan — jangan di-swap lagi di MCP.
//!
//! Parameter: backend mewajibkan code+koridor untuk posisi live satu
//! koridor. Tool ini TIDAK meneruskan panggilan kurang parameter ke
//! backend (dulu menghasilkan error 400 "backend 400 untuk
//! /api/bus/live?service=brt"): list_bus_koridor tanpa code mengagregasi
//! semua layanan, get_live_buses dengan code tanpa koridor mengagregasi
//! semua koridor layanan itu, dan tanpa code mengembalikan panduan
//! memilih code (bukan error, bukan daftar kosong yang menyesatkan).
//!
//! "Data Not Found" / hasil kosong adalah kondisi normal: tidak ada bus
//! yang sedang live di layanan/koridor itu saat ini. Kembalikan daftar
//! kosong + catatan ramah, BUKAN error.

use crate::http;
use crate::js::{self, nn, s, JsResult, Obj};
use crate::nusantara::get_json;
use serde_json::{json, Value};

pub fn service_name(service: &str) -> &'static str {
    match service {
        "brt" => "BRT Nusantara",
        "tbs" => "Teman Bus",
        "kspn" => "KSPN",
        _ => "Perintis",
    }
}

fn as_array(d: &Value) -> &[Value] {
    if let Value::Array(a) = d {
        return a;
    }
    ["buses", "positions", "data", "items", "results"]
        .iter()
        .find_map(|k| d.get(*k).and_then(|v| v.as_array()))
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}

/// `a ?? b ?? ... ?? null`
fn coalesce(b: &Value, keys: &[&str]) -> Value {
    keys.iter().find_map(|k| nn(b.get(*k))).cloned().unwrap_or(Value::Null)
}

fn to_num(v: &Value) -> Value {
    match v {
        Value::Null => Value::Null,
        Value::String(s) if s.is_empty() => Value::Null,
        _ => {
            let n = js::to_number(Some(v));
            if n.is_finite() { js::num(n) } else { Value::Null }
        }
    }
}

fn norm_bus(b: &Value) -> Value {
    let mut o = Obj::new();
    o.insert("id".into(), coalesce(b, &["id", "bus_id"]));
    o.insert("bus".into(), coalesce(b, &["bus", "label", "name"]));
    o.insert("plate".into(), coalesce(b, &["plate", "plate_number", "nomor_kendaraan"]));
    o.insert("service".into(), coalesce(b, &["service", "layanan_nama"]));
    o.insert("layanan".into(), coalesce(b, &["layanan", "layanan_code", "code"]));
    o.insert("koridor".into(), coalesce(b, &["koridor", "koridor_code"]));
    o.insert("rute".into(), coalesce(b, &["rute", "route", "origin_toward"]));
    o.insert("jenis".into(), coalesce(b, &["jenis"]));
    o.insert("jenis_label".into(), coalesce(b, &["jenis_label", "jenis"]));
    o.insert(
        "po".into(),
        coalesce(
            b,
            &["po", "nama_po", "perusahaan", "nama_perusahaan", "perusahaan_otobus", "operator", "company", "company_name"],
        ),
    );
    o.insert("lat".into(), to_num(&coalesce(b, &["lat", "latitude"])));
    o.insert("lon".into(), to_num(&coalesce(b, &["lon", "longitude"])));
    o.insert("speed_kmh".into(), to_num(&coalesce(b, &["speed", "speed_kmh"])));
    o.insert("heading".into(), to_num(&coalesce(b, &["heading", "direct", "cog"])));
    o.insert("last_update".into(), coalesce(b, &["last_update", "updated_at"]));
    Value::Object(o)
}

pub async fn list_bus_services() -> JsResult<Value> {
    let d = get_json("/api/bus/services").await?;
    let services = match nn(d.get("services")) {
        Some(v) => v.clone(),
        None => Value::Array(as_array(&d).to_vec()),
    };
    let mut unavailable: Vec<String> = Vec::new();
    for svc in js::arr(Some(&services)) {
        for lay in js::arr_or_empty(svc.get("layanan")) {
            if lay.get("available") == Some(&Value::Bool(false)) || !js::truthy(lay.get("code")) {
                unavailable.push(lay.get("name").map(js::join_part).unwrap_or_default());
            }
        }
    }
    let mut note = "Layanan bus dari MitraDarat FMS (via backend NUSANTARA): BRT Nusantara, Teman Bus, KSPN, Perintis, AKAP. Kode layanan KSPN/Perintis berbentuk kota, mis. MDN-Medan, BNA-Banda Aceh.".to_string();
    if !unavailable.is_empty() {
        note += &format!(" Belum bisa dipilih karena FMS tidak memberi kodenya: {}.", unavailable.join(", "));
    }
    Ok(json!({ "services": services, "note": note }))
}

async fn layanan_of(service: &str) -> JsResult<Vec<Value>> {
    let d = get_json("/api/bus/services").await?;
    let svc = js::arr_or_empty(d.get("services"))
        .iter()
        .find(|x| x.get("service").and_then(|v| v.as_str()) == Some(service));
    Ok(js::arr_or_empty(svc.and_then(|s| s.get("layanan"))).to_vec())
}

pub async fn list_bus_koridor(service: &str, code: Option<&str>) -> JsResult<Value> {
    let Some(code) = code.filter(|c| !c.is_empty()) else {
        // Semua koridor layanan ini: agregasi per layanan (backend
        // mewajibkan code, daftar koridor di-cache backend 1 jam).
        let mut per_layanan = Vec::new();
        let mut total = 0f64;
        for lay in layanan_of(service).await? {
            let mut o = Obj::new();
            if !js::truthy(lay.get("code")) {
                o.insert("code".into(), Value::Null);
                js::put(&mut o, "name", lay.get("name").cloned());
                o.insert("city".into(), coalesce(&lay, &["city"]));
                o.insert("koridor_count_claimed".into(), coalesce(&lay, &["koridor_count"]));
                o.insert("total".into(), json!(0));
                o.insert("koridor".into(), json!([]));
                o.insert("note".into(), s("Kode layanan tidak tersedia dari FMS, koridornya tidak bisa diambil."));
                per_layanan.push(Value::Object(o));
                continue;
            }
            let lay_code = js::to_string(lay.get("code"));
            let one = Box::pin(list_bus_koridor(service, Some(&lay_code))).await?;
            total += js::to_number(one.get("total"));
            js::put(&mut o, "code", lay.get("code").cloned());
            js::put(&mut o, "name", lay.get("name").cloned());
            o.insert("city".into(), coalesce(&lay, &["city"]));
            o.insert("koridor_count_claimed".into(), coalesce(&lay, &["koridor_count"]));
            js::put(&mut o, "total", one.get("total").cloned());
            js::put(&mut o, "koridor", one.get("koridor").cloned());
            per_layanan.push(Value::Object(o));
        }
        return Ok(json!({
            "service": service,
            "service_name": service_name(service),
            "code": null,
            "total": js::num(total),
            "layanan": per_layanan,
            "note": "total = koridor yang benar-benar dikembalikan FMS; koridor_count_claimed = klaim jumlah koridor di daftar layanan FMS (untuk KSPN/Perintis klaimnya jauh lebih besar daripada yang dikembalikan endpoint koridor).",
        }));
    };
    let qs = http::query(&[("service", service.into()), ("code", code.into())]);
    let d = get_json(&format!("/api/bus/koridor?{qs}")).await?;
    let koridor = match nn(d.get("koridor")) {
        Some(v) => v.clone(),
        None => Value::Array(as_array(&d).to_vec()),
    };
    let n = js::arr(Some(&koridor)).len();
    let mut o = Obj::new();
    o.insert("service".into(), s(service));
    o.insert("service_name".into(), s(service_name(service)));
    o.insert("code".into(), s(code));
    o.insert("total".into(), json!(n));
    o.insert("koridor".into(), koridor);
    if n == 0 {
        o.insert("note".into(), s("FMS tidak mengembalikan koridor untuk layanan ini saat ini (bukan berarti layanannya tidak ada — cek koridor_count di list_bus_services)."));
    }
    Ok(Value::Object(o))
}

pub async fn get_live_buses(service: &str, code: Option<&str>, koridor: Option<&str>, limit: f64) -> JsResult<Value> {
    let limit = limit.min(50.0).max(1.0) as usize;
    let Some(code) = code.filter(|c| !c.is_empty()) else {
        // Backend mewajibkan code+koridor; jangan teruskan panggilan kurang
        // parameter (dulu: error 400). Kembalikan panduan + kode yang ada.
        let layanan = layanan_of(service).await?;
        let codes: Vec<Value> = layanan
            .iter()
            .filter(|l| js::truthy(l.get("code")))
            .filter_map(|l| l.get("code").cloned())
            .collect();
        return Ok(json!({
            "service": service,
            "service_name": service_name(service),
            "code": null,
            "koridor": koridor,
            "total": 0,
            "buses": [],
            "note": "Butuh code layanan (dan koridor) untuk posisi live non-AKAP — FMS tidak punya endpoint semua bus untuk layanan ini. Panggil list_bus_services / list_bus_koridor dulu, lalu get_live_buses dengan code+koridor, atau code saja untuk semua koridor layanan itu.",
            "available_codes": codes,
        }));
    };
    let Some(koridor) = koridor.filter(|k| !k.is_empty()) else {
        // Semua koridor satu layanan: agregasi (bounded, maks ~21 koridor).
        let kor = list_bus_koridor(service, Some(code)).await?;
        let mut all: Vec<Value> = Vec::new();
        let mut per_koridor = Vec::new();
        for k in js::arr_or_empty(kor.get("koridor")) {
            let kid = js::to_string(k.get("koridor"));
            let one = Box::pin(get_live_buses(service, Some(code), Some(&kid), 50.0)).await?;
            per_koridor.push(json!({
                "koridor": kid,
                "rute": coalesce(k, &["rute"]),
                "total": one.get("total"),
            }));
            all.extend(js::arr(one.get("buses")).iter().cloned());
        }
        let note = if all.is_empty() {
            "Tidak ada bus yang sedang live di layanan ini saat ini (Data Not Found dari FMS — normal bila tidak ada bus beroperasi; KSPN/Perintis memang hampir selalu kosong)."
        } else {
            "Posisi GPS live semua koridor layanan ini dari MitraDarat FMS (via backend NUSANTARA); koordinat sudah dikoreksi backend."
        };
        return Ok(json!({
            "service": service,
            "service_name": service_name(service),
            "code": code,
            "koridor": null,
            "total": all.len(),
            "returned": all.len().min(limit),
            "per_koridor": per_koridor,
            "buses": all.iter().take(limit).collect::<Vec<_>>(),
            "note": note,
        }));
    };
    let qs = http::query(&[("service", service.into()), ("code", code.into()), ("koridor", koridor.into())]);
    let d = get_json(&format!("/api/bus/live?{qs}")).await?;
    let all: Vec<Value> = as_array(&d).iter().map(norm_bus).collect();
    let note = if all.is_empty() {
        "Tidak ada bus yang sedang live di layanan/koridor ini saat ini (Data Not Found dari FMS — normal bila tidak ada bus beroperasi)."
    } else {
        "Posisi GPS live dari MitraDarat FMS (via backend NUSANTARA); koordinat sudah dikoreksi backend (lat/lon BRT & Teman Bus yang tertukar di API mentah sudah diperbaiki; KSPN mentahnya sudah benar)."
    };
    Ok(json!({
        "service": service,
        "service_name": service_name(service),
        "code": code,
        "koridor": koridor,
        "total": all.len(),
        "buses": all.iter().take(limit).collect::<Vec<_>>(),
        "note": note,
    }))
}

pub async fn get_live_akap(bbox: Option<&str>, q: Option<&str>, limit: f64) -> JsResult<Value> {
    let mut params = Vec::new();
    if let Some(b) = bbox.filter(|b| !b.is_empty()) {
        params.push(("bbox", b.to_string()));
    }
    if let Some(q) = q.filter(|q| !q.is_empty()) {
        params.push(("q", q.to_string()));
    }
    let d = get_json(&format!("/api/bus/akap?{}", http::query(&params))).await?;
    let ql = js::lower(js::trim(q.unwrap_or("")));
    let all: Vec<Value> = as_array(&d)
        .iter()
        .filter(|b| {
            if ql.is_empty() {
                return true;
            }
            let field = |keys: &[&str]| {
                let v = keys.iter().find_map(|k| nn(b.get(*k)));
                v.map(js::join_part).unwrap_or_default()
            };
            let hay = [
                field(&["plate", "plate_number"]),
                field(&["bus", "label"]),
                field(&["jenis"]),
                field(&["jenis_label"]),
                field(&["po"]),
            ]
            .join(" ");
            js::lower(&hay).contains(&ql)
        })
        .map(norm_bus)
        .collect();
    let limit = limit.min(50.0).max(1.0) as usize;
    let note = if all.is_empty() {
        "Tidak ada bus AKAP yang sedang live (atau tidak ada yang cocok dengan filter) saat ini."
    } else {
        "Posisi GPS live bus AKAP dari MitraDarat FMS (via backend NUSANTARA). Setiap bus membawa jenis + jenis_label (mis. AKAP = angkutan penumpang antarkota antarprovinsi; Barang = angkutan barang bila FMS mengirimnya). Field po selalu null saat ini: dump raw lastPositionAKAP 2026-12-08 hanya berisi jenis/plate_number/latitude/longitude/last_update/direct/speed, tidak ada nama PO/perusahaan/operator dari FMS — jangan menebak PO dari plat."
    };
    Ok(json!({
        "service": "akap",
        "service_name": "Bus AKAP",
        "total": all.len(),
        "returned": all.len().min(limit),
        "buses": all.iter().take(limit).collect::<Vec<_>>(),
        "note": note,
    }))
}
