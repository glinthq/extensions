//! Dev Toolbox uses Glint's command palette and edits only the selected text.
//! For example, dev-toolbox.formatJson formats all nonempty selections in one edit.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod ansi;
mod data;
mod json;

#[cfg(test)]
mod tests;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use glint_extension_api::{Document, Extension, TextEdit, host};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

struct DevToolbox;

impl Extension for DevToolbox {
    fn run_command(id: String, _args: String) -> Result<(), String> {
        let doc = host::active_document().ok_or("Open a text document and select some text.")?;
        let changes = edits(&id, &doc).map_err(|err| err.to_string())?;
        if changes.is_empty() {
            return Ok(());
        }
        host::apply_edits(&doc.path, &changes)
    }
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
    #[error("Selection {number} failed. {source}")]
    Selection {
        number: usize,
        #[source]
        source: Box<Error>,
    },
    #[error("Unknown Dev Toolbox command.")]
    Command,
    #[error("Invalid Base64. {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("The decoded bytes are not UTF-8 text. {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("Invalid URL escape at byte {0}. A % needs two hexadecimal digits.")]
    Url(usize),
    #[error("Invalid or incomplete ANSI escape sequence.")]
    Ansi,
    #[error(transparent)]
    Data(#[from] data::Error),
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
        let input = doc
            .text
            .get(offset(start)?..offset(end)?)
            .ok_or(Error::Range)?;
        input_left = input_left.checked_sub(input.len()).ok_or(Error::Large)?;
        let text = transform(id, input).map_err(|err| {
            if doc.selections.len() == 1 {
                err
            } else {
                Error::Selection {
                    number: index + 1,
                    source: Box::new(err),
                }
            }
        })?;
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

const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

fn transform(id: &str, input: &str) -> Result<String, Error> {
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
            let bytes: Vec<_> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
            let decoded = STANDARD.decode(bytes)?;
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
                    return Err(Error::Url(index + 1));
                }
            }
            Ok(percent_decode_str(input).decode_utf8()?.into_owned())
        }
        "dev-toolbox.stripAnsi" => ansi::strip(input),
        _ => Err(Error::Command),
    }
}
