//! Geometri rute hasil `plan_trip`, disimpan di memori supaya peta Pantau
//! Mudik (djitm) bisa menggambar perjalanan yang sama persis dengan yang
//! dijelaskan agent: `plan_trip` memberi `rute_id` per perjalanan, agent
//! menulis penanda `[[rute:ID|Label]]`, djitm mengambil
//! `GET /rute/{id}` (GeoJSON) lewat proxy servernya.
//!
//! ID acak 96 bit (24 hex) karena asal perjalanan bisa berupa lokasi
//! pengguna; tanpa ID, geometri tidak bisa ditebak. Hanya di memori,
//! berlaku 2 jam, hilang saat restart.

use once_cell::sync::Lazy;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(2 * 3600);
const MAX: usize = 2000;

static STORE: Lazy<Mutex<HashMap<String, (Instant, Value)>>> = Lazy::new(|| Mutex::new(HashMap::new()));

fn new_id() -> String {
    let mut b = [0u8; 12];
    getrandom::fill(&mut b).expect("getrandom");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Simpan GeoJSON rute, kembalikan ID-nya.
pub fn save(geo: Value) -> String {
    let id = new_id();
    let mut s = STORE.lock().unwrap();
    s.retain(|_, (at, _)| at.elapsed() < TTL);
    if s.len() >= MAX {
        // penuh walau sudah dibersihkan: buang yang tertua
        if let Some(old) = s.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
            s.remove(&old);
        }
    }
    s.insert(id.clone(), (Instant::now(), geo));
    id
}

pub fn get(id: &str) -> Option<Value> {
    if !valid_id(id) {
        return None;
    }
    STORE.lock().unwrap().get(id).filter(|(at, _)| at.elapsed() < TTL).map(|(_, v)| v.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn simpan_ambil() {
        let id = save(json!({"type": "FeatureCollection", "features": []}));
        assert!(valid_id(&id));
        assert_eq!(get(&id).unwrap()["type"], "FeatureCollection");
        assert!(get("000000000000000000000000").is_none());
        assert!(get("../etc/passwd").is_none());
        assert!(!valid_id("ABCDEF000000000000000000"));
        assert_ne!(save(json!({})), id);
    }
}
