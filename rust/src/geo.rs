//! Jarak haversine. Memakai `libm` (turunan fdlibm, sama dengan basis
//! `Math.sin/cos/asin` di V8) dan urutan operasi yang sama dengan TS supaya
//! hasil pembulatannya identik.

use std::f64::consts::PI;

pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6371.0;
    let d_lat = ((lat2 - lat1) * PI) / 180.0;
    let d_lon = ((lon2 - lon1) * PI) / 180.0;
    let s1 = libm::sin(d_lat / 2.0);
    let s2 = libm::sin(d_lon / 2.0);
    // sin(dLat/2)**2 + cos(lat1) * cos(lat2) * sin(dLon/2)**2
    let a = s1 * s1 + libm::cos((lat1 * PI) / 180.0) * libm::cos((lat2 * PI) / 180.0) * (s2 * s2);
    2.0 * r * libm::asin(a.sqrt())
}
