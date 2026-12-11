//! HTTP GET JSON bersama, meniru `fetch` + `AbortController` di versi TS:
//! batas waktu mencakup seluruh request termasuk body, error jaringan menjadi
//! `TypeError: fetch failed`, dan timeout menjadi `AbortError`.

use crate::js::{JsError, JsResult};
use once_cell::sync::Lazy;
use serde_json::Value;
use std::time::Duration;

static CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .build()
        .expect("reqwest client")
});

/// GET `url` lalu parse JSON. `on_status` membentuk pesan error untuk status non-2xx.
pub async fn get_json(
    url: &str,
    headers: &[(&str, String)],
    timeout_ms: u64,
    on_status: impl FnOnce(u16) -> String,
) -> JsResult<Value> {
    let mut req = CLIENT
        .get(url)
        .timeout(Duration::from_millis(timeout_ms))
        .header("accept", "*/*");
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    let res = req.send().await.map_err(net_err)?;
    let status = res.status();
    if !status.is_success() {
        return Err(JsError::new(on_status(status.as_u16())));
    }
    let body = res.bytes().await.map_err(net_err)?;
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&body);
    serde_json::from_slice(body).map_err(|e| JsError {
        name: "SyntaxError",
        message: format!("Unexpected token in JSON ({e})"),
    })
}

fn net_err(e: reqwest::Error) -> JsError {
    if e.is_timeout() {
        JsError { name: "AbortError", message: "This operation was aborted".into() }
    } else {
        JsError::type_error("fetch failed")
    }
}

/// `new URLSearchParams(pairs).toString()`.
pub fn query(pairs: &[(&str, String)]) -> String {
    let mut s = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        s.append_pair(k, v);
    }
    s.finish()
}
