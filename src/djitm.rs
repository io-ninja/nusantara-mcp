//! GET ke API module djitm-platform (/nusantara, /mudik) dengan cache memori
//! dan cookie sesi peta.
//!
//! Sejak 11 Des 2026 endpoint data djitm (berita, cuaca, Geoportal, sumber,
//! panduan, jalur/titik mudik) mewajibkan cookie `nc_sesi` yang dibuat
//! `GET {base}/api/sesi` (204 + Set-Cookie, berlaku 30 menit dan diperpanjang
//! server lewat Set-Cookie di respons data). nmcp memperlakukannya seperti
//! browser: ambil cookie sekali, simpan per base, pakai ulang, ambil ulang
//! saat 401 lalu coba sekali lagi. Request tanpa header Origin/Sec-Fetch-Site
//! lolos cek same-origin djitm.

use crate::http;
use crate::js::{JsError, JsResult};
use once_cell::sync::Lazy;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const COOKIE: &str = "nc_sesi";
/// Server memberi 30 menit; diganti lebih awal supaya tidak kedaluwarsa di tengah request.
const SESI_MAX: Duration = Duration::from_secs(25 * 60);
const TIMEOUT_MS: u64 = 30000;

static CACHE: Lazy<Mutex<HashMap<String, (Instant, Value)>>> = Lazy::new(|| Mutex::new(HashMap::new()));
static SESI: Lazy<Mutex<HashMap<String, (Instant, String)>>> = Lazy::new(|| Mutex::new(HashMap::new()));

fn headers(cookie: Option<&str>) -> Vec<(&'static str, String)> {
    let mut h = vec![
        ("user-agent", format!("nusantara-mcp/{}", env!("CARGO_PKG_VERSION"))),
        ("x-requested-with", "XMLHttpRequest".to_string()),
    ];
    if let Some(c) = cookie {
        h.push(("cookie", c.to_string()));
    }
    h
}

/// `nc_sesi=<nilai>` dari header Set-Cookie (atribut dibuang); None bila tidak ada.
fn sesi_cookie(set_cookies: &[String]) -> Option<String> {
    set_cookies.iter().find_map(|c| {
        let pair = c.split(';').next()?.trim();
        let (name, value) = pair.split_once('=')?;
        (name.trim() == COOKIE && !value.trim().is_empty()).then(|| format!("{COOKIE}={}", value.trim()))
    })
}

fn sesi_cached(base: &str) -> Option<String> {
    SESI.lock()
        .unwrap()
        .get(base)
        .filter(|(at, _)| at.elapsed() < SESI_MAX)
        .map(|(_, c)| c.clone())
}

fn sesi_save(base: &str, cookie: String) {
    SESI.lock().unwrap().insert(base.to_string(), (Instant::now(), cookie));
}

/// Cookie baru dari `{base}/api/sesi`. None bila server tidak memberi cookie
/// (mis. djitm lama tanpa proteksi sesi): request data tetap dicoba tanpa cookie.
async fn sesi_new(base: &str) -> JsResult<Option<String>> {
    let r = http::get_raw(&format!("{base}/api/sesi"), &headers(None), TIMEOUT_MS).await?;
    let cookie = sesi_cookie(&r.set_cookies);
    match &cookie {
        Some(c) => sesi_save(base, c.clone()),
        None => {
            SESI.lock().unwrap().remove(base);
        }
    }
    Ok(cookie)
}

/// GET `{base}{pathname}` → JSON, di-cache `ttl_secs`. `label` dipakai di pesan error
/// status non-2xx, mis. "command center 503 untuk /api/berita".
pub async fn get(base: &str, pathname: &str, ttl_secs: u64, label: &str) -> JsResult<Value> {
    let key = format!("{base}{pathname}");
    if let Some((at, data)) = CACHE.lock().unwrap().get(&key)
        && at.elapsed() < Duration::from_secs(ttl_secs)
    {
        return Ok(data.clone());
    }
    let url = format!("{base}{pathname}");
    let mut cookie = match sesi_cached(base) {
        Some(c) => Some(c),
        None => sesi_new(base).await?,
    };
    let mut r = http::get_raw(&url, &headers(cookie.as_deref()), TIMEOUT_MS).await?;
    if r.status == 401 {
        // cookie kedaluwarsa / kunci server berganti: ambil cookie baru, coba sekali lagi
        cookie = sesi_new(base).await?;
        r = http::get_raw(&url, &headers(cookie.as_deref()), TIMEOUT_MS).await?;
    }
    if !(200..300).contains(&r.status) {
        return Err(JsError::new(format!("{label} {} untuk {pathname}", r.status)));
    }
    if let Some(renewed) = sesi_cookie(&r.set_cookies) {
        sesi_save(base, renewed); // diperpanjang server (sisa < 15 menit)
    }
    let mut data = http::parse_json(&r.body)?;
    if let Some(o) = data.as_object_mut() {
        o.shift_remove("csrf"); // token sesi tamu milik nmcp, tidak berguna bagi agent
    }
    let mut cache = CACHE.lock().unwrap();
    if cache.len() > 300 {
        cache.clear();
    }
    cache.insert(key, (Instant::now(), data.clone()));
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::sesi_cookie;

    #[test]
    fn sesi_cookie_dari_set_cookie() {
        let h = vec![
            "ci_session=abc; path=/; HttpOnly".to_string(),
            "nc_sesi=eyJ4.c2ln; expires=Sat, 12 Dec 2026 10:00:00 GMT; Max-Age=1800; path=/; HttpOnly; SameSite=Lax".to_string(),
        ];
        assert_eq!(sesi_cookie(&h).as_deref(), Some("nc_sesi=eyJ4.c2ln"));
        assert_eq!(sesi_cookie(&["nc_sesi=; Max-Age=0".to_string()]), None);
        assert_eq!(sesi_cookie(&[]), None);
    }
}
