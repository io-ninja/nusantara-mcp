//! Pantau Mudik (halaman /mudik djitm-platform): jalur mudik dan titik layanan
//! (posko, rest area, terminal, bengkel siaga, lokasi rawan kecelakaan, buffer
//! zone, SPBU, SPKLU) dari Mitrashare Ditjen Perhubungan Darat, lewat
//! `${NUSANTARA_MUDIK_BASE}/api/{jalur,titik}` (cookie sesi peta tamu, `djitm`).
//! Statistik dan Alert /mudik khusus petugas internal (sesi staf), tidak diambil.
//!
//! Env: NUSANTARA_MUDIK_BASE (default https://djitm-platform.nginovasi.id/mudik).

use crate::djitm;
use crate::geo::haversine_km;
use crate::js::{JsError, JsResult};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use serde_json::{json, Map, Value};

pub static MUDIK_BASE: Lazy<String> = Lazy::new(|| {
    std::env::var("NUSANTARA_MUDIK_BASE")
        .unwrap_or_else(|_| "https://djitm-platform.nginovasi.id/mudik".into())
        .trim_end_matches('/')
        .to_string()
});

const SUMBER: &str = "Kementerian Perhubungan (Ditjen Perhubungan Darat), Mitrashare";
const TANPA_JALUR: &str = "Tanpa jalur";
const MIN: u64 = 60;

async fn jalur_raw() -> JsResult<Value> {
    djitm::get(&MUDIK_BASE, "/api/jalur", 30 * MIN, "pantau mudik").await
}

async fn titik_raw() -> JsResult<Value> {
    djitm::get(&MUDIK_BASE, "/api/titik", 10 * MIN, "pantau mudik").await
}

/// Polyline Google presisi 5 → [(lat, lon)]; None bila rusak.
pub fn decode_polyline(s: &str) -> Option<Vec<(f64, f64)>> {
    let b = s.as_bytes();
    let (mut i, mut lat, mut lon) = (0usize, 0i64, 0i64);
    let mut out = Vec::new();
    while i < b.len() {
        let mut d = [0i64; 2];
        for v in d.iter_mut() {
            let (mut shift, mut acc) = (0u32, 0i64);
            loop {
                let c = (*b.get(i)? as i64) - 63;
                i += 1;
                if !(0..64).contains(&c) || shift > 30 {
                    return None;
                }
                acc |= (c & 0x1f) << shift;
                shift += 5;
                if c < 0x20 {
                    break;
                }
            }
            *v = if acc & 1 != 0 { !(acc >> 1) } else { acc >> 1 };
        }
        lat += d[0];
        lon += d[1];
        out.push((lat as f64 / 1e5, lon as f64 / 1e5));
    }
    Some(out)
}

fn r4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

/// Nilai teks bermakna dengan spasi/baris baru dirapikan dan kutip pembungkus dibuang;
/// upstream mengisi "-" / "." untuk data kosong.
fn isi(v: Option<&Value>) -> Option<String> {
    let t = v?.as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches('"').trim();
    (!t.chars().all(|c| matches!(c, '-' | '–' | '—' | '.') || c.is_whitespace())).then(|| t.to_string())
}

fn grup(j: &str) -> &str {
    if j.trim().is_empty() { TANPA_JALUR } else { j }
}

fn hitung<'a>(it: impl Iterator<Item = &'a str>) -> Value {
    let mut m: IndexMap<&str, usize> = IndexMap::new();
    for k in it {
        *m.entry(k).or_default() += 1;
    }
    m.sort_by(|ka, a, kb, b| b.cmp(a).then(ka.cmp(kb)));
    Value::Object(m.into_iter().map(|(k, n)| (k.to_string(), json!(n))).collect())
}

fn tidak_tersedia(jenis: &str) -> Value {
    json!({
        "tersedia": false,
        "sumber": SUMBER,
        "catatan": format!("Data {jenis} mudik dari Kemenhub sedang belum tersedia. Coba lagi nanti."),
    })
}

pub async fn mudik_jalur(q: Option<&str>) -> JsResult<Value> {
    let d = jalur_raw().await?;
    if d.get("available") != Some(&Value::Bool(true)) {
        return Ok(tidak_tersedia("jalur"));
    }
    // jumlah titik layanan per jalur: pelengkap, jalur tetap dikembalikan bila titik gagal
    let titik = titik_raw().await.ok().filter(|t| t.get("available") == Some(&Value::Bool(true)));
    let feats: &[Value] = titik.as_ref().and_then(|t| t.get("features")?.as_array().map(|a| a.as_slice())).unwrap_or(&[]);
    let q = q.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let items: Vec<Value> = d
        .get("items")
        .and_then(|x| x.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter(|it| {
            q.as_ref().is_none_or(|q| {
                ["nama", "kelas", "dari", "ke"].iter().any(|k| str_of(it, k).to_lowercase().contains(q.as_str()))
            })
        })
        .map(|it| {
            let kelas = str_of(it, "kelas");
            let mut o = Map::new();
            for (k, src) in [("id", "id"), ("nama", "nama"), ("kelas", "kelas"), ("dari", "dari"), ("ke", "ke"), ("waktu_tempuh", "waktu"), ("jarak", "jarak")] {
                if let Some(v) = it.get(src).filter(|v| !v.is_null()) {
                    o.insert(k.into(), v.clone());
                }
            }
            if let Some(line) = decode_polyline(str_of(it, "polyline")).filter(|l| l.len() > 1) {
                let (a, z) = (line[0], line[line.len() - 1]);
                let (mut s, mut w, mut n, mut e) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for (la, lo) in &line {
                    s = s.min(*la);
                    n = n.max(*la);
                    w = w.min(*lo);
                    e = e.max(*lo);
                }
                o.insert("titik_awal".into(), json!({ "lat": r4(a.0), "lon": r4(a.1) }));
                o.insert("titik_akhir".into(), json!({ "lat": r4(z.0), "lon": r4(z.1) }));
                o.insert("bbox".into(), json!(format!("{},{},{},{}", r4(s), r4(w), r4(n), r4(e))));
            }
            if titik.is_some() {
                let mine: Vec<&Value> = feats.iter().filter(|f| str_of(&f["properties"], "j") == kelas).collect();
                o.insert(
                    "titik_layanan".into(),
                    json!({ "total": mine.len(), "per_kategori": hitung(mine.iter().map(|f| str_of(&f["properties"], "k"))) }),
                );
            }
            Value::Object(o)
        })
        .collect();
    Ok(json!({
        "tersedia": true,
        "sumber": SUMBER,
        "total": items.len(),
        "jalur": items,
        "catatan": "Garis jalur hanya untuk jalur di daftar ini; titik layanan di jalur lain (mis. Trans Sumatra) ada di mudik_titik tanpa garis. bbox bisa dipakai get_live_akap untuk bus di sepanjang jalur.",
    }))
}

pub struct TitikOpts<'a> {
    pub q: Option<&'a str>,
    pub kategori: Option<&'a str>,
    pub jalur: Option<&'a str>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub radius_km: Option<f64>,
    pub limit: f64,
}

pub async fn mudik_titik(o: &TitikOpts<'_>) -> JsResult<Value> {
    let near = match (o.lat, o.lon) {
        (Some(la), Some(lo)) => Some((la, lo, o.radius_km.unwrap_or(25.0))),
        (None, None) => None,
        _ => return Err(JsError::new("lat dan lon harus diisi bersama")),
    };
    let low = |s: Option<&str>| s.map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty());
    let (q, kat, jal) = (low(o.q), low(o.kategori), low(o.jalur));
    let d = titik_raw().await?;
    if d.get("available") != Some(&Value::Bool(true)) {
        return Ok(tidak_tersedia("titik layanan"));
    }
    let feats: &[Value] = d.get("features").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
    let props = |f: &Value| f.get("properties").cloned().unwrap_or(Value::Null);
    if q.is_none() && kat.is_none() && jal.is_none() && near.is_none() {
        return Ok(json!({
            "tersedia": true,
            "sumber": SUMBER,
            "total_titik": feats.len(),
            "per_kategori": hitung(feats.iter().map(|f| str_of(&f["properties"], "k"))),
            "per_jalur": hitung(feats.iter().map(|f| grup(str_of(&f["properties"], "j")))),
            "catatan": "Isi q, kategori, jalur, atau lat/lon untuk daftar titik. Di peta /mudik, SPBU dan SPKLU mati secara bawaan (nyalakan lewat chip kategori).",
        }));
    }
    let mut hits: Vec<(Option<f64>, &Value)> = feats
        .iter()
        .filter_map(|f| {
            let p = &f["properties"];
            let k = str_of(p, "k").to_lowercase();
            let j = grup(str_of(p, "j")).to_lowercase();
            if kat.as_ref().is_some_and(|x| !k.contains(x.as_str())) || jal.as_ref().is_some_and(|x| !j.contains(x.as_str())) {
                return None;
            }
            if let Some(q) = &q {
                let hay = format!("{} {}", str_of(p, "n"), str_of(p, "a")).to_lowercase();
                if !hay.contains(q.as_str()) {
                    return None;
                }
            }
            let c = f.pointer("/geometry/coordinates")?.as_array()?;
            let (lon, lat) = (c.first()?.as_f64()?, c.get(1)?.as_f64()?);
            match near {
                Some((la, lo, r)) => {
                    let km = haversine_km(la, lo, lat, lon);
                    (km <= r).then_some((Some(km), f))
                }
                None => Some((None, f)),
            }
        })
        .collect();
    // upstream kadang mengirim titik yang sama dua kali (nama, kategori, koordinat identik)
    let mut seen = std::collections::HashSet::new();
    hits.retain(|(_, f)| {
        let p = &f["properties"];
        seen.insert(format!("{}|{}|{}", str_of(p, "n"), str_of(p, "k"), f.pointer("/geometry/coordinates").map(|c| c.to_string()).unwrap_or_default()))
    });
    if near.is_some() {
        hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
    let titik: Vec<Value> = hits
        .iter()
        .take(o.limit as usize)
        .map(|(km, f)| {
            let p = props(f);
            let c = f.pointer("/geometry/coordinates").cloned().unwrap_or(Value::Null);
            let mut t = Map::new();
            t.insert("nama".into(), json!(str_of(&p, "n")));
            t.insert("kategori".into(), json!(str_of(&p, "k")));
            t.insert("jalur".into(), json!(grup(str_of(&p, "j"))));
            for (k, src) in [("alamat", "a"), ("jam_operasional", "o"), ("telepon", "t")] {
                if let Some(v) = isi(p.get(src)) {
                    t.insert(k.into(), json!(v));
                }
            }
            let fas: Vec<String> = p.get("f").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| isi(Some(x))).collect()).unwrap_or_default();
            if !fas.is_empty() {
                t.insert("fasilitas".into(), json!(fas));
            }
            t.insert("lat".into(), c.get(1).cloned().unwrap_or(Value::Null));
            t.insert("lon".into(), c.get(0).cloned().unwrap_or(Value::Null));
            if let Some(km) = km {
                t.insert("jarak_km".into(), json!((km * 10.0).round() / 10.0));
            }
            Value::Object(t)
        })
        .collect();
    let mut out = Map::new();
    out.insert("tersedia".into(), json!(true));
    out.insert("sumber".into(), json!(SUMBER));
    out.insert("cocok".into(), json!(hits.len()));
    out.insert("per_kategori".into(), hitung(hits.iter().map(|(_, f)| str_of(&f["properties"], "k"))));
    if let Some((la, lo, r)) = near {
        out.insert("pusat".into(), json!({ "lat": la, "lon": lo, "radius_km": r }));
    }
    out.insert("titik".into(), Value::Array(titik));
    if hits.is_empty() {
        out.insert(
            "kategori_tersedia".into(),
            hitung(feats.iter().map(|f| str_of(&f["properties"], "k"))),
        );
    }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polyline_google() {
        // contoh resmi Google: (38.5,-120.2) (40.7,-120.95) (43.252,-126.453)
        let p = decode_polyline("_p~iF~ps|U_ulLnnqC_mqNvxq`@").unwrap();
        assert_eq!(p, vec![(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)]);
        assert!(decode_polyline("_p~iF~ps|U_").is_none());
        assert_eq!(decode_polyline("").unwrap(), vec![]);
    }

    #[test]
    fn isi_buang_placeholder() {
        assert_eq!(isi(Some(&json!("-"))), None);
        assert_eq!(isi(Some(&json!(" — "))), None);
        assert_eq!(isi(Some(&json!("24 Jam"))).as_deref(), Some("24 Jam"));
        assert_eq!(isi(Some(&json!("\"Jl. Raya Jatisari No.4,\r\n Kec. Jatisari\""))).as_deref(), Some("Jl. Raya Jatisari No.4, Kec. Jatisari"));
        assert_eq!(isi(None), None);
    }

    #[test]
    fn hitung_urut_terbanyak() {
        let v = hitung(["SPBU", "Posko Mudik", "SPBU"].into_iter());
        assert_eq!(js_keys(&v), vec!["SPBU", "Posko Mudik"]);
    }

    fn js_keys(v: &Value) -> Vec<&str> {
        v.as_object().unwrap().keys().map(|k| k.as_str()).collect()
    }
}
