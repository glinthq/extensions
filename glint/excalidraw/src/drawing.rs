//! The picture of a drawing's text.

use std::borrow::Cow;
use std::fmt;

use excalidraw_render::{
    ColorMode, CompatibilityReport, DiagnosticCode, DiagnosticEffect, ErrorCode, OutputFormat,
    RenderRequest, Renderer, SceneDocument, SceneParseError,
};
use serde::de::IgnoredAny;
use unicode_normalization::UnicodeNormalization;

/// A drawing as an SVG that names its fonts and carries none.
#[derive(Debug)]
pub struct Drawing {
    pub svg: String,
    /// What is not drawn as Excalidraw would draw it, one line for each kind.
    pub differences: Vec<String>,
}

/// The canvas of a drawing with nothing on it, as wide and as high.
const EMPTY: (u32, u32) = (800, 600);

/// Draws `text`, the text of an `.excalidraw` file, on Excalidraw's light or `dark` canvas. An error
/// is a sentence for the person.
pub fn draw(text: &str, dark: bool) -> Result<Drawing, String> {
    // Some editors on Windows begin a file with this mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(empty(dark));
    }
    let scene =
        SceneDocument::parse(composed(text).as_bytes()).map_err(|error| why(text, &error))?;
    let mode = if dark {
        ColorMode::Dark
    } else {
        ColorMode::Light
    };
    let request = RenderRequest::builder(OutputFormat::Svg)
        .color_mode(mode)
        .build()
        .map_err(cannot)?;
    let (artifact, report) = Renderer::new()
        .render(&scene, &request)
        .map_err(cannot)?
        .into_parts();
    let svg = String::from_utf8(artifact.into_bytes()).map_err(cannot)?;
    Ok(Drawing {
        svg: with_room(svg),
        differences: differences(&report),
    })
}

/// The picture of a drawing with nothing on it is only the edge around nothing, 20 by 20: that is made
/// as large as [`EMPTY`], in the drawing's own color.
fn with_room(svg: String) -> String {
    let edge = r#"width="20" height="20""#;
    if !svg.contains(&format!(r#"viewBox="0 0 20 20" {edge}"#)) {
        return svg;
    }
    let (width, height) = EMPTY;
    svg.replacen("0 0 20 20", &format!("0 0 {width} {height}"), 1)
        .replacen(edge, &format!(r#"width="{width}" height="{height}""#), 2)
}

fn cannot(error: impl fmt::Display) -> String {
    format!("This drawing cannot be shown: {error}")
}

/// `text` with each letter whose mark is written apart, as macOS writes a file's name, as the one letter
/// that the fonts have. A browser does this as it draws. Only the letters beyond ASCII are looked at:
/// most of a drawing with a photo is the photo.
fn composed(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let mut whole = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.bytes().position(|byte| !byte.is_ascii()) {
        // The letter before may be the one the first mark belongs to. Not the end of an escape: a line
        // break is written `\n`, and the `n` of it is no letter.
        let is_letter = at > 0 && !ends_in_escape(&rest.as_bytes()[..at]);
        let (before, from) = rest.split_at(if is_letter { at - 1 } else { at });
        let skipped = at - before.len();
        let end = from
            .bytes()
            .skip(skipped)
            .position(|byte| byte.is_ascii())
            .map_or(from.len(), |length| skipped + length);
        let (letters, after) = from.split_at(end);
        whole.push_str(before);
        whole.extend(letters.nfc());
        rest = after;
    }
    whole.push_str(rest);
    Cow::Owned(whole)
}

/// Whether the JSON `text`, which is ASCII, ends in an escape such as `\n` or `\u0438`.
fn ends_in_escape(text: &[u8]) -> bool {
    let escapes_at = |place: usize| {
        let backslashes = text[..place]
            .iter()
            .rev()
            .take_while(|byte| **byte == b'\\');
        backslashes.count() % 2 == 1
    };
    let last = text.len().saturating_sub(1);
    escapes_at(last) || (text.len() > 5 && text[last - 4] == b'u' && escapes_at(last - 4))
}

/// What the person is told when `text` was not read as a drawing.
fn why(text: &str, error: &SceneParseError) -> String {
    let reason = match (error.code(), error.json_pointer()) {
        // The renderer says only that the JSON is broken, so this asks a parser that knows the line.
        (ErrorCode::SCENE_INVALID_JSON | ErrorCode::SCENE_INVALID_UTF8, _) => {
            match serde_json::from_str::<IgnoredAny>(text) {
                Err(broken) => broken.to_string(),
                Ok(_) => error.to_string(),
            }
        }
        (ErrorCode::SCENE_UNSUPPORTED_INPUT, _) if error.to_string().contains("excalidrawlib") => {
            "it is a library of shapes".to_owned()
        }
        (ErrorCode::SCENE_UNSUPPORTED_INPUT, Some("/type")) => {
            "it is a copy of shapes from the clipboard".to_owned()
        }
        (ErrorCode::SCENE_INVALID_ENVELOPE, Some("/type")) => {
            r#"its "type" is not "excalidraw""#.to_owned()
        }
        (ErrorCode::SCENE_INVALID_ENVELOPE, None | Some("")) => {
            "its JSON is not an object".to_owned()
        }
        (ErrorCode::SCENE_INVALID_ENVELOPE, Some(place)) => {
            format!(
                "its \"{}\" is of another kind",
                place.trim_start_matches('/')
            )
        }
        (ErrorCode::SCENE_INPUT_TOO_LARGE, _) => {
            return "This drawing is too large to show: its file is over 64 MB".to_owned();
        }
        (ErrorCode::SCENE_UNSUPPORTED_INPUT | ErrorCode::SCENE_DUPLICATE_OBJECT_KEY, _) => {
            error.to_string()
        }
        _ => return cannot(error),
    };
    format!("This is not an Excalidraw drawing: {reason}")
}

fn empty(dark: bool) -> Drawing {
    let (width, height) = EMPTY;
    let canvas = if dark { "#121212" } else { "#ffffff" };
    Drawing {
        svg: format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><rect width="{width}" height="{height}" fill="{canvas}"/></svg>"#
        ),
        differences: Vec::new(),
    }
}

/// The lines for the log.
fn differences(report: &CompatibilityReport) -> Vec<String> {
    // Not differences here: Excalidraw too takes the system's font for these letters, and Liberation
    // Sans for Helvetica.
    let same = [
        DiagnosticCode::FONT_MISSING_GLYPH,
        DiagnosticCode::FONT_NOTO_EMOJI_SUBSTITUTED,
        DiagnosticCode::FONT_LIBERATION_SANS_SUBSTITUTED,
    ];
    let mut kinds: Vec<(DiagnosticCode, &str, usize)> = Vec::new();
    for found in report.diagnostics() {
        if same.contains(&found.code()) || !found.effects().contains(&DiagnosticEffect::Visual) {
            continue;
        }
        match kinds.iter_mut().find(|(code, ..)| *code == found.code()) {
            Some((.., times)) => *times += 1,
            None => kinds.push((found.code(), found.message(), 1)),
        }
    }
    kinds
        .into_iter()
        .map(|(code, message, times)| match times {
            1 => format!("{message} [{code}]"),
            _ => format!("{message} [{code}], {times} times"),
        })
        .collect()
}
