//! Validasi argumen tool terhadap `inputSchema` (subset yang dipakai di sini:
//! string/number/integer/boolean, enum, minimum/maximum, minLength/maxLength,
//! required). Pesan error meniru zod v4 di SDK TS, mis.
//! `Input validation error: Invalid arguments for tool get_ships: zoom: Too big: expected number to be <=12`.
//! Key yang tidak dikenal dibuang (perilaku default `z.object`).

use crate::js::{self, Obj};
use serde_json::Value;

const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

fn received(v: Option<&Value>) -> &'static str {
    match v {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn check(prop: &Value, v: Option<&Value>, issues: &mut Vec<String>) {
    let n2s = |x: &Value| js::to_string(Some(x));
    if let Some(options) = prop.get("enum").and_then(|e| e.as_array()) {
        if !v.is_some_and(|v| options.contains(v)) {
            let list: Vec<String> = options.iter().map(js::stringify).collect();
            issues.push(format!("Invalid option: expected one of {}", list.join("|")));
        }
        return;
    }
    let ty = prop.get("type").and_then(|t| t.as_str()).unwrap_or("");
    match (ty, v) {
        ("string", Some(Value::String(s))) => {
            let len = s.encode_utf16().count() as f64;
            if let Some(min) = prop.get("minLength") {
                if len < js::to_number(Some(min)) {
                    issues.push(format!("Too small: expected string to have >={} characters", n2s(min)));
                }
            }
            if let Some(max) = prop.get("maxLength") {
                if len > js::to_number(Some(max)) {
                    issues.push(format!("Too big: expected string to have <={} characters", n2s(max)));
                }
            }
        }
        ("boolean", Some(Value::Bool(_))) => {}
        ("number" | "integer", Some(Value::Number(n))) => {
            let x = js::value_f64(n);
            if ty == "integer" {
                if x.fract() != 0.0 {
                    issues.push("Invalid input: expected int, received number".into());
                    return;
                }
                if x > MAX_SAFE {
                    issues.push("Too big: expected int to be <=9007199254740991".into());
                } else if x < -MAX_SAFE {
                    issues.push("Too small: expected int to be >=-9007199254740991".into());
                }
            }
            if let Some(min) = prop.get("minimum") {
                if x < js::to_number(Some(min)) {
                    issues.push(format!("Too small: expected number to be >={}", n2s(min)));
                }
            }
            if let Some(max) = prop.get("maximum") {
                if x > js::to_number(Some(max)) {
                    issues.push(format!("Too big: expected number to be <={}", n2s(max)));
                }
            }
        }
        _ => {
            let expected = if ty == "integer" { "number" } else { ty };
            issues.push(format!("Invalid input: expected {expected}, received {}", received(v)));
        }
    }
}

/// Validasi + buang key asing. `Err` berisi pesan untuk hasil tool `isError`.
pub fn validate(tool: &str, schema: &Value, args: &Obj) -> Result<Obj, String> {
    let empty = Obj::new();
    let props = schema.get("properties").and_then(|p| p.as_object()).unwrap_or(&empty);
    let required: Vec<&str> = schema
        .get("required")
        .and_then(|r| r.as_array())
        .map(|r| r.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    let mut issues = Vec::new();
    let mut out = Obj::new();
    for (name, prop) in props {
        let v = args.get(name);
        if v.is_none() && !required.contains(&name.as_str()) {
            continue;
        }
        let mut field_issues = Vec::new();
        check(prop, v, &mut field_issues);
        if field_issues.is_empty() {
            if let Some(v) = v {
                out.insert(name.clone(), v.clone());
            }
        }
        issues.extend(field_issues.into_iter().map(|m| format!("{name}: {m}")));
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(format!("Input validation error: Invalid arguments for tool {tool}: {}", issues.join(", ")))
    }
}
