//! Only the fonts available in the extension can be measured here.

use serde_json::Value;

pub fn number(family: &Value) -> Option<i64> {
    family.as_i64().filter(|n| (1..=10).contains(n))
}

pub fn value(font: i64) -> Value {
    Value::from(font)
}
