//! Data Koperasi Desa/Kelurahan Merah Putih (Kopdes) — 83.308 titik nasional.
//!
//! Sumber: SIMKOPDES snapshot 13 Agustus 2026 via mirror publik danylaksono
//! kopdes-report (CC-BY-4.0), diperkaya titik gerai asli agy + data RMS Hermes.
//! Dataset yang sama dipakai layer Kopdes di aplikasi KOMODITAS / NUSANTARA.
//!
//! CATATAN KEJUJURAN (wajib dipertahankan di semua keluaran): sebagian besar
//! titik (82.268) bersumber "portal", artinya POSISI DESA dari SIMKOPDES —
//! BUKAN lokasi gerai. Hanya 1.039 titik yang merupakan lokasi gerai asli
//! (sumber_koordinat "titik_gerai"). 427 baris bertanda koordinat_meragukan=1
//! (koordinat portal >25 km dari centroid desa Kemendagri-nya) — tampilkan
//! peringatan bila menemukannya.
//!
//! Format data (urut pencarian loader — yang pertama ditemukan dipakai):
//!   1. data/kopdes-points.json.gz — gzip langsung (artefak deploy, di-SFTP ke
//!      VPS; TIDAK masuk git karena push-files hanya menerima file UTF-8).
//!   2. data/kopdes-points.json.b64 — base64 dari file gzip di atas (ADA di
//!      git, supaya repo tetap mandiri tanpa artefak deploy).
//!   3. data/kopdes-points.json — JSON mentah bila ada.
//!   {"meta": {...}, "kopdes": [[lat, lon, nama, desa, kecamatan, kabupaten,
//!     provinsi, sumber_koordinat, status_operasional, omzet,
//!     jumlah_transaksi, land_status, koordinat_meragukan], ...]}

use crate::data::data_dirs;
use crate::geo::haversine_km;
use crate::js::{self, JsError, JsResult, Obj};
use base64::Engine as _;
use indexmap::IndexMap;
use once_cell::sync::OnceCell;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Read;

pub const KOPDES_SNAPSHOT: &str = "SIMKOPDES snapshot 13 Agustus 2026";
pub const KOPDES_HONEST_NOTE: &str = "Sebagian besar titik menunjukkan posisi desa dari SIMKOPDES (snapshot 13 Agustus 2026), bukan lokasi gerai — hanya 1.039 titik yang merupakan lokasi gerai asli.";

/// Satu baris data, kolom sesuai urutan file.
#[derive(Deserialize)]
struct RawRow(
    f64,
    f64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    f64,
    f64,
    Option<String>,
    f64,
);

struct Row {
    lat: f64,
    lon: f64,
    nama: String,
    desa: String,
    kecamatan: String,
    kabupaten: String,
    provinsi: String,
    sumber: String,
    status: String,
    omzet: f64,
    trx: f64,
    land: Option<String>,
    meragukan: f64,
    // huruf kecil, dihitung sekali saat muat
    hay: String,
    prov_l: String,
    kab_l: String,
    kec_l: String,
}

#[derive(Deserialize)]
struct File {
    kopdes: Vec<RawRow>,
}

fn decode(name: &str, buf: &[u8]) -> Option<String> {
    let gunzip = |b: &[u8]| {
        let mut s = String::new();
        flate2::read::GzDecoder::new(b).read_to_string(&mut s).ok().map(|_| s)
    };
    if name.ends_with(".gz") {
        gunzip(buf)
    } else if name.ends_with(".b64") {
        let text = std::str::from_utf8(buf).ok()?;
        gunzip(&base64::engine::general_purpose::STANDARD.decode(js::trim(text)).ok()?)
    } else {
        String::from_utf8(buf.to_vec()).ok()
    }
}

fn load() -> Option<Vec<Row>> {
    for dir in data_dirs() {
        for name in ["kopdes-points.json.gz", "kopdes-points.json.b64", "kopdes-points.json"] {
            let Ok(buf) = std::fs::read(dir.join(name)) else { continue };
            let Some(text) = decode(name, &buf) else { continue };
            let Ok(file) = serde_json::from_str::<File>(&text) else { continue };
            return Some(
                file.kopdes
                    .into_iter()
                    .map(|r| {
                        let hay = js::lower(&[&r.2, &r.3, &r.4, &r.5, &r.6].map(|s| s.as_str()).join(" "));
                        Row {
                            prov_l: js::lower(&r.6),
                            kab_l: js::lower(&r.5),
                            kec_l: js::lower(&r.4),
                            hay,
                            lat: r.0,
                            lon: r.1,
                            nama: r.2,
                            desa: r.3,
                            kecamatan: r.4,
                            kabupaten: r.5,
                            provinsi: r.6,
                            sumber: r.7,
                            status: r.8,
                            omzet: r.9,
                            trx: r.10,
                            land: r.11,
                            meragukan: r.12,
                        }
                    })
                    .collect(),
            );
        }
    }
    None
}

static ROWS: OnceCell<Vec<Row>> = OnceCell::new();

fn rows() -> JsResult<&'static [Row]> {
    ROWS.get_or_try_init(|| {
        load().ok_or_else(|| {
            JsError::new("data Kopdes tidak ditemukan (cari kopdes-points.json.gz/.b64/.json di data/)")
        })
    })
    .map(|v| v.as_slice())
}

fn to_result(p: &Row, distance_km: Option<f64>) -> Value {
    let is_gerai = p.sumber == "titik_gerai";
    let mut r = Obj::new();
    r.insert("nama".into(), json!(p.nama));
    r.insert("desa".into(), json!(p.desa));
    r.insert("kecamatan".into(), json!(p.kecamatan));
    r.insert("kabupaten".into(), json!(p.kabupaten));
    r.insert("provinsi".into(), json!(p.provinsi));
    r.insert("lat".into(), js::num(p.lat));
    r.insert("lon".into(), js::num(p.lon));
    r.insert("sumber_koordinat".into(), json!(p.sumber));
    r.insert(
        "jenis_titik".into(),
        json!(if is_gerai { "Titik gerai asli" } else { "Posisi desa (SIMKOPDES)" }),
    );
    r.insert("status_operasional".into(), json!(p.status));
    r.insert("status_lahan".into(), json!(p.land.clone().unwrap_or_default()));
    r.insert("omzet".into(), js::num(p.omzet));
    r.insert("jumlah_transaksi".into(), js::num(p.trx));
    r.insert("koordinat_meragukan".into(), json!(if p.meragukan == 1.0 { 1 } else { 0 }));
    if p.meragukan == 1.0 {
        r.insert(
            "peringatan".into(),
            json!("Koordinat dari sumber kemungkinan tidak akurat untuk desa ini (lebih dari 25 km dari centroid desanya)."),
        );
    }
    if let Some(d) = distance_km {
        r.insert("distance_km".into(), js::num(d));
    }
    Value::Object(r)
}

pub struct SearchOpts<'a> {
    pub query: &'a str,
    pub provinsi: Option<&'a str>,
    pub gerai_only: bool,
    pub min_omzet: Option<f64>,
    pub limit: f64,
}

pub fn search_kopdes(o: &SearchOpts) -> JsResult<Value> {
    let q = js::lower(js::trim(o.query));
    let prov = js::lower(js::trim(o.provinsi.unwrap_or("")));
    let limit = o.limit.min(30.0).max(1.0) as usize;
    let mut out = Vec::new();
    let mut total = 0;
    for p in rows()? {
        if !prov.is_empty() && p.prov_l != prov {
            continue;
        }
        if o.gerai_only && p.sumber != "titik_gerai" {
            continue;
        }
        if o.min_omzet.is_some_and(|m| p.omzet < m) {
            continue;
        }
        if !q.is_empty() && !p.hay.contains(&q) {
            continue;
        }
        total += 1;
        if out.len() < limit {
            out.push(to_result(p, None));
        }
    }
    Ok(json!({
        "total_cocok": total,
        "dikembalikan": out.len(),
        "snapshot": KOPDES_SNAPSHOT,
        "catatan": format!("{KOPDES_HONEST_NOTE} 427 titik bertanda koordinat_meragukan=1 (koordinat kemungkinan salah tempat)."),
        "kopdes": out,
    }))
}

fn top(counts: IndexMap<&str, i64>, key: &str) -> Vec<Value> {
    let mut v: Vec<(&str, i64)> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1)); // stabil: seri tetap urutan kemunculan
    v.into_iter()
        .take(10)
        .map(|(k, n)| {
            let mut o = Obj::new();
            o.insert(key.into(), json!(k));
            o.insert("jumlah".into(), json!(n));
            Value::Object(o)
        })
        .collect()
}

static SUMMARY_CACHE: OnceCell<Value> = OnceCell::new();

pub fn kopdes_summary(provinsi: Option<&str>, kabupaten: Option<&str>, kecamatan: Option<&str>) -> JsResult<Value> {
    let prov = js::lower(js::trim(provinsi.unwrap_or("")));
    let kab = js::lower(js::trim(kabupaten.unwrap_or("")));
    let kec = js::lower(js::trim(kecamatan.unwrap_or("")));
    let filtered = !prov.is_empty() || !kab.is_empty() || !kec.is_empty();
    // Tanpa filter: pakai cache nasional. Dengan filter: hitung fresh (scan 83 ribu
    // baris itu murah) supaya pertanyaan lanjutan per wilayah bisa dijawab.
    if !filtered {
        if let Some(v) = SUMMARY_CACHE.get() {
            return Ok(v.clone());
        }
    }
    let all: Vec<&Row> = rows()?
        .iter()
        .filter(|p| {
            (prov.is_empty() || p.prov_l == prov)
                && (kab.is_empty() || p.kab_l == kab)
                && (kec.is_empty() || p.kec_l == kec)
        })
        .collect();
    let (mut gerai, mut omzet_rows, mut total_omzet, mut total_trx) = (0i64, 0i64, 0f64, 0f64);
    let (mut meragukan, mut beroperasi, mut status_kosong) = (0i64, 0i64, 0i64);
    let mut by_prov: IndexMap<&str, i64> = IndexMap::new();
    let mut by_kec: IndexMap<&str, i64> = IndexMap::new();
    for p in &all {
        if p.sumber == "titik_gerai" {
            gerai += 1;
        }
        if p.omzet > 0.0 {
            omzet_rows += 1;
            total_omzet += p.omzet;
        }
        total_trx += p.trx;
        if p.meragukan == 1.0 {
            meragukan += 1;
        }
        if js::lower(&p.status) == "beroperasi" {
            beroperasi += 1;
        } else if js::trim(&p.status).is_empty() {
            status_kosong += 1;
        }
        *by_prov.entry(p.provinsi.as_str()).or_insert(0) += 1;
        *by_kec.entry(p.kecamatan.as_str()).or_insert(0) += 1;
    }
    let jumlah_provinsi = by_prov.len();
    // cakupan memakai nilai asli (belum di-trim) yang tidak kosong
    let cakupan = if filtered {
        [kecamatan, kabupaten, provinsi]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        "Nasional".into()
    };
    let mut out = json!({
        "cakupan": cakupan,
        "total": all.len(),
        "jumlah_provinsi": jumlah_provinsi,
        "titik_gerai_asli": gerai,
        "titik_posisi_desa": all.len() as i64 - gerai,
        "beroperasi": beroperasi,
        "status_tidak_tercatat": status_kosong,
        "baris_dengan_omzet": omzet_rows,
        "total_omzet_rp": js::num(total_omzet),
        "total_transaksi": js::num(total_trx),
        "koordinat_meragukan": meragukan,
        "provinsi_terbanyak": top(by_prov, "provinsi"),
        "snapshot": KOPDES_SNAPSHOT,
        "sumber": "SIMKOPDES via mirror danylaksono kopdes-report (CC-BY-4.0), diperkaya agy (titik gerai) + Hermes RMS",
        "catatan": format!("{KOPDES_HONEST_NOTE} Status operasional kosong berarti tidak tercatat di data, bukan berarti tidak beroperasi."),
    });
    if filtered {
        out["kecamatan_terbanyak"] = json!(top(by_kec, "kecamatan"));
    } else {
        let _ = SUMMARY_CACHE.set(out.clone());
    }
    Ok(out)
}

pub fn kopdes_near(lat: f64, lon: f64, radius_km: f64, limit: f64) -> JsResult<Value> {
    let radius = radius_km.min(200.0).max(1.0);
    let limit = limit.min(30.0).max(1.0) as usize;
    let mut out: Vec<(f64, &Row)> = rows()?
        .iter()
        .filter_map(|p| {
            let d = haversine_km(lat, lon, p.lat, p.lon);
            (d <= radius).then(|| (js::round(d * 10.0) / 10.0, p))
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let total = out.len();
    Ok(json!({
        "pusat": { "lat": js::num(lat), "lon": js::num(lon) },
        "radius_km": js::num(radius),
        "total_dalam_radius": total,
        "dikembalikan": total.min(limit),
        "snapshot": KOPDES_SNAPSHOT,
        "catatan": KOPDES_HONEST_NOTE,
        "kopdes": out.iter().take(limit).map(|(d, p)| to_result(p, Some(*d))).collect::<Vec<_>>(),
    }))
}
