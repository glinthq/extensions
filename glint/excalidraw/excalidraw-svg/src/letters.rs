//! Name the extension's fonts in the SVG. Keep fallback letters together,
//! so the system's font can shape them, including each emoji sequence.

use std::fmt::Write as _;
use std::sync::LazyLock;

use excalidraw_core::{
    color::{self, Rgba},
    model::Element,
    shape, text,
};
use ttf_parser::Face;
use unicode_normalization::UnicodeNormalization as _;
use unicode_segmentation::UnicodeSegmentation as _;

use super::paint::{attr, number};

/// The family name in the bundled face for an Excalidraw font number.
pub fn family(font: i64) -> &'static str {
    match font {
        1 => "Virgil",
        2 | 9 => "Liberation Sans",
        3 => "Cascadia Code",
        6 | 10 => "Nunito",
        7 => "Lilita One",
        8 => "Comic Shanns",
        _ => "Excalifont",
    }
}

fn system(font: i64) -> &'static str {
    if matches!(font, 3 | 8) {
        "monospace"
    } else {
        "sans-serif"
    }
}

fn supports(font: i64, c: char) -> bool {
    static FACES: LazyLock<Vec<Option<Face<'static>>>> = LazyLock::new(|| {
        (0..=10)
            .map(|id| {
                text::family_files(id)
                    .into_iter()
                    .find_map(|(bytes, index)| Face::parse(bytes, index).ok())
            })
            .collect()
    });
    FACES
        .get(usize::try_from(font).unwrap_or(5))
        .and_then(Option::as_ref)
        .is_some_and(|face| face.glyph_index(c).is_some())
}

fn escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Own,
    System,
    Unknown,
}

/// Only fit a fallback run when the bundled substitute knows its metrics.
/// Fitting an emoji or an unknown glyph would distort its shape.
fn source(font: i64, cluster: &str) -> Source {
    if cluster.contains(['\u{fe0f}', '\u{20e3}', '\u{200d}']) {
        return Source::Unknown;
    }
    if cluster.chars().all(|c| supports(font, c)) {
        Source::Own
    } else if cluster.chars().all(|c| supports(2, c)) {
        Source::System
    } else {
        Source::Unknown
    }
}

struct Line<'a> {
    text: &'a str,
    font: i64,
    size: f64,
    align: &'a str,
    width: f64,
    y: f64,
}

impl Line<'_> {
    fn write(&self, out: &mut String) {
        let font = self.font;
        let system = system(font);
        let (anchor, x) = match self.align {
            "center" => ("middle", self.width / 2.),
            "right" => ("end", self.width),
            _ => ("start", 0.),
        };
        if self.text.is_ascii() || self.text.chars().all(|c| supports(font, c)) {
            write!(
                out,
                r#"<tspan x="{}" y="{}" text-anchor="{anchor}">"#,
                number(x),
                number(self.y)
            )
            .ok();
            escaped(out, self.text);
            out.push_str("</tspan>");
            return;
        }
        let mut parts: Vec<(Source, usize)> = Vec::new();
        for (at, cluster) in self.text.grapheme_indices(true) {
            let kind = source(font, cluster);
            if parts.last().is_none_or(|p| p.0 != kind) {
                parts.push((kind, at));
            }
        }
        let rtl = text::has_rtl(self.text);
        if rtl {
            write!(
                out,
                r#"<tspan x="{}" y="{}" text-anchor="{anchor}">"#,
                number(x),
                number(self.y)
            )
            .ok();
        }
        // Measure the pieces in the same faces that will draw them.
        // A space beside a fallback run can belong to either face.
        let mut runs = Vec::with_capacity(parts.len());
        let mut width = 0.;
        for (index, &(kind, start)) in parts.iter().enumerate() {
            let end = parts.get(index + 1).map_or(self.text.len(), |p| p.1);
            let run = &self.text[start..end];
            let face = if kind == Source::System { 2 } else { font };
            let advance = text::line_width(face, self.size, run);
            runs.push((kind, run, advance));
            width += advance;
        }
        let mut pen = match self.align {
            "center" => x - width / 2.,
            "right" => x - width,
            _ => x,
        };
        for (kind, run, advance) in runs {
            out.push_str("<tspan");
            if !rtl {
                write!(out, r#" x="{}" y="{}""#, number(pen), number(self.y)).ok();
            }
            if kind != Source::Own {
                write!(out, r#" font-family="{system}""#).ok();
                if !rtl && kind == Source::System && advance > 0. {
                    write!(
                        out,
                        r#" lengthAdjust="spacingAndGlyphs" textLength="{}""#,
                        number(advance)
                    )
                    .ok();
                }
            }
            out.push('>');
            escaped(out, run);
            out.push_str("</tspan>");
            pen += advance;
        }
        if rtl {
            out.push_str("</tspan>");
        }
    }
}

fn clean(text: &str) -> String {
    text.nfc()
        .map(|c| match c {
            '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}' => ' ',
            c => c,
        })
        .collect::<String>()
        .replace('\t', "        ")
}

fn start(out: &mut String, font: i64, size: f64, stroke: Rgba) {
    write!(
        out,
        r#"<text font-family="{}, {}" font-size="{}" {} xml:space="preserve">"#,
        family(font),
        system(font),
        number(size),
        attr("fill", stroke)
    )
    .ok();
}

pub(super) fn element(out: &mut String, e: &Element, dark: bool) {
    let font = e.font();
    let size = e.size();
    let spacing = e.line_height();
    let mut y = text::baseline(font, size, spacing);
    start(out, font, size, color::resolve(&e.stroke_color, dark));
    let raw = clean(e.shown_text());
    for line in raw.split('\n') {
        Line {
            text: line,
            font,
            size,
            align: e.text_align.as_deref().unwrap_or("left"),
            width: e.width,
            y,
        }
        .write(out);
        y += size * spacing;
    }
    out.push_str("</text>");
}

pub(super) fn frame(out: &mut String, e: &Element, dark: bool) {
    start(out, 2, 14., shape::frame_name_color(dark));
    Line {
        text: &clean(e.title()),
        font: 2,
        size: 14.,
        align: "left",
        width: e.width,
        y: text::baseline(2, 14., 1.25) - 20.5,
    }
    .write(out);
    out.push_str("</text>");
}
