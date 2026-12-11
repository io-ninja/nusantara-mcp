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

/// Polyline terenkode Google → [(lat, lon)]; `precision` 5 (Google, Mitrashare) atau 6 (MOTIS). None bila rusak.
pub fn decode_polyline(s: &str, precision: u32) -> Option<Vec<(f64, f64)>> {
    let scale = 10f64.powi(precision as i32);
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
        out.push((lat as f64 / scale, lon as f64 / scale));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::decode_polyline;

    #[test]
    fn polyline_google() {
        // contoh resmi Google: (38.5,-120.2) (40.7,-120.95) (43.252,-126.453)
        let p = decode_polyline("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5).unwrap();
        assert_eq!(p, vec![(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)]);
        assert!(decode_polyline("_p~iF~ps|U_", 5).is_none());
        assert_eq!(decode_polyline("", 5).unwrap(), vec![]);
        // presisi 6: string yang sama = nilai /10
        let p6 = decode_polyline("_p~iF~ps|U", 6).unwrap();
        assert_eq!(p6, vec![(3.85, -12.02)]);
    }
}
