//! Use a mapping that keeps insertion order and rejects duplicate keys.
//! Check values before serialization so a missing TOML field or JSON null
//! cannot silently stand in for an unsupported value.

use yaml_serde::Value;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Format {
    Json,
    Yaml,
    Toml,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error("Invalid JSON at line {}, column {}. Check syntax and duplicate keys.", .0.line(), .0.column())]
    Json(#[source] serde_json::Error),
    #[error("Invalid YAML{}. Check syntax, duplicate keys and document count.", yaml_location(.0))]
    Yaml(#[source] yaml_serde::Error),
    #[error("Invalid TOML{}. Check syntax and duplicate keys.", toml_location(.0))]
    Toml(#[source] toml::de::Error),
    #[error("The JSON integer is outside the supported 64-bit range.")]
    Integer,
    #[error("Each YAML mapping key must be a string.")]
    Key,
    #[error("Custom YAML tags cannot be converted.")]
    Tag,
    #[error("Only finite numbers can be converted.")]
    Infinite,
    #[error("TOML requires an object or mapping at the top level.")]
    Root,
    #[error("TOML has no null value.")]
    Null,
    #[error("TOML integers must fit in a signed 64-bit number.")]
    TomlInteger,
    #[error("Cannot write this value as TOML.")]
    WriteToml(#[source] toml::ser::Error),
    #[error("Cannot write this value as YAML.")]
    WriteYaml(#[source] yaml_serde::Error),
    #[error("Cannot write this value as JSON.")]
    WriteJson(#[source] serde_json::Error),
}

// The full parser errors can include lines from the selection in Glint's log.
fn yaml_location(error: &yaml_serde::Error) -> String {
    error
        .location()
        .map(|loc| format!(" at line {}, column {}", loc.line(), loc.column()))
        .unwrap_or_default()
}

fn toml_location(error: &toml::de::Error) -> String {
    error
        .span()
        .map(|span| format!(" at byte {}", span.start + 1))
        .unwrap_or_default()
}

pub(super) fn convert(input: &str, from: Format, to: Format) -> Result<String, crate::Error> {
    // A parsed document can take many times the size of the source in the guest.
    if input.len() > 1024 * 1024 {
        return Err(crate::Error::Large);
    }
    let value = match from {
        Format::Json => {
            let value = serde_json::from_str(input).map_err(Error::Json)?;
            // serde_json otherwise falls back to f64 when an integer overflows.
            for token in crate::json::tokens(input) {
                if matches!(token.as_bytes().first(), Some(b'-' | b'0'..=b'9'))
                    && !token.contains(['.', 'e', 'E'])
                    && token.parse::<i64>().is_err()
                    && token.parse::<u64>().is_err()
                {
                    return Err(Error::Integer.into());
                }
            }
            value
        }
        Format::Yaml => yaml_serde::from_str(input).map_err(Error::Yaml)?,
        Format::Toml => from_toml(toml::Value::Table(input.parse().map_err(Error::Toml)?)),
    };
    validate(&value, to)?;
    Ok(match to {
        Format::Json => serde_json::to_string_pretty(&value).map_err(Error::WriteJson)?,
        // A trailing newline can be part of the last YAML block scalar.
        Format::Yaml => yaml_serde::to_string(&value).map_err(Error::WriteYaml)?,
        Format::Toml => {
            if !value.is_mapping() {
                return Err(Error::Root.into());
            }
            toml::to_string(&value).map_err(Error::WriteToml)?
        }
    })
}

fn validate(value: &Value, to: Format) -> Result<(), Error> {
    match value {
        Value::Tagged(_) => return Err(Error::Tag),
        Value::Null if to == Format::Toml => return Err(Error::Null),
        Value::Number(n) if !n.is_finite() => return Err(Error::Infinite),
        Value::Number(n) if to == Format::Toml && n.is_u64() && !n.is_i64() => {
            return Err(Error::TomlInteger);
        }
        Value::Sequence(items) => {
            for item in items {
                validate(item, to)?;
            }
        }
        Value::Mapping(map) => {
            for (key, item) in map {
                if !matches!(key, Value::String(_)) {
                    return Err(Error::Key);
                }
                validate(item, to)?;
            }
        }
        _ => {}
    }
    Ok(())
}

// TOML's Serde form represents a date as a private table. The other formats
// should see the date as text, including when it is nested inside an array.
fn from_toml(value: toml::Value) -> Value {
    match value {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(n) => Value::Number(n.into()),
        toml::Value::Float(n) => Value::Number(n.into()),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(items) => Value::Sequence(items.into_iter().map(from_toml).collect()),
        toml::Value::Table(map) => Value::Mapping(
            map.into_iter()
                .map(|(key, value)| (Value::String(key), from_toml(value)))
                .collect(),
        ),
    }
}
