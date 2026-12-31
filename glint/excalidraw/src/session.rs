//! Each tab starts with the source and a repaired scene. Only a finished
//! gesture compares its preview with that baseline and commits patches.

use crate::{
    document::Document,
    layers::{self, Layers},
};
use excalidraw_core::{
    editor::Snapshot,
    geom::{Bounds, Pt},
    gestures::{Canvas, Modifiers},
    model::{Element, Scene},
    shape,
};
use excalidraw_svg::{family, ink};
use glint_extension_api::{
    ActionState, Align, Answer, Button, Cursor, Event, Line, Mark, Phase, Point, Rect, TextField,
};

const ACTIONS: [&str; 12] = [
    "selectAll",
    "enter",
    "delete",
    "backspace",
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

fn field(e: &Element, dark: bool) -> TextField {
    let mut bounds = layers::rect(shape::unrotated_bounds(e));
    bounds.width = bounds.width.max(e.size() * 1.5);
    bounds.height = bounds.height.max(e.size() * e.line_height());
    TextField {
        bounds,
        text: e.source_text().to_owned(),
        font: family(e.font()).into(),
        size: e.size(),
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
        *self = new;
        Ok(self.picture(true))
    }

    pub(crate) fn event(&mut self, event: Event) -> Result<Answer, String> {
        let mut redraw = false;
        let commit = match event {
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
                self.px = p.units_per_pixel;
                if !self.pressed {
                    self.cursor = cursor(self.canvas.cursor(at, self.px));
                }
                match p.phase {
                    Phase::Down if p.button == Button::Left => {
                        self.pressed = true;
                        self.canvas.down(at, m, p.clicks, self.px);
                        false
                    }
                    Phase::Move if self.pressed => {
                        self.canvas.moved(at, m, self.px);
                        false
                    }
                    Phase::Up if self.pressed => {
                        self.pressed = false;
                        self.canvas.up(at, m, self.px)
                    }
                    _ => false,
                }
            }
            Event::Cancelled => {
                self.pressed = false;
                self.canvas.cancel();
                self.cursor = Cursor::Default;
                false
            }
            Event::Action(id) => {
                let name = id
                    .strip_prefix("excalidraw.")
                    .filter(|name| ACTIONS.contains(name))
                    .ok_or_else(|| format!("Unknown drawing action {id}"))?;
                self.canvas.action(name)
            }
            Event::Typed(text) => {
                self.canvas.typed(&text);
                false
            }
            Event::TypingEnded => {
                self.pressed = false;
                self.canvas.end_typing()
            }
            Event::Opened(_) | Event::Closed | Event::TextChanged(_) => {
                return Err("Reopen the drawing to edit it.".into());
            }
        };
        let edits = if commit {
            let after = &self.canvas.ed.scene.elements;
            let edits = self
                .document
                .commit(&self.committed, after)
                .map_err(|error| error.to_string())?;
            let different_stack = after.len() != self.committed.len()
                || after
                    .iter()
                    .zip(&self.committed)
                    .any(|(a, b)| a.id != b.id || a.frame_id != b.frame_id);
            if different_stack {
                self.document.stack(&mut self.canvas.ed);
            }
            self.committed.clone_from(&self.canvas.ed.scene.elements);
            edits
        } else {
            vec![]
        };
        let mut answer = self.picture(redraw);
        answer.edits = edits;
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
            .map(|e| field(e, self.dark));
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
                    && match name {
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
                    on: false,
                }
            })
            .collect();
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
        _ => Cursor::Default,
    }
}
