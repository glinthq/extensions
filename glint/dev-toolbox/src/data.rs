//! Use a mapping that keeps insertion order and rejects duplicate keys.
//! Check values before serialization so a missing TOML field or JSON null
//! cannot silently stand in for an unsupported value.

use crate::Problem;
use granit_parser::{Event, Parser, ScalarStyle};
use serde::{Serialize, Serializer};
use std::collections::HashSet;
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
    #[error("Invalid JSON. Check syntax and duplicate keys.")]
    Json(#[source] serde_json::Error),
    #[error("Invalid YAML. Check syntax.")]
    Yaml(#[source] yaml_serde::Error),
    #[error("Invalid TOML. Check syntax and duplicate keys.")]
    Toml(#[source] toml::de::Error),
    #[error("Invalid YAML. Check syntax.")]
    Scan(#[source] Box<granit_parser::ScanError>),
    #[error("This key is already in the same YAML mapping.")]
    Duplicate,
    #[error("Select one YAML document at a time.")]
    Documents,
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

// The errors above say nothing of what the parsers found: that can be a line of the selection,
// and Glint keeps the text of an error in its log.
pub(super) fn convert(input: &str, from: Format, to: Format) -> Result<String, Problem> {
    // A parsed document can take many times the size of the source in the guest.
    if input.len() > 1024 * 1024 {
        return Err(crate::Error::Large.into());
    }
    let value = match from {
        Format::Json => {
            let value = crate::json::parse(input)?;
            // serde_json otherwise falls back to f64 when an integer overflows.
            for (at, token) in crate::json::tokens(input) {
                check_number(token).map_err(|err| Problem::at(err, at))?;
            }
            value
        }
        Format::Yaml => {
            check_yaml(input)?;
            yaml_serde::from_str(input).map_err(|err| match duplicate_key(input) {
                // The parser itself points at the start of the whole mapping.
                Some(at) => Problem::at(Error::Duplicate, at),
                None => {
                    let at = err.location().map(|loc| loc.index());
                    Problem::at(Error::Yaml(err), at)
                }
            })?
        }
        Format::Toml => {
            let table = DeTable::parse(input).map_err(|err| {
                let at = err.span().map(|span| span.start);
                Problem::at(Error::Toml(err), at)
            })?;
            from_toml(DeValue::Table(table.into_inner()), 0)?
        }
    };
    let mut budget = crate::MAX_OUTPUT;
    let mut nodes = 0;
    validate(&value, to, 0, &mut budget, &mut nodes).map_err(|error| {
        let at = match error {
            crate::Error::Large => None,
            _ => node_place(input, from, nodes),
        };
        Problem { error, at }
    })?;
    Ok(match to {
        Format::Json => serde_json::to_string_pretty(&value).map_err(Error::WriteJson)?,
        Format::Yaml => write_yaml(&value).map_err(Error::WriteYaml)?,
        Format::Toml => {
            if !value.is_mapping() {
                return Err(Error::Root.into());
            }
            toml::to_string(&value).map_err(Error::WriteToml)?
        }
    })
}

/// The byte of the last of the first `nodes` keys and values in the source. Both readers keep
/// the order of the source, so a value is found by its number.
fn node_place(input: &str, from: Format, nodes: usize) -> Option<usize> {
    let last = nodes.checked_sub(1)?;
    match from {
        Format::Json => crate::json::tokens(input)
            .filter(|(_, token)| !matches!(*token, "]" | "}" | ":" | ","))
            .nth(last)
            .map(|(at, _)| at),
        Format::Yaml => Parser::new_from_str(input)
            .filter_map(Result::ok)
            .filter(|(event, _)| is_node(event))
            .nth(last)
            .and_then(|(_, span)| span.start.byte_offset()),
        Format::Toml => None,
    }
}

fn is_node(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::Scalar(..) | Event::SequenceStart(..) | Event::MappingStart(..)
    )
}

/// The byte of the first key that its YAML mapping has already.
fn duplicate_key(input: &str) -> Option<usize> {
    // The open collections: a mapping has its keys so far and whether a key comes next.
    let mut open: Vec<Option<(HashSet<String>, bool)>> = Vec::new();
    for (event, span) in Parser::new_from_str(input).filter_map(Result::ok) {
        if is_node(&event)
            && let Some(Some((keys, is_key))) = open.last_mut()
        {
            if *is_key
                && let Event::Scalar(text, ..) = &event
                && !keys.insert(text.to_string())
            {
                return span.start.byte_offset();
            }
            *is_key = !*is_key;
        }
        match event {
            Event::SequenceStart(..) => open.push(None),
            Event::MappingStart(..) => open.push(Some((HashSet::new(), true))),
            Event::SequenceEnd | Event::MappingEnd => {
                open.pop();
            }
            _ => {}
        }
    }
    None
}

fn write_yaml(value: &Value) -> Result<String, yaml_serde::Error> {
    // The writer has no way to ask for quotes. Two characters the data does not have stand for
    // a quote and for a space inside quotes until the text is ready.
    let mut free = ('\u{e000}'..='\u{f8ff}').filter(|c| !has_char(value, *c));
    let (Some(quote), Some(space)) = (free.next(), free.next()) else {
        return yaml_serde::to_string(value);
    };
    let text = yaml_serde::to_string(&Quoted {
        value,
        quote,
        space,
    })?;
    Ok(text.replace(quote, "'").replace(space, " "))
}

fn has_char(value: &Value, c: char) -> bool {
    match value {
        Value::String(text) => text.contains(c),
        Value::Sequence(items) => items.iter().any(|item| has_char(item, c)),
        Value::Mapping(map) => map.iter().any(|(k, v)| has_char(k, c) || has_char(v, c)),
        _ => false,
    }
}

/// A value with quotes around the strings that readers of YAML 1.1 take for something else.
struct Quoted<'a> {
    value: &'a Value,
    quote: char,
    space: char,
}

impl Serialize for Quoted<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Self { quote, space, .. } = *self;
        let quoted = |value| Quoted {
            value,
            quote,
            space,
        };
        match self.value {
            Value::String(text) if is_yaml_1_1_value(text) => {
                let text = text.replace(' ', space.encode_utf8(&mut [0; 4]));
                serializer.serialize_str(&format!("{quote}{text}{quote}"))
            }
            Value::Sequence(items) => serializer.collect_seq(items.iter().map(quoted)),
            Value::Mapping(map) => {
                serializer.collect_map(map.iter().map(|(k, v)| (quoted(k), quoted(v))))
            }
            value => value.serialize(serializer),
        }
    }
}

/// PyYAML, Ruby and others still read YAML 1.1. To them `no` is false, `12:30` is 750, `1_000`
/// is a number and `2026-12-31` a date. The short commit `9e58369` is infinity in YAML 1.2 too,
/// and the writer quotes only numbers that fit. None of these strings has a quote or a line end
/// of its own.
fn is_yaml_1_1_value(text: &str) -> bool {
    const WORDS: [&str; 8] = ["y", "n", "yes", "no", "on", "off", "=", "<<"];
    let digit = |c: char| c.is_ascii_digit();
    let is_number = text.contains(digit)
        && text
            .chars()
            .all(|c| c.is_ascii_hexdigit() || "xo_,:.+-".contains(c))
        && (text.starts_with(['-', '+', '.'])
            || text.starts_with(digit) && text.contains(['_', ',', ':'])
            || text.parse::<f64>().is_ok());
    let is_date = text.trim_start_matches(digit).starts_with('-')
        && text.find('-') == Some(4)
        && text.chars().all(|c| digit(c) || "TtZz:.+- ".contains(c));
    is_number || is_date || WORDS.iter().any(|word| text.eq_ignore_ascii_case(word))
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
fn check_yaml(input: &str) -> Result<(), Problem> {
    let mut documents = 0;
    for (index, event) in Parser::new_from_str(input).enumerate() {
        if index >= 200_000 {
            return Err(crate::Error::Large.into());
        }
        let (event, span) = event.map_err(|err| {
            let at = err.marker().byte_offset();
            Problem::at(Error::Scan(Box::new(err)), at)
        })?;
        documents += usize::from(matches!(event, Event::DocumentStart(..)));
        let checked = if documents > 1 {
            Err(Error::Documents)
        } else {
            check_event(&event)
        };
        checked.map_err(|err| {
            let start = span.tag_start().unwrap_or(span.start);
            Problem::at(err, start.byte_offset())
        })?;
    }
    Ok(())
}

fn check_event(event: &Event<'_>) -> Result<(), Error> {
    match event {
        Event::Alias(_) => Err(Error::Alias),
        Event::Scalar(text, ScalarStyle::Plain, _, None) => check_number(text),
        Event::Scalar(text, _, _, Some(tag)) => match tag.core_suffix() {
            Some("float") => match text.parse::<f64>() {
                Ok(n) => check_float(text, n),
                Err(_) => Ok(()),
            },
            Some("int") => check_number(text),
            Some("str" | "bool" | "null") => Ok(()),
            _ => Err(Error::Tag),
        },
        Event::MappingStart(_, _, Some(tag)) if tag.core_suffix() != Some("map") => Err(Error::Tag),
        Event::SequenceStart(_, _, Some(tag)) if tag.core_suffix() != Some("seq") => {
            Err(Error::Tag)
        }
        _ => Ok(()),
    }
}

// Bound the extra space needed for indentation and repeated TOML table paths
// before asking the serializer to allocate the result. `nodes` counts the keys and values
// seen, so that after an error it says which one was refused.
fn validate(
    value: &Value,
    to: Format,
    prefix: usize,
    budget: &mut usize,
    nodes: &mut usize,
) -> Result<(), crate::Error> {
    *nodes += 1;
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
                validate(item, to, nested, budget, nodes)?;
            }
        }
        Value::Mapping(map) => {
            for (key, item) in map {
                *nodes += 1;
                let Value::String(key) = key else {
                    return Err(Error::Key.into());
                };
                let next = if to == Format::Toml {
                    prefix + table_key_size(key) + 1
                } else {
                    nested
                };
                validate(item, to, next, budget, nodes)?;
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
fn from_toml(value: DeValue<'_>, at: usize) -> Result<Value, Problem> {
    Ok(match value {
        DeValue::String(s) => Value::String(s.into_owned()),
        DeValue::Integer(n) => {
            let n = i64::from_str_radix(n.as_str(), n.radix())
                .map_err(|err| Problem::at(Error::ReadInteger(err), at))?;
            Value::Number(n.into())
        }
        DeValue::Float(n) => {
            let text = n.as_str();
            let n = text
                .parse::<f64>()
                .map_err(|err| Problem::at(Error::ReadFloat(err), at))?;
            if text.contains(['i', 'n']) {
                return Err(Problem::at(Error::Infinite, at));
            }
            check_float(text, n).map_err(|err| Problem::at(err, at))?;
            Value::Number(n.into())
        }
        DeValue::Boolean(b) => Value::Bool(b),
        DeValue::Datetime(d) => Value::String(d.to_string()),
        DeValue::Array(items) => Value::Sequence(
            items
                .into_iter()
                .map(|item| {
                    let at = item.span().start;
                    from_toml(item.into_inner(), at)
                })
                .collect::<Result<_, _>>()?,
        ),
        DeValue::Table(map) => {
            let mut output = yaml_serde::Mapping::new();
            for (key, item) in map {
                let at = item.span().start;
                output.insert(
                    Value::String(key.into_inner().into_owned()),
                    from_toml(item.into_inner(), at)?,
                );
            }
            Value::Mapping(output)
        }
    })
}
