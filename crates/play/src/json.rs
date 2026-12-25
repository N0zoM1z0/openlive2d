//! Reading the settings files.

use serde_json::Value;

use crate::Error;

pub fn parse(data: &[u8], what: &str) -> Result<Value, Error> {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    serde_json::from_slice(data).map_err(|e| Error(format!("{what}: {e}")))
}

/// A finite number.
pub fn number(v: &Value) -> Option<f32> {
    v.as_f64().map(|v| v as f32).filter(|v| v.is_finite())
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

/// A number that must be there.
pub fn need(v: &Value, key: &str, what: &str) -> Result<f32, Error> {
    number(&v[key]).ok_or_else(|| Error(format!("{what}: {key} is not a number")))
}

pub fn need_text(v: &Value, key: &str, what: &str) -> Result<String, Error> {
    text(&v[key]).ok_or_else(|| Error(format!("{what}: {key} is not text")))
}
