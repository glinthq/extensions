//! Use a mapping that keeps insertion order and rejects duplicate keys.
//! Check values before serialization so a missing TOML field or JSON null
//! cannot silently stand in for an unsupported value.

use granit_parser::{Event, Parser, ScalarStyle};
use toml::de::{DeTable, DeValue};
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
    #[error("Invalid YAML at line {}, column {}.", .0.marker().line(), .0.marker().col() + 1)]
    Scan(#[source] Box<granit_parser::ScanError>),
    #[error("Expand YAML aliases before converting the selection.")]
    Alias,
    #[error("The integer is outside the supported 64-bit range.")]
    Integer,
    #[error("The number is outside the range of double precision.")]
    FloatRange,
    #[error("Each YAML mapping key must be a string.")]
    Key,
    #[error("This YAML tag cannot be converted.")]
    Tag,
    #[error("Only finite numbers can be converted.")]
    Infinite,
    #[error("TOML requires an object or mapping at the top level.")]
    Root,
    #[error("TOML has no null value.")]
    Null,
    #[error("TOML integers must fit in a signed 64-bit number.")]
    TomlInteger,
    #[error("Invalid TOML integer. Expected a signed 64-bit number.")]
    ReadInteger(#[source] std::num::ParseIntError),
    #[error("Invalid TOML floating-point number.")]
    ReadFloat(#[source] std::num::ParseFloatError),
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
                check_number(token)?;
            }
            value
        }
        Format::Yaml => {
            check_yaml(input)?;
            yaml_serde::from_str(input).map_err(Error::Yaml)?
        }
        Format::Toml => {
            let table = DeTable::parse(input).map_err(Error::Toml)?;
            from_toml(DeValue::Table(table.into_inner()))?
        }
    };
    let mut budget = crate::MAX_OUTPUT;
    validate(&value, to, 0, &mut budget)?;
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

fn check_number(text: &str) -> Result<(), Error> {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (digits, base) = if let Some(digits) = unsigned.strip_prefix("0x") {
        (digits, 16)
    } else if let Some(digits) = unsigned.strip_prefix("0o") {
        (digits, 8)
    } else if let Some(digits) = unsigned.strip_prefix("0b") {
        (digits, 2)
    } else if unsigned.contains(['.', 'e', 'E']) {
        if let Ok(n) = text.parse::<f64>() {
            check_float(text, n)?;
        }
        return Ok(());
    } else if unsigned.starts_with('0') {
        // YAML treats plain values like 0012 as strings.
        return Ok(());
    } else {
        (unsigned, 10)
    };
    if !digits.is_empty() && digits.chars().all(|c| c.is_digit(base)) {
        let magnitude = u64::from_str_radix(digits, base).map_err(|_| Error::Integer)?;
        if text.starts_with('-') && magnitude > i64::MIN.unsigned_abs() {
            return Err(Error::Integer);
        }
    }
    Ok(())
}

fn check_float(text: &str, n: f64) -> Result<(), Error> {
    let mantissa = text.split_once(['e', 'E']).map_or(text, |(part, _)| part);
    if n.is_infinite() || (n == 0.0 && mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'))) {
        return Err(Error::FloatRange);
    }
    Ok(())
}

// Inspect syntax before the value parser expands aliases, discards URI tags
// and falls back to a float for very large integers. Quoted text stays text.
fn check_yaml(input: &str) -> Result<(), crate::Error> {
    for (index, event) in Parser::new_from_str(input).enumerate() {
        if index >= 200_000 {
            return Err(crate::Error::Large);
        }
        let (event, _) = event.map_err(|err| Error::Scan(Box::new(err)))?;
        match event {
            Event::Alias(_) => return Err(Error::Alias.into()),
            Event::Scalar(text, ScalarStyle::Plain, _, None) => check_number(&text)?,
            Event::Scalar(text, _, _, Some(tag)) => match tag.core_suffix() {
                Some("float") => {
                    if let Ok(n) = text.parse::<f64>() {
                        check_float(&text, n)?;
                    }
                }
                Some("int") => check_number(&text)?,
                Some("str" | "bool" | "null") => {}
                _ => return Err(Error::Tag.into()),
            },
            Event::MappingStart(_, _, Some(tag)) if tag.core_suffix() != Some("map") => {
                return Err(Error::Tag.into());
            }
            Event::SequenceStart(_, _, Some(tag)) if tag.core_suffix() != Some("seq") => {
                return Err(Error::Tag.into());
            }
            _ => {}
        }
    }
    Ok(())
}

// Bound the extra space needed for indentation and repeated TOML table paths
// before asking the serializer to allocate the result.
fn validate(
    value: &Value,
    to: Format,
    prefix: usize,
    budget: &mut usize,
) -> Result<(), crate::Error> {
    if to != Format::Toml || value.is_mapping() {
        *budget = budget.checked_sub(prefix).ok_or(crate::Error::Large)?;
    }
    let nested = if to == Format::Toml {
        prefix
    } else {
        prefix + 2
    };
    match value {
        Value::Tagged(_) => return Err(Error::Tag.into()),
        Value::Null if to == Format::Toml => return Err(Error::Null.into()),
        Value::Number(n) if !n.is_finite() => return Err(Error::Infinite.into()),
        Value::Number(n) if to == Format::Toml && n.is_u64() && !n.is_i64() => {
            return Err(Error::TomlInteger.into());
        }
        Value::Sequence(items) => {
            for item in items {
                validate(item, to, nested, budget)?;
            }
        }
        Value::Mapping(map) => {
            for (key, item) in map {
                let Value::String(key) = key else {
                    return Err(Error::Key.into());
                };
                let next = if to == Format::Toml {
                    prefix + table_key_size(key) + 1
                } else {
                    nested
                };
                validate(item, to, next, budget)?;
            }
        }
        _ => {}
    }
    Ok(())
}

// Allow for quotes and the longest escape a control character can need.
fn table_key_size(key: &str) -> usize {
    2 + key
        .chars()
        .map(|c| match c {
            '"' | '\\' => 2,
            c if c.is_control() => 6,
            _ => c.len_utf8(),
        })
        .sum::<usize>()
}

// Reading parsed values directly keeps a user's table fields distinct from
// the private field that TOML dates use when they travel through Serde.
fn from_toml(value: DeValue<'_>) -> Result<Value, Error> {
    Ok(match value {
        DeValue::String(s) => Value::String(s.into_owned()),
        DeValue::Integer(n) => {
            let n = i64::from_str_radix(n.as_str(), n.radix()).map_err(Error::ReadInteger)?;
            Value::Number(n.into())
        }
        DeValue::Float(n) => {
            let text = n.as_str();
            let n = text.parse::<f64>().map_err(Error::ReadFloat)?;
            if n.is_finite() {
                check_float(text, n)?;
            }
            Value::Number(n.into())
        }
        DeValue::Boolean(b) => Value::Bool(b),
        DeValue::Datetime(d) => Value::String(d.to_string()),
        DeValue::Array(items) => Value::Sequence(
            items
                .into_iter()
                .map(|item| from_toml(item.into_inner()))
                .collect::<Result<_, _>>()?,
        ),
        DeValue::Table(map) => {
            let mut output = yaml_serde::Mapping::new();
            for (key, item) in map {
                output.insert(
                    Value::String(key.into_inner().into_owned()),
                    from_toml(item.into_inner())?,
                );
            }
            Value::Mapping(output)
        }
    })
}
