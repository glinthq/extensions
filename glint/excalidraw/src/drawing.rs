//! The picture of a drawing's text.

use std::fmt;

use excalidraw_render::{
    ColorMode, CompatibilityReport, DiagnosticCode, DiagnosticEffect, OutputFormat, RenderRequest,
    Renderer, SceneDocument,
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
    // A letter and its mark written apart, as macOS writes a file's name, become the one letter that
    // the fonts have, as in a browser.
    let whole: String = text.nfc().collect();
    let scene = SceneDocument::parse(whole.as_bytes())
        .map_err(|error| format!("This is not an Excalidraw drawing: {}", why(text, error)))?;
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

/// Why `text` is not a drawing. Of broken JSON the renderer says only that it is broken, so this
/// asks a parser that knows the line.
fn why(text: &str, error: impl fmt::Display) -> String {
    match serde_json::from_str::<IgnoredAny>(text) {
        Err(broken) => broken.to_string(),
        Ok(_) => error.to_string(),
    }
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
