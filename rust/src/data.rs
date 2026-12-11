//! Lokasi folder `data/`: dicari di `<exe>/../data`, `<exe>/data`, lalu
//! `<cwd>/data` (urutan yang sama dengan versi TS relatif ke `dist/`).

use serde_json::Value;
use std::path::PathBuf;

pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(here) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        dirs.push(here.join("..").join("data"));
        dirs.push(here.join("data"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("data"));
    }
    dirs
}

/// Baca + parse `data/<rel>` dari lokasi pertama yang berhasil.
pub fn load_json(rel: &str) -> Option<Value> {
    data_dirs().into_iter().find_map(|d| {
        let bytes = std::fs::read(d.join(rel)).ok()?;
        serde_json::from_slice(&bytes).ok()
    })
}
