//! The same SVG shapes, text and embedded images for preview and editing.
//!
//! A drawing has one coordinate system. A layer has a small viewport of its
//! own. Moving it changes its origin alone, so Glint can keep the raster.

#![forbid(unsafe_code)]

mod letters;
mod paint;

pub use letters::family;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use excalidraw_core::{
    color::{self, Rgba},
    editor::Editor,
    geom::Bounds,
    model::{self, Element, Kind, Scene},
    shape, text,
};
use serde_json::Value;

use paint::{attr, number};

/// A picture for a read-only view.
#[derive(Debug)]
pub struct Drawing {
    /// A self-contained SVG that names its fonts.
    pub svg: String,
    /// Warnings for Glint's extension log.
    pub differences: Vec<String>,
}

/// An editable view supplies an SVG per element in stacking order.
#[derive(Debug)]
pub struct Layer {
    /// Left edge in drawing units.
    pub x: f64,
    /// Top edge in drawing units.
    pub y: f64,
    /// Width in drawing units.
    pub width: f64,
    /// Height in drawing units.
    pub height: f64,
    /// The layer's own viewport.
    pub svg: String,
}

/// Read the file once, skipping deleted and unreadable entries in the
/// visible scene. Callers keep the source for byte edits.
pub fn parse(text: &str) -> Result<Scene, String> {
    indexed(text).map(|(scene, _)| scene)
}

/// Read the drawing with the source array index of each element. An
/// unreadable entry may have the same id as a later, valid element.
pub fn indexed(text: &str) -> Result<(Scene, Vec<usize>), String> {
    if text.len() > 64 * 1024 * 1024 {
        return Err("This drawing is too large to show: its file is over 64 MB".into());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok((Scene::default(), Vec::new()));
    }
    let invalid = |reason: &str| format!("This is not an Excalidraw drawing: {reason}");
    let mut json: Value =
        serde_json::from_str(text).map_err(|error| invalid(&error.to_string()))?;
    let file = json
        .as_object_mut()
        .ok_or_else(|| invalid("its JSON is not an object"))?;
    match file.get("type").and_then(Value::as_str) {
        Some("excalidraw") => {}
        Some("excalidrawlib") => return Err(invalid("it is a library of shapes")),
        Some("excalidraw/clipboard" | "excalidraw-api/clipboard") => {
            return Err(invalid("it is a copy of shapes from the clipboard"));
        }
        _ => return Err(invalid(r#"its "type" is not "excalidraw""#)),
    }
    let mut object = |key: &str| match file.remove(key) {
        Some(Value::Object(o)) => Ok(o),
        Some(Value::Null) | None => Ok(Default::default()),
        _ => Err(invalid(&format!(r#"its "{key}" is of another kind"#))),
    };
    let app_state = object("appState")?;
    let files = model::files_from_json(&mut Value::Object(object("files")?));
    let raw = match file.remove("elements") {
        Some(Value::Array(elements)) => elements,
        Some(Value::Null) | None => Vec::new(),
        _ => return Err(invalid(r#"its "elements" is of another kind"#)),
    };
    let mut indices = Vec::with_capacity(raw.len());
    let elements = raw
        .into_iter()
        .enumerate()
        .filter(|(_, item)| item.get("isDeleted") != Some(&Value::Bool(true)))
        .filter_map(|(index, item)| {
            let mut e = Element::from_json(&item)?;
            indices.push(index);
            // A short file may omit the dimensions of a label.
            if e.is_text() && (e.width <= 0. || e.height <= 0.) {
                let (width, height) =
                    text::measure(e.font(), e.size(), e.line_height(), e.shown_text());
                if e.width <= 0. {
                    e.width = width;
                }
                if e.height <= 0. {
                    e.height = height;
                }
            }
            Some(Arc::new(e))
        })
        .collect();
    Ok((
        Scene {
            elements,
            files,
            app_state,
        },
        indices,
    ))
}

/// Draw a file in the chosen theme. Neither an external image nor a font
/// named by the file can make this renderer open another file.
pub fn draw(text: &str, dark: bool) -> Result<Drawing, String> {
    let editor = Editor::new(parse(text)?);
    let renderer = Renderer::new(&editor.scene, dark);
    let bounds = renderer.bounds();
    let mut svg = viewport(bounds);
    renderer.paper(&mut svg);
    let mut differences = Vec::new();
    for (index, e) in editor.scene.elements.iter().enumerate() {
        renderer.element(e, index, bounds, &mut svg, &mut differences);
    }
    svg.push_str("</svg>");
    Ok(Drawing { svg, differences })
}

/// The color Glint uses in the native text field.
pub fn ink(element: &Element, dark: bool) -> String {
    color::resolve(&element.stroke_color, dark).css()
}

fn viewport(bounds: Bounds) -> String {
    let width = number(bounds.width());
    let height = number(bounds.height());
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    )
}

/// A layer needs room for a stroke, a rough edge, a frame name and the
/// parts of arrowheads outside the line. Round the local edges outwards,
/// preserving the fractional position of the element itself.
pub fn layer_bounds(e: &Element) -> Bounds {
    let mut local = shape::local_bounds(e);
    let center = local.center();
    if e.kind == Kind::Frame {
        local.include([0., -21.]);
        local.include([text::line_width(2, 14., e.title()), 0.]);
    }
    let pad = match e.kind {
        Kind::Arrow => 38.,
        Kind::Text => (e.size() * 0.4).max(4.),
        _ => 4.,
    } + e.stroke_width.abs()
        + e.roughness.abs() * 2.;
    let r = local.rotated(center, e.angle).expand(pad);
    Bounds {
        x1: r.x1.floor() + e.x,
        y1: r.y1.floor() + e.y,
        x2: r.x2.ceil() + e.x,
        y2: r.y2.ceil() + e.y,
    }
}

/// A borrowed scene and an index for frame clips and arrow labels.
/// Only the elements requested through `layer` have their paths built.
pub struct Renderer<'a> {
    scene: &'a Scene,
    dark: bool,
    by_id: HashMap<&'a str, &'a Element>,
}

impl<'a> Renderer<'a> {
    /// Borrow the scene for a single event.
    pub fn new(scene: &'a Scene, dark: bool) -> Self {
        let by_id = scene
            .elements
            .iter()
            .filter(|e| e.kind == Kind::Frame || (e.is_text() && e.container_id.is_some()))
            .map(|e| (e.id.as_str(), e.as_ref()))
            .collect();
        Self { scene, dark, by_id }
    }

    /// The document's bounds include Excalidraw's usual ten units of padding.
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        for e in &self.scene.elements {
            b = b.union(shape::scene_bounds(e));
            if matches!(e.kind, Kind::Frame) {
                b.include([e.x, e.y - 21.]);
                b.include([e.x + text::line_width(2, 14., e.title()), e.y]);
            }
        }
        if b.is_empty() {
            Bounds::from_corners([0., 0.], [800., 600.])
        } else {
            b.expand(10.)
        }
    }

    fn paper_color(&self) -> Option<Rgba> {
        let c = color::parse(self.scene.background())?;
        if c.3 == 0 || c == Rgba(255, 255, 255, 255) {
            return None;
        }
        Some(if self.dark { color::dark_filter(c) } else { c })
    }

    fn paper(&self, out: &mut String) {
        if let Some(c) = self.paper_color() {
            write!(
                out,
                r#"<rect width="100%" height="100%" {}/>"#,
                attr("fill", c)
            )
            .ok();
        }
    }

    /// A colored canvas sits below the other layers. White is transparent
    /// so the regular canvas follows the host's background.
    pub fn background(&self) -> Option<Layer> {
        self.paper_color()?;
        let b = self.bounds();
        let mut svg = viewport(b);
        self.paper(&mut svg);
        svg.push_str("</svg>");
        Some(Layer {
            x: b.x1,
            y: b.y1,
            width: b.width(),
            height: b.height(),
            svg,
        })
    }

    /// A complete SVG in this element's own layer.
    pub fn layer(&self, e: &Element) -> Layer {
        let b = layer_bounds(e);
        let mut svg = viewport(b);
        self.element(e, 0, b, &mut svg, &mut Vec::new());
        svg.push_str("</svg>");
        Layer {
            x: b.x1,
            y: b.y1,
            width: b.width(),
            height: b.height(),
            svg,
        }
    }

    fn element(
        &self,
        e: &Element,
        index: usize,
        b: Bounds,
        out: &mut String,
        differences: &mut Vec<String>,
    ) {
        // Excalidraw cuts the shaft behind the label rather than painting
        // over it: the drawing below must show through even on a dark theme.
        let hole = e
            .bound_text_id()
            .and_then(|id| self.by_id.get(id))
            .filter(|label| e.kind == Kind::Arrow && !label.shown_text().is_empty());
        if let Some(label) = hole {
            let r = shape::unrotated_bounds(label);
            write!(out,r##"<mask id="m{index}" maskUnits="userSpaceOnUse" x="0" y="0" width="{0}" height="{1}"><rect width="{0}" height="{1}" fill="#fff"/><rect x="{2}" y="{3}" width="{4}" height="{5}" fill="#000"/></mask>"##,number(b.width()),number(b.height()),number(r.x1-b.x1),number(r.y1-b.y1),number(r.width()),number(r.height())).ok();
        }
        // Clip before applying the child's rotation. SVG identifiers
        // come from the renderer, never from untrusted document ids.
        let frame = e
            .frame_id
            .as_deref()
            .and_then(|id| self.by_id.get(id))
            .filter(|f| f.kind == Kind::Frame);
        if let Some(f) = frame {
            write!(out,r#"<clipPath id="f{index}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath>"#,number(f.x-b.x1),number(f.y-b.y1),number(f.width),number(f.height)).ok();
        }
        out.push_str("<g");
        if frame.is_some() {
            write!(out, r#" clip-path="url(#f{index})""#).ok();
        }
        if hole.is_some() {
            write!(out, r#" mask="url(#m{index})""#).ok();
        }
        if e.opacity < 100. {
            write!(out, r#" opacity="{}""#, number(e.opacity.max(0.) / 100.)).ok();
        }
        write!(
            out,
            r#"><g transform="translate({} {})"#,
            number(e.x - b.x1),
            number(e.y - b.y1)
        )
        .ok();
        if e.angle != 0. {
            let [x, y] = shape::local_bounds(e).center();
            write!(
                out,
                " rotate({} {} {})",
                number(e.angle.to_degrees()),
                number(x),
                number(y)
            )
            .ok();
        }
        out.push_str("\">");
        match e.kind {
            Kind::Text => letters::element(out, e, self.dark),
            Kind::Frame => {
                // Keep the core's frame path. Its second item is a glyph
                // outline, so the title instead follows the view's fonts.
                if let Some(shape::Item::Path { ops, paint }) =
                    shape::draw(e, self.dark, self.scene.background()).first()
                {
                    paint::path(out, ops, paint);
                }
                letters::frame(out, e, self.dark);
            }
            Kind::Image => {
                if !paint::picture(out, e, self.scene, index, self.dark) {
                    differences.push("An image is missing or in an unsupported format.".into());
                    paint::placeholder(out, e, self.dark);
                }
            }
            _ => {
                for item in shape::draw(e, self.dark, self.scene.background()) {
                    if let shape::Item::Path { ops, paint } = item {
                        paint::path(out, &ops, &paint);
                    }
                }
            }
        }
        out.push_str("</g></g>");
    }
}
