//! Semantik JavaScript yang dibutuhkan supaya keluaran tool identik dengan
//! versi TypeScript: `JSON.stringify` (format angka + urutan key), `String()`,
//! truthy/nullish (`||` / `??`), `Number()`, `toFixed`, `Math.round`, `trim`.
//!
//! Nilai JSON memakai `serde_json::Value` dengan fitur `preserve_order`,
//! sehingga urutan key mengikuti urutan penyisipan seperti objek JS.
//! `None` (Option) dipakai sebagai padanan `undefined`.

use serde_json::{Map, Value};
use std::fmt::Write as _;

pub type Obj = Map<String, Value>;

// ---------- angka ----------

/// `Number.prototype.toString()` / `String(n)` (ECMAScript Number::toString).
pub fn num_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x < 0.0 {
        return format!("-{}", num_to_string(-x));
    }
    // Digit terpendek yang round-trip + eksponen, dari formatter Rust.
    let e = format!("{x:e}");
    let (mant, exp) = e.split_once('e').unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().unwrap() + 1;
    if k <= n && n <= 21 {
        let mut s = digits;
        s.extend(std::iter::repeat_n('0', (n - k) as usize));
        s
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{}", "0".repeat((-n) as usize), digits)
    } else {
        let sign = if n - 1 < 0 { '-' } else { '+' };
        let first = &digits[..1];
        let rest = &digits[1..];
        if rest.is_empty() {
            format!("{first}e{sign}{}", (n - 1).abs())
        } else {
            format!("{first}.{rest}e{sign}{}", (n - 1).abs())
        }
    }
}

/// `Math.round`: pembulatan ke bilangan bulat terdekat, seri ke arah +∞.
pub fn round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// `Number.prototype.toFixed(digits)`.
pub fn to_fixed(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.abs() >= 1e21 {
        return num_to_string(x);
    }
    if x < 0.0 {
        return format!("-{}", to_fixed(-x, digits));
    }
    // Ekspansi desimal eksak (f64 punya paling banyak 1074 digit pecahan),
    // lalu bulatkan setengah-ke-atas seperti spesifikasi toFixed.
    let exact = format!("{:.1074}", x.abs()); // abs: -0 dicetak "0" seperti JS
    let (int_part, frac) = exact.split_once('.').unwrap();
    let mut buf: Vec<u8> = int_part.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes()[digits] >= b'5' {
        let mut i = buf.len();
        loop {
            if i == 0 {
                buf.insert(0, b'1');
                break;
            }
            i -= 1;
            if buf[i] == b'9' {
                buf[i] = b'0';
            } else {
                buf[i] += 1;
                break;
            }
        }
    }
    let s = String::from_utf8(buf).unwrap();
    let split = s.len() - digits;
    if digits == 0 {
        s
    } else {
        format!("{}.{}", &s[..split], &s[split..])
    }
}

/// Spasi menurut JS (`WhiteSpace` + `LineTerminator`), dipakai `trim()` dan `Number()`.
pub fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\u{9}' | '\u{A}' | '\u{B}' | '\u{C}' | '\u{D}' | ' ' | '\u{A0}' | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

/// `String.prototype.trim()`.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

/// `Number(string)`.
pub fn str_to_number(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    let b = t.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        let radix = match b[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix != 0 {
            let mut v = 0f64;
            for c in t[2..].chars() {
                match c.to_digit(radix) {
                    Some(d) => v = v * radix as f64 + d as f64,
                    None => return f64::NAN,
                }
            }
            return v;
        }
    }
    // StrDecimalLiteral: [+-]? (digits [. digits?] | . digits) ([eE][+-]?digits)?
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - fs;
    }
    if int_digits + frac_digits == 0 {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let es = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == es {
            return f64::NAN;
        }
    }
    if i != b.len() {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

pub fn value_f64(n: &serde_json::Number) -> f64 {
    n.as_f64().unwrap_or(f64::NAN)
}

/// `Number(v)` untuk nilai JSON (`undefined` → NaN, `null` → 0).
pub fn to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => *b as i32 as f64,
        Some(Value::Number(n)) => value_f64(n),
        Some(Value::String(s)) => str_to_number(s),
        Some(a @ Value::Array(_)) => str_to_number(&to_string(Some(a))),
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// Angka JS sebagai nilai JSON. Bilangan bulat aman disimpan sebagai integer.
pub fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0 {
        Value::from(x as i64)
    } else {
        serde_json::Number::from_f64(x).map(Value::Number).unwrap_or(Value::Null)
    }
}

// ---------- String() / truthy / nullish ----------

/// `String(v)`.
pub fn to_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => num_to_string(value_f64(n)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().map(join_part).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// Elemen untuk `Array.prototype.join` (null/undefined → "").
pub fn join_part(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        _ => to_string(Some(v)),
    }
}

/// `[a, b, ...].join(sep)` untuk nilai yang mungkin `undefined`.
pub fn join(parts: &[Option<&Value>], sep: &str) -> String {
    parts
        .iter()
        .map(|p| p.map(join_part).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(sep)
}

pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => {
            let f = value_f64(n);
            f != 0.0 && !f.is_nan()
        }
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `v` bila bukan null/undefined (untuk rantai `a ?? b`).
pub fn nn(v: Option<&Value>) -> Option<&Value> {
    match v {
        None | Some(Value::Null) => None,
        x => x,
    }
}

/// Akses properti `obj.key` (`undefined` bila obj bukan objek atau key tidak ada).
pub fn get<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    v.and_then(|v| v.as_object()).and_then(|o| o.get(key))
}

/// Akses indeks `arr[i]`.
pub fn idx(v: Option<&Value>, i: usize) -> Option<&Value> {
    v.and_then(|v| v.as_array()).and_then(|a| a.get(i))
}

/// `Array.isArray(v) ? v : []` dalam bentuk slice.
pub fn arr(v: Option<&Value>) -> &[Value] {
    v.and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

/// `v ?? []` sebagai slice (bukan-array dianggap kosong).
pub fn arr_or_empty(v: Option<&Value>) -> &[Value] {
    arr(nn(v))
}

/// Sisipkan key bila nilainya bukan `undefined` (perilaku JSON.stringify).
pub fn put(o: &mut Obj, key: &str, v: Option<Value>) {
    if let Some(v) = v {
        o.insert(key.to_string(), v);
    }
}

/// Seperti `put`, tapi `undefined` menghapus key yang sudah ada (spread `{...a, k: undefined}`).
pub fn set_or_remove(o: &mut Obj, key: &str, v: Option<Value>) {
    match v {
        Some(v) => {
            o.insert(key.to_string(), v);
        }
        // Key tetap di posisinya tapi bernilai undefined, jadi tidak dicetak.
        None => {
            if let Some(x) = o.get_mut(key) {
                *x = undefined_marker();
            }
        }
    }
}

/// Penanda `undefined` di dalam objek: dilewati saat dicetak.
const UNDEF: &str = "\u{0}__js_undefined__\u{0}";
pub fn undefined_marker() -> Value {
    Value::String(UNDEF.into())
}
fn is_undefined(v: &Value) -> bool {
    matches!(v, Value::String(s) if s == UNDEF)
}

pub fn s(v: &str) -> Value {
    Value::String(v.to_string())
}

/// `String.prototype.toLowerCase()`.
pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Lowercase untuk nilai yang di JS dipanggil `.toLowerCase()`.
pub fn lower_v(v: Option<&Value>) -> String {
    lower(&to_string(v))
}

// ---------- urutan key objek JS ----------

/// Key "array index" (bilangan bulat kanonik < 2^32-1) didahulukan menaik di JS.
fn array_index(k: &str) -> Option<u32> {
    if k.is_empty() || (k.len() > 1 && k.starts_with('0')) || !k.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    k.parse::<u64>().ok().filter(|n| *n < 4_294_967_295).map(|n| n as u32)
}

/// `Object.keys(o)` dalam urutan JS.
pub fn keys(o: &Obj) -> Vec<&String> {
    let mut ints: Vec<(u32, &String)> = Vec::new();
    let mut rest: Vec<&String> = Vec::new();
    for (k, v) in o {
        if is_undefined(v) {
            continue;
        }
        match array_index(k) {
            Some(n) => ints.push((n, k)),
            None => rest.push(k),
        }
    }
    ints.sort_by_key(|(n, _)| *n);
    ints.into_iter().map(|(_, k)| k).chain(rest).collect()
}

// ---------- JSON.stringify ----------

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_num(out: &mut String, n: &serde_json::Number) {
    if let Some(i) = n.as_i64() {
        if i.unsigned_abs() <= 9_007_199_254_740_992 {
            let _ = write!(out, "{i}");
            return;
        }
    }
    let f = value_f64(n);
    if f.is_finite() {
        out.push_str(&num_to_string(f));
    } else {
        out.push_str("null");
    }
}

fn write_val(out: &mut String, v: &Value, indent: Option<usize>, depth: usize) {
    let nl = |out: &mut String, d: usize| {
        if let Some(w) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', w * d));
        }
    };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => write_num(out, n),
        Value::String(s) => {
            if is_undefined(v) {
                out.push_str("null");
            } else {
                write_str(out, s)
            }
        }
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                nl(out, depth + 1);
                write_val(out, x, indent, depth + 1);
            }
            nl(out, depth);
            out.push(']');
        }
        Value::Object(o) => {
            let ks = keys(o);
            if ks.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, k) in ks.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                nl(out, depth + 1);
                write_str(out, k);
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                write_val(out, &o[k.as_str()], indent, depth + 1);
            }
            nl(out, depth);
            out.push('}');
        }
    }
}

/// `JSON.stringify(v, null, 2)`.
pub fn stringify_pretty(v: &Value) -> String {
    let mut out = String::new();
    write_val(&mut out, v, Some(2), 0);
    out
}

/// `JSON.stringify(v)`.
pub fn stringify(v: &Value) -> String {
    let mut out = String::new();
    write_val(&mut out, v, None, 0);
    out
}

// ---------- error bergaya JS ----------

/// Error dengan `name` + `message` seperti objek Error JS (`String(e)` = "Name: message").
#[derive(Debug, Clone)]
pub struct JsError {
    pub name: &'static str,
    pub message: String,
}

impl JsError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { name: "Error", message: message.into() }
    }
    pub fn type_error(message: impl Into<String>) -> Self {
        Self { name: "TypeError", message: message.into() }
    }
}

impl std::fmt::Display for JsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.message)
    }
}

pub type JsResult<T> = Result<T, JsError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_to_string_matches_js() {
        let cases = [
            (1.0, "1"),
            (-0.0, "0"),
            (0.1, "0.1"),
            (123.456, "123.456"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (1e20, "100000000000000000000"),
            (1e-6, "0.000001"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (-11.5, "-11.5"),
            (9007199254740993.0, "9007199254740992"),
            (2.0583334, "2.0583334"),
        ];
        for (x, want) in cases {
            assert_eq!(num_to_string(x), want, "{x}");
        }
    }

    #[test]
    fn to_fixed_matches_js() {
        assert_eq!(to_fixed(0.03125, 4), "0.0313");
        assert_eq!(to_fixed(-0.03125, 4), "-0.0313");
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(-6.9667, 4), "-6.9667");
        assert_eq!(to_fixed(-0.0, 4), "0.0000");
        assert_eq!(to_fixed(9.99999, 4), "10.0000");
        assert_eq!(to_fixed(106.82345678, 4), "106.8235");
    }

    #[test]
    fn math_round_matches_js() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(0.49999999999999994), 0.0);
    }

    #[test]
    fn number_parse_matches_js() {
        assert_eq!(str_to_number(" -11 "), -11.0);
        assert_eq!(str_to_number(""), 0.0);
        assert_eq!(str_to_number("0x10"), 16.0);
        assert!(str_to_number("inf").is_nan());
        assert!(str_to_number("1,2").is_nan());
        assert_eq!(str_to_number("1."), 1.0);
        assert_eq!(str_to_number(".5e1"), 5.0);
    }

    #[test]
    fn stringify_orders_integer_keys_first() {
        let v: Value = serde_json::from_str(r#"{"b":1,"10":2,"a":[],"2":{},"x":1.0}"#).unwrap();
        assert_eq!(stringify(&v), r#"{"2":{},"10":2,"b":1,"a":[],"x":1}"#);
    }
}
