//! Dev Toolbox uses Glint's command palette and edits only the selected text.
//! For example, dev-toolbox.formatJson formats all nonempty selections in one edit.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod ansi;
mod data;
mod json;

#[cfg(test)]
mod tests;

use base64::{DecodeError, Engine as _, engine::general_purpose::STANDARD};
use glint_extension_api::{Document, Extension, Level, TextEdit, host};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

struct DevToolbox;

impl Extension for DevToolbox {
    fn run_command(id: String, _args: String) -> Result<(), String> {
        let Some(doc) = host::active_document() else {
            return hint("Open a text document and select some text.");
        };
        match edits(&id, &doc) {
            Ok(changes) if changes.is_empty() => Ok(()),
            Ok(changes) => host::apply_edits(&doc.path, &changes),
            Err(Error::Empty) => hint("Select some text first."),
            Err(err) => Err(err.to_string()),
        }
    }
}

// Glint reports a command's own error as a failure of the extension. Nothing failed here.
fn hint(text: &str) -> Result<(), String> {
    host::notify(Level::Info, text, &[]);
    Ok(())
}

glint_extension_api::register!(DevToolbox);

// The component shares its 256 MiB with the document, the parser and the outgoing batch.
const MAX_INPUT: usize = 8 * 1024 * 1024;
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("Select some text first.")]
    Empty,
    #[error("The selection is outside the document or overlaps another selection.")]
    Range,
    #[error("The selection or result is too large. Try a smaller selection.")]
    Large,
    #[error("Line {line}, column {column}. {source}")]
    Place {
        line: usize,
        column: usize,
        #[source]
        source: Box<Error>,
    },
    #[error("Selection {number} failed. {source}")]
    Selection {
        number: usize,
        #[source]
        source: Box<Error>,
    },
    #[error("Unknown Dev Toolbox command.")]
    Command,
    #[error("Invalid Base64. {}", base64_reason(.0))]
    Base64(#[source] DecodeError),
    #[error("The decoded bytes are not UTF-8 text.")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("Invalid URL escape. A % needs two hexadecimal digits.")]
    Url,
    #[error(transparent)]
    Data(#[from] data::Error),
}

fn base64_reason(error: &DecodeError) -> &'static str {
    match error {
        DecodeError::InvalidByte(..) => "This character cannot be here.",
        _ => "The end is cut off or its = padding is wrong.",
    }
}

/// An error in a selection and the byte of the selection it is about, when one is to blame.
/// The parsers count from the start of the selection. A person looks for a line of the document.
#[derive(Debug)]
struct Problem {
    error: Error,
    at: Option<usize>,
}

impl Problem {
    fn at(error: impl Into<Error>, at: impl Into<Option<usize>>) -> Self {
        Self {
            error: error.into(),
            at: at.into(),
        }
    }
}

impl<E: Into<Error>> From<E> for Problem {
    fn from(error: E) -> Self {
        Self::at(error, None)
    }
}

fn edits(id: &str, doc: &Document) -> Result<Vec<TextEdit>, Error> {
    // Glint supplies sorted byte ranges. Keep every offset relative to this snapshot.
    let mut changes = Vec::new();
    let mut previous_end = 0;
    let mut input_left = MAX_INPUT;
    let mut output_left = MAX_OUTPUT;
    for (index, &(anchor, head)) in doc.selections.iter().enumerate() {
        if anchor == head {
            continue;
        }
        let (start, end) = (anchor.min(head), anchor.max(head));
        if start < previous_end {
            return Err(Error::Range);
        }
        previous_end = end;
        let offset = |byte| usize::try_from(byte).map_err(|_| Error::Range);
        let (from, to) = (offset(start)?, offset(end)?);
        let input = doc.text.get(from..to).ok_or(Error::Range)?;
        input_left = input_left.checked_sub(input.len()).ok_or(Error::Large)?;
        let text = transform(id, input).map_err(|Problem { mut error, at }| {
            if let Some(at) = at {
                let (line, column) = place(&doc.text, from + at);
                error = Error::Place {
                    line,
                    column,
                    source: Box::new(error),
                };
            }
            if doc.selections.len() == 1 {
                error
            } else {
                Error::Selection {
                    number: index + 1,
                    source: Box::new(error),
                }
            }
        })?;
        let text = match id {
            "dev-toolbox.encodeBase64"
            | "dev-toolbox.encodeUrl"
            | "dev-toolbox.decodeUrl"
            | "dev-toolbox.stripAnsi" => text,
            _ => keep_lines(input, text, doc.text[to..].starts_with('\n')),
        };
        if text != input {
            output_left = output_left.checked_sub(text.len()).ok_or(Error::Large)?;
            changes.push(TextEdit { start, end, text });
        }
    }
    if previous_end == 0 {
        return Err(Error::Empty);
    }
    Ok(changes)
}

/// The line and the column of a byte of the text, both counted from one.
fn place(text: &str, byte: usize) -> (usize, usize) {
    let before = &text[..text.floor_char_boundary(byte)];
    let line = before.rfind('\n').map_or(0, |end| end + 1);
    (
        before.matches('\n').count() + 1,
        before[line..].chars().count() + 1,
    )
}

/// Selecting whole lines takes the last line end too. Without it in the result, the next line
/// of the document would continue the last line of the result. The same goes for a selection
/// that starts at the end of the line before.
fn keep_lines(input: &str, mut text: String, line_end_follows: bool) -> String {
    const SPACE: [char; 4] = [' ', '\t', '\n', '\r'];
    let body = input.trim_end_matches(SPACE);
    if let Some(end) = input[body.len()..].rfind('\n') {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&input[body.len() + end + 1..]);
    } else if line_end_follows && text.ends_with('\n') {
        // YAML and TOML end with a line end of their own.
        text.pop();
    }
    let indent = body.len() - body.trim_start_matches(SPACE).len();
    if let Some(end) = body[..indent].rfind('\n') {
        text.insert_str(0, &body[..=end]);
    }
    text
}

const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

fn transform(id: &str, input: &str) -> Result<String, Problem> {
    use data::Format::{Json, Toml, Yaml};
    match id {
        "dev-toolbox.formatJson" => json::layout(input, true),
        "dev-toolbox.minifyJson" => json::layout(input, false),
        "dev-toolbox.jsonToYaml" => data::convert(input, Json, Yaml),
        "dev-toolbox.jsonToToml" => data::convert(input, Json, Toml),
        "dev-toolbox.yamlToJson" => data::convert(input, Yaml, Json),
        "dev-toolbox.yamlToToml" => data::convert(input, Yaml, Toml),
        "dev-toolbox.tomlToJson" => data::convert(input, Toml, Json),
        "dev-toolbox.tomlToYaml" => data::convert(input, Toml, Yaml),
        "dev-toolbox.encodeBase64" => Ok(STANDARD.encode(input)),
        "dev-toolbox.decodeBase64" => {
            let bytes = || input.bytes().enumerate();
            let bytes = || bytes().filter(|(_, b)| !b.is_ascii_whitespace());
            let packed: Vec<_> = bytes().map(|(_, b)| b).collect();
            let decoded = STANDARD.decode(packed).map_err(|err| {
                let at = match err {
                    DecodeError::InvalidByte(n, _) | DecodeError::InvalidLastSymbol(n, _) => {
                        bytes().nth(n).map(|(at, _)| at)
                    }
                    _ => None,
                };
                Problem::at(Error::Base64(err), at)
            })?;
            String::from_utf8(decoded).map_err(|err| err.utf8_error().into())
        }
        "dev-toolbox.encodeUrl" => Ok(utf8_percent_encode(input, COMPONENT).to_string()),
        "dev-toolbox.decodeUrl" => {
            // The decoder would otherwise silently pass malformed escapes through.
            for (index, _) in input.match_indices('%') {
                if !input
                    .as_bytes()
                    .get(index + 1..index + 3)
                    .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
                {
                    return Err(Problem::at(Error::Url, index));
                }
            }
            Ok(percent_decode_str(input).decode_utf8()?.into_owned())
        }
        "dev-toolbox.stripAnsi" => Ok(ansi::strip(input)),
        _ => Err(Error::Command.into()),
    }
}
