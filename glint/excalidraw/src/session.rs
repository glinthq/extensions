//! Each tab starts with the source and a repaired scene. Only a finished
//! gesture compares its preview with that baseline and commits patches.

use crate::{
    clipboard,
    document::Document,
    layers::{self, Layers},
    tools,
};
use excalidraw_core::{
    editor::{Editor, Snapshot, label_width, same_elements},
    geom::{Bounds, Pt},
    gestures::{Canvas, Modifiers},
    model::{Element, Scene},
    shape,
};
use excalidraw_svg::{family, ink};
use glint_extension_api::{
    ActionState, Align, Answer, Button, Cursor, Event, Line, Mark, Phase, Point, Rect, TextField,
};

const ACTIONS: [&str; 14] = [
    "escape",
    "selectAll",
    "enter",
    "editPoints",
    "keepTool",
    "delete",
    "left",
    "right",
    "up",
    "down",
    "shiftLeft",
    "shiftRight",
    "shiftUp",
    "shiftDown",
];

pub(crate) fn empty() -> Answer {
    Answer {
        changed: vec![],
        removed: vec![],
        order: None,
        bounds: Rect {
            x: 0.,
            y: 0.,
            width: 800.,
            height: 600.,
        },
        marks: vec![],
        cursor: Cursor::Default,
        field: None,
        edits: vec![],
        clipboard: None,
        actions: vec![],
    }
}

fn point(p: Pt) -> Point {
    Point { x: p[0], y: p[1] }
}
fn line([a, b]: [Pt; 2]) -> Mark {
    Mark::Line(Line {
        from: point(a),
        to: point(b),
    })
}

/// Where a line of the text breaks while it is written. Only a label and a
/// text of a fixed width have a place for it.
fn wrap(e: &Element, ed: &Editor) -> Option<f64> {
    match e.container_id.as_deref().and_then(|id| ed.get(id)) {
        Some(shape) => Some(label_width(shape, e.size())),
        None => (e.auto_resize == Some(false)).then_some(e.width),
    }
}

fn field(e: &Element, wrap: Option<f64>, dark: bool) -> TextField {
    let mut bounds = layers::rect(shape::unrotated_bounds(e));
    bounds.width = bounds.width.max(e.size() * 1.5);
    bounds.height = bounds.height.max(e.size() * e.line_height());
    TextField {
        bounds,
        text: e.source_text().to_owned(),
        font: family(e.font()).into(),
        size: e.size(),
        line_height: e.line_height(),
        wrap,
        color: ink(e, dark),
        align: match e.text_align.as_deref() {
            Some("center") => Align::Center,
            Some("right") => Align::Right,
            _ => Align::Left,
        },
    }
}

pub(crate) struct Session {
    canvas: Canvas,
    document: Document,
    committed: Snapshot,
    layers: Layers,
    dark: bool,
    px: f64,
    /// Where the pointer was last, for the cursor after a command.
    at: Option<Pt>,
    pressed: bool,
    cursor: Cursor,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            canvas: Canvas::new(Scene::default()),
            document: Document::default(),
            committed: vec![],
            layers: Layers::default(),
            dark: false,
            px: 1.,
            at: None,
            pressed: false,
            cursor: Cursor::Default,
        }
    }
}

impl Session {
    pub(crate) fn open(text: &str, dark: bool) -> Result<Self, String> {
        let (scene, indices) = excalidraw_svg::indexed(text)?;
        let document = Document::read(text, &scene, &indices).map_err(|e| e.to_string())?;
        let canvas = Canvas::new(scene);
        let committed = canvas.ed.scene.elements.clone();
        Ok(Self {
            canvas,
            committed,
            document,
            dark,
            ..Self::default()
        })
    }

    pub(crate) fn replace(&mut self, text: &str) -> Result<Answer, String> {
        let mut new = Self::open(text, self.dark)?;
        new.layers = std::mem::take(&mut self.layers);
        new.px = self.px;
        new.at = self.at;
        // The text also changes on Undo. The tool and the selection stay.
        new.canvas.resume(&self.canvas);
        new.point();
        *self = new;
        Ok(self.picture(true))
    }

    /// The cursor for the tool as it is now, before the pointer moves again.
    fn point(&mut self) {
        // Without a place, only the tool's own cursor is known.
        self.cursor = match self.at {
            Some(at) => cursor(self.canvas.cursor(at, self.px)),
            None if self.canvas.tool() == "selection" => Cursor::Default,
            None => cursor(self.canvas.cursor([0., 0.], self.px)),
        };
    }

    pub(crate) fn event(&mut self, event: Event) -> Result<Answer, String> {
        let mut redraw = false;
        let mut clipboard = None;
        let mut files = excalidraw_core::model::Files::new();
        let mut reorder = None;
        let idle = !self.pressed && !self.canvas.drawing() && self.canvas.editing().is_none();
        let commit = match event {
            Event::Copy | Event::Cut => {
                if idle {
                    clipboard = clipboard::copy(&self.canvas.ed)?;
                }
                if clipboard.is_some() && matches!(event, Event::Cut) {
                    let ed = &mut self.canvas.ed;
                    let mut ids = ed.with_dependents(&ed.selected);
                    ids.retain(|id| ed.get(id).is_some_and(|e| !e.locked));
                    ed.delete(&ids);
                    self.canvas.action("tool.selection");
                    self.point();
                    true
                } else {
                    false
                }
            }
            Event::Paste(data) => {
                if idle {
                    let len = self.canvas.ed.scene.elements.len();
                    files = clipboard::paste(
                        &mut self.canvas.ed,
                        &data.text,
                        [data.at.x, data.at.y],
                        &self.document.file_ids,
                    );
                    if self.canvas.ed.scene.elements.len() != len {
                        self.canvas.action("tool.selection");
                        self.point();
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            Event::Dark(dark) => {
                redraw = self.dark != dark;
                self.dark = dark;
                false
            }
            Event::Pointer(p) => {
                let at = [p.x, p.y];
                let m = Modifiers {
                    shift: p.shift,
                    alt: p.alt,
                    ctrl: p.control || p.command,
                };
                self.at = Some(at);
                let previous_px = self.px;
                self.px = p.units_per_pixel;
                if !self.pressed && p.phase == Phase::Move {
                    let (pointer, mark_scale) = self.canvas.hover(at, self.px, previous_px);
                    self.px = mark_scale;
                    self.cursor = cursor(pointer);
                }
                match p.phase {
                    Phase::Down if p.button == Button::Left => {
                        self.pressed = true;
                        self.canvas
                            .down_with_marks(at, m, p.clicks, self.px, previous_px);
                        self.cursor = cursor(self.canvas.cursor(at, self.px));
                        false
                    }
                    Phase::Move if self.pressed || self.canvas.drawing() => {
                        self.canvas.moved(at, m, self.px);
                        false
                    }
                    Phase::Up if self.pressed => {
                        self.pressed = false;
                        if self.canvas.tool() == "bucket" {
                            // Paint goes behind the lines around it, in the
                            // order of the file.
                            self.document.source_order(&mut self.canvas.ed);
                            let commit = self.canvas.up(at, m, self.px);
                            reorder = Some(tools::added(&self.canvas.ed, &self.committed));
                            commit
                        } else {
                            self.canvas.up(at, m, self.px)
                        }
                    }
                    _ => false,
                }
            }
            Event::Cancelled => {
                self.pressed = false;
                self.canvas.cancel();
                self.point();
                false
            }
            Event::Action(id) => {
                let name = id
                    .strip_prefix("excalidraw.")
                    .ok_or_else(|| format!("Unknown drawing action {id}"))?;
                let commit = if ACTIONS.contains(&name)
                    || name
                        .strip_prefix("tool.")
                        .is_some_and(|t| tools::TOOLS.contains(&t))
                {
                    self.canvas.action(name)
                } else if !idle {
                    false
                } else if name == "duplicate" {
                    self.canvas.action("duplicate")
                } else if let Some(&(_, order)) = tools::ORDER.iter().find(|x| x.0 == name) {
                    reorder = Some(self.canvas.ed.with_dependents(&self.canvas.ed.selected));
                    self.document.source_order(&mut self.canvas.ed);
                    self.canvas.ed.reorder(order);
                    true
                } else if let Some(&(_, choice)) = tools::CHOICES.iter().find(|x| x.0 == name) {
                    choice.apply(&mut self.canvas)
                } else if let Some(&(_, change)) = tools::CHANGES.iter().find(|x| x.0 == name) {
                    if name == "unlockAll" {
                        self.canvas.action("tool.selection");
                    }
                    let ed = &mut self.canvas.ed;
                    let mut moved = ed.with_dependents(&ed.selected);
                    if change.orders() {
                        self.document.source_order(ed);
                    }
                    change.apply(ed);
                    if change.orders() {
                        moved.extend(ed.with_dependents(&ed.selected));
                        reorder = Some(moved);
                    }
                    !same_elements(&self.committed, ed.elements())
                } else {
                    return Err(format!("Unknown drawing action {id}"));
                };
                self.point();
                commit
            }
            Event::Typed(text) => {
                self.canvas.typed(&text);
                false
            }
            Event::TypingEnded => {
                self.pressed = false;
                let commit = self.canvas.end_typing();
                self.point();
                commit
            }
            Event::Opened(_) | Event::Closed | Event::TextChanged(_) => {
                return Err("Reopen the drawing to edit it.".into());
            }
        };
        let edits = if commit {
            let after = &self.canvas.ed.scene.elements;
            let edits = if let Some(ids) = &reorder {
                self.document.rearrange(&self.committed, after, ids)
            } else {
                self.document.commit(&self.committed, after, &files)
            }
            .map_err(|error| error.to_string())?;
            let different_stack = after.len() != self.committed.len()
                || after
                    .iter()
                    .zip(&self.committed)
                    .any(|(a, b)| a.id != b.id || a.frame_id != b.frame_id);
            if different_stack || reorder.is_some() {
                self.document.stack(&mut self.canvas.ed);
            }
            self.committed.clone_from(&self.canvas.ed.scene.elements);
            edits
        } else {
            if reorder.is_some() {
                self.document.stack(&mut self.canvas.ed);
            }
            vec![]
        };
        let mut answer = self.picture(redraw);
        answer.edits = edits;
        answer.clipboard = clipboard;
        Ok(answer)
    }

    pub(crate) fn picture(&mut self, redraw: bool) -> Answer {
        let mut answer = empty();
        let hidden = self.canvas.editing();
        self.layers.update(
            &self.canvas.ed.scene,
            hidden,
            self.dark,
            redraw,
            &mut answer,
        );
        answer.field = hidden
            .and_then(|id| self.canvas.ed.get(id))
            .map(|e| field(e, wrap(e, &self.canvas.ed), self.dark));
        answer.cursor = self.cursor;
        let m = self.canvas.marks(self.px);
        for [a, b, c, d] in m.frames {
            answer
                .marks
                .extend([[a, b], [b, c], [c, d], [d, a]].map(line));
        }
        answer.marks.extend(m.lines.into_iter().map(line));
        answer
            .marks
            .extend(m.handles.into_iter().map(|p| Mark::Handle(point(p))));
        if let Some([a, b]) = m.area {
            answer
                .marks
                .push(Mark::Area(layers::rect(Bounds::from_corners(a, b))));
        }
        let selected = &self.canvas.ed.selected;
        answer.actions = ACTIONS
            .iter()
            .map(|&name| {
                let enabled = hidden.is_none()
                    && !self.pressed
                    && (!self.canvas.drawing() || matches!(name, "enter" | "escape"))
                    && match name {
                        "enter" if self.canvas.drawing() => true,
                        "escape" => self.canvas.drawing(),
                        "editPoints" => self.canvas.has_points(),
                        "keepTool" => true,
                        "selectAll" => self.canvas.ed.scene.elements.iter().any(|e| !e.locked),
                        "enter" => {
                            selected.len() == 1
                                && selected
                                    .first()
                                    .and_then(|id| self.canvas.ed.get(id))
                                    .is_some_and(|e| {
                                        e.is_text() || e.is_linear() || e.can_hold_text()
                                    })
                        }
                        _ => !selected.is_empty(),
                    };
                ActionState {
                    id: format!("excalidraw.{name}"),
                    enabled,
                    on: name == "keepTool" && self.canvas.keeps_tool(),
                }
            })
            .collect();
        tools::states(
            &self.canvas,
            hidden.is_none() && !self.pressed && !self.canvas.drawing(),
            &mut answer.actions,
        );
        answer
    }
}

fn cursor(name: &str) -> Cursor {
    match name {
        "move" => Cursor::Move,
        "pointer" => Cursor::Pointer,
        "crosshair" => Cursor::Crosshair,
        "resize-ew" => Cursor::ResizeEw,
        "resize-ns" => Cursor::ResizeNs,
        "resize-nwse" => Cursor::ResizeNwse,
        "resize-nesw" => Cursor::ResizeNesw,
        "text" => Cursor::Text,
        "grab" => Cursor::Grab,
        _ => Cursor::Default,
    }
}
