//! Posisi LIVE kereta (GPS SEPOOR).
//!
//! Sumber: WebSocket publik 168Railway (wss://realtime.168railway.com/ws/trains?v=2),
//! sama seperti yang dipakai halaman SEPOOR. Feed mengirim:
//!   - initial_data: data.trains (daftar kereta, TANPA posisi)
//!   - train_updates: data = array berisi averagePosition {lat, lng} per kereta
//! Pesan ping dikirim tiap 30 detik; koneksi yang putus disambung ulang.
//!
//! Privasi (sesuai SEPOOR): feed juga membawa `usernames` per kereta — field
//! itu TIDAK PERNAH dibaca/disimpan; hanya averagePosition agregat yang dipakai.
//!
//! Klien WebSocket hidup di level modul (satu koneksi per proses MCP),
//! dinyalakan saat start (dan dijamin menyala saat tool dipanggil), lalu tetap
//! menyala dan mengisi cache posisi. Entri yang lebih tua dari 10 menit dianggap
//! basi dan tidak ditampilkan.

use crate::js::{self, nn, Obj};
use crate::nusantara::load_trains;
use chrono::{TimeZone, Utc};
use futures_util::{SinkExt, StreamExt};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_tungstenite::tungstenite::Message;

const WS_URL: &str = "wss://realtime.168railway.com/ws/trains?v=2";
const STALE_MS: f64 = 10.0 * 60.0 * 1000.0;

struct Entry {
    code: String,
    lat: Value,
    lng: Value,
    speed: Value,
    ts: f64,
}

#[derive(Default)]
struct State {
    /// normCode -> entry; urutan penyisipan dipertahankan seperti `Map` JS.
    cache: IndexMap<String, Entry>,
    connected: bool,
    last_message_at: f64,
}

static STATE: Lazy<Mutex<State>> = Lazy::new(|| Mutex::new(State::default()));
static STARTED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as f64
}

fn norm_code(s: &str) -> String {
    s.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect()
}

fn handle_message(text: &str) {
    let Ok(msg) = serde_json::from_str::<Value>(text) else { return };
    let mut st = STATE.lock().unwrap();
    st.last_message_at = now_ms();
    let data = msg.get("data");
    let list = match data {
        Some(Value::Array(a)) => a.as_slice(),
        _ => js::arr_or_empty(js::get(data, "trains")),
    };
    for t in list {
        let num = ["trainNumber", "trainId", "train_number"]
            .iter()
            .map(|k| t.get(*k))
            .find(|v| js::truthy(*v))
            .flatten();
        let pos = ["averagePosition", "position"].iter().map(|k| t.get(*k)).find(|v| js::truthy(*v)).flatten();
        let (Some(num), Some(pos)) = (num, pos) else { continue };
        let (Some(lat), Some(lng)) = (nn(pos.get("lat")), nn(pos.get("lng"))) else { continue };
        let code = js::to_string(Some(num));
        let entry = Entry {
            lat: lat.clone(),
            lng: lng.clone(),
            speed: nn(t.get("averageSpeed")).cloned().unwrap_or(Value::Null),
            ts: now_ms(),
            code: code.clone(),
        };
        st.cache.insert(norm_code(&code), entry);
    }
}

async fn run_ws() {
    let mut tries: u64 = 0;
    loop {
        if let Ok((ws, _)) = tokio_tungstenite::connect_async(WS_URL).await {
            STATE.lock().unwrap().connected = true;
            tries = 0;
            let (mut tx, mut rx) = ws.split();
            let mut ping = tokio::time::interval_at(
                tokio::time::Instant::now() + Duration::from_secs(30),
                Duration::from_secs(30),
            );
            loop {
                tokio::select! {
                    msg = rx.next() => match msg {
                        Some(Ok(Message::Text(t))) => handle_message(t.as_str()),
                        Some(Ok(_)) => {}
                        _ => break,
                    },
                    _ = ping.tick() => {
                        // gagal kirim diabaikan; putusnya koneksi terdeteksi dari rx
                        let _ = tx.send(Message::text(r#"{"type":"ping","data":{}}"#)).await;
                    }
                }
            }
        }
        STATE.lock().unwrap().connected = false;
        tries += 1;
        tokio::time::sleep(Duration::from_millis((4000 * tries).min(60000))).await;
    }
}

pub fn ensure_live_feed() {
    if !STARTED.swap(true, Ordering::SeqCst) {
        tokio::spawn(run_ws());
    }
}

fn live_status(st: &State) -> Value {
    json!({
        "connected": st.connected,
        "trains_cached": st.cache.len(),
        "last_message_seconds_ago": if st.last_message_at > 0.0 {
            js::num(js::round((now_ms() - st.last_message_at) / 1000.0))
        } else {
            Value::Null
        },
    })
}

fn join_schedule(e: &Entry) -> Value {
    let norm = norm_code(&e.code);
    let mut name = Value::Null;
    let mut relation = Value::Null;
    // indeks kereta tidak tersedia: tetap kembalikan posisi
    if let Ok(all) = load_trains() {
        if let Some(hit) = all.iter().find(|t| norm_code(&js::to_string(t.get("code"))) == norm) {
            name = hit.get("name").cloned().unwrap_or(Value::Null);
            relation = hit.get("relation").cloned().unwrap_or(Value::Null);
        }
    }
    let mut o = Obj::new();
    o.insert("code".into(), json!(e.code));
    o.insert("name".into(), name);
    o.insert("relation".into(), relation);
    o.insert("lat".into(), e.lat.clone());
    o.insert("lng".into(), e.lng.clone());
    o.insert("speed_kmh".into(), e.speed.clone());
    let ts = Utc.timestamp_millis_opt(e.ts as i64).unwrap();
    o.insert(
        "updated_at".into(),
        json!(ts.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
    );
    o.insert("updated_seconds_ago".into(), js::num(js::round((now_ms() - e.ts) / 1000.0)));
    Value::Object(o)
}

/// Entri segar (<10 menit), terbaru dulu; entri basi dibuang dari cache.
fn fresh_entries(st: &mut State) -> Vec<&Entry> {
    let now = now_ms();
    st.cache.retain(|_, e| now - e.ts <= STALE_MS);
    let mut out: Vec<&Entry> = st.cache.values().collect();
    out.sort_by(|a, b| b.ts.partial_cmp(&a.ts).unwrap_or(std::cmp::Ordering::Equal));
    out
}

pub fn get_live_trains(query: Option<&str>, limit: f64) -> Value {
    ensure_live_feed();
    let q = js::lower(js::trim(query.unwrap_or("")));
    let limit = limit.min(50.0).max(1.0) as usize;
    let mut st = STATE.lock().unwrap();
    let all: Vec<Value> = fresh_entries(&mut st).into_iter().map(join_schedule).collect();
    let filtered: Vec<Value> = if q.is_empty() {
        all
    } else {
        all.into_iter()
            .filter(|t| {
                let parts = [t.get("code"), nn(t.get("name")), nn(t.get("relation"))];
                js::lower(&js::join(&parts, " ")).contains(&q)
            })
            .collect()
    };
    json!({
        "live": st.connected || !filtered.is_empty(),
        "status": live_status(&st),
        "total": filtered.len(),
        "trains": filtered.iter().take(limit).collect::<Vec<_>>(),
        "note": "Posisi GPS live dari 168Railway (rata-rata posisi per kereta). Jadwal lengkap ada di search_trains/get_train.",
    })
}

pub fn get_live_train(code: &str) -> Value {
    ensure_live_feed();
    let norm = norm_code(code);
    let mut st = STATE.lock().unwrap();
    let found = fresh_entries(&mut st).into_iter().find(|e| norm_code(&e.code) == norm).map(join_schedule);
    match found {
        None => json!({
            "found": false,
            "code": code,
            "status": live_status(&st),
            "note": "Kereta tidak sedang melaporkan GPS (atau kode salah). Cek jadwalnya di get_train.",
        }),
        Some(t) => json!({ "found": true, "train": t, "status": live_status(&st) }),
    }
}
