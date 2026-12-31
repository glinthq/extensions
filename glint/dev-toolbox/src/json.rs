//! Change whitespace only. Reserializing a map could drop duplicate keys,
//! round a number or change an escape sequence.

use crate::{Error, MAX_OUTPUT, Problem, data};

pub(super) fn parse<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, Problem> {
    serde_json::from_str(input).map_err(|err| {
        // Its column counts bytes from one, and is zero before the first byte of a line.
        let lines = input
            .split_inclusive('\n')
            .take(err.line().saturating_sub(1));
        let at = lines.map(str::len).sum::<usize>() + err.column().saturating_sub(1);
        Problem::at(data::Error::Json(err), at)
    })
}

pub(super) fn layout(input: &str, pretty: bool) -> Result<String, Problem> {
    parse::<serde::de::IgnoredAny>(input)?;
    let mut out = String::with_capacity(input.len());
    let mut depth = 0_usize;
    let mut previous = "";
    for (_, token) in tokens(input) {
        if pretty {
            let closing = matches!(token, "]" | "}");
            let opening = matches!(previous, "[" | "{");
            if closing {
                depth = depth.saturating_sub(1);
            }
            if previous == ":" {
                out.push(' ');
            } else if previous == "," || opening != closing {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', 2 * depth));
            }
            if matches!(token, "[" | "{") {
                depth += 1;
            }
        }
        out.push_str(token);
        if out.len() > MAX_OUTPUT {
            return Err(Error::Large.into());
        }
        previous = token;
    }
    Ok(out)
}

// Only called on validated JSON. Each token comes with its byte. Quoted strings, including
// escaped quotes, stay whole.
pub(super) fn tokens(mut input: &str) -> impl Iterator<Item = (usize, &str)> {
    let size = input.len();
    std::iter::from_fn(move || {
        input = input.trim_ascii_start();
        let at = size - input.len();
        let len = match input.as_bytes().first()? {
            b'"' => {
                let mut chars = input.char_indices().skip(1);
                loop {
                    match chars.next()? {
                        (_, '\\') => {
                            chars.next()?;
                        }
                        (i, '"') => break i + 1,
                        _ => {}
                    }
                }
            }
            b'[' | b']' | b'{' | b'}' | b':' | b',' => 1,
            _ => input
                .find([',', ']', '}', ' ', '\n', '\t', '\r'])
                .unwrap_or(input.len()),
        };
        let (token, rest) = input.split_at(len);
        input = rest;
        Some((at, token))
    })
}
