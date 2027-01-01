//! Drawing tools share a single pre-gesture snapshot with the host's cancel
//! path. Only pointer release, finishing a polyline, or accepting text can
//! produce a document edit.
use super::*;
use crate::{
    color::{BACKGROUND_PICKS, is_transparent},
    editor::{ArrowType, encloses},
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Selection,
    Hand,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Pencil,
    Text,
    Frame,
    Note,
    Bucket,
    Eraser,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::Selection => "selection",
            Self::Hand => "hand",
            Self::Rectangle => "rectangle",
            Self::Diamond => "diamond",
            Self::Ellipse => "ellipse",
            Self::Arrow => "arrow",
            Self::Line => "line",
            Self::Pencil => "pencil",
            Self::Text => "text",
            Self::Frame => "frame",
            Self::Note => "note",
            Self::Bucket => "bucket",
            Self::Eraser => "eraser",
        }
    }
}

pub(super) struct Drawing {
    pub(super) before: Snapshot,
    start: Pt,
    draft: Draft,
}

enum Draft {
    Shape(String),
    Linear(Path),
    Pencil(String, Bounds),
    Text(Pt),
    Pour,
    Erase { last: Pt, ids: Ids, moved: bool },
}

struct Path {
    element: Arc<Element>,
    // Only clicked vertices go here. The hover point belongs to preview.
    points: Vec<Pt>,
    multi: bool,
    press: Option<Pt>,
    attach: Option<Attach>,
}

impl Canvas {
    /// The active tool, as named by the suffix of its command.
    pub fn tool(&self) -> &'static str {
        self.tool.name()
    }

    /// Whether there is an unfinished gesture, including a line between clicks.
    pub fn drawing(&self) -> bool {
        self.drawing.is_some() || self.drag.is_some()
    }

    pub(super) fn choose_tool(&mut self, name: &str) {
        let next = match name {
            "selection" => Tool::Selection,
            // The same key puts the hand or the eraser away again.
            "hand" if self.tool == Tool::Hand => self.previous,
            "hand" => Tool::Hand,
            "rectangle" => Tool::Rectangle,
            "diamond" => Tool::Diamond,
            "ellipse" => Tool::Ellipse,
            "arrow" => Tool::Arrow,
            "line" => Tool::Line,
            "pencil" => Tool::Pencil,
            "text" => Tool::Text,
            "frame" => Tool::Frame,
            "note" => Tool::Note,
            "bucket" if self.tool == Tool::Bucket => return self.next_paint(),
            "bucket" => Tool::Bucket,
            "eraser" if self.tool == Tool::Eraser => self.previous,
            "eraser" => Tool::Eraser,
            _ => return,
        };
        if next == Tool::Arrow && self.tool == Tool::Arrow {
            self.ed.style.arrow = match self.ed.style.arrow {
                ArrowType::Round => ArrowType::Elbow,
                ArrowType::Elbow => ArrowType::Sharp,
                ArrowType::Sharp => ArrowType::Round,
            };
        }
        if next != Tool::Selection {
            self.ed.selected.clear();
            self.ed.open_group = None;
        }
        self.line = None;
        self.previous = self.tool;
        self.tool = next;
    }

    /// What the bucket pours. It has a color of its own while the background
    /// is transparent.
    pub fn paint(&self) -> &str {
        let background = &self.ed.style.background;
        if is_transparent(background) {
            BACKGROUND_PICKS[2]
        } else {
            background
        }
    }

    fn next_paint(&mut self) {
        let paints = &BACKGROUND_PICKS[1..];
        let next = paints.iter().position(|&p| p == self.paint());
        self.ed.style.background = paints[next.map_or(0, |i| (i + 1) % paints.len())].into();
    }

    pub(super) fn start_drawing(&mut self, p: Pt, px: f64) {
        if let Some(d) = &mut self.drawing {
            if let Draft::Linear(path) = &mut d.draft {
                path.press = Some(p);
            }
            return;
        }
        let before = self.ed.scene.elements.clone();
        let draft = match self.tool {
            // With the hand, a drag moves the camera, which the host has.
            Tool::Selection | Tool::Hand => return,
            Tool::Text => Draft::Text(p),
            Tool::Bucket => Draft::Pour,
            Tool::Eraser => {
                let ids = erase_targets(&self.ed, None, p, px);
                self.ed.delete(&ids);
                Draft::Erase {
                    last: p,
                    ids,
                    moved: false,
                }
            }
            Tool::Pencil => {
                let mut e = self.ed.new_element(Kind::Freedraw, p);
                // A mouse supplies a constant half-pressure while down. Only
                // variable-width strokes need synthetic pressure from speed.
                if !self.ed.style.pressure {
                    e.simulate_pressure = Some(false);
                    e.pressures.push(0.5);
                }
                Draft::Pencil(self.ed.add(e), Bounds::from_corners(p, p))
            }
            tool => {
                let kind = match tool {
                    Tool::Note => Kind::StickyNote,
                    _ => Kind::from(tool.name().to_owned()),
                };
                let mut e = self.ed.new_element(kind, p);
                if e.is_linear() {
                    e.points.push([0., 0.]);
                    let element = Arc::new(e);
                    self.ed.scene.elements.push(element.clone());
                    Draft::Linear(Path {
                        element,
                        points: vec![p],
                        press: Some(p),
                        multi: false,
                        attach: None,
                    })
                } else {
                    Draft::Shape(self.ed.add(e))
                }
            }
        };
        self.drawing = Some(Drawing {
            before,
            start: p,
            draft,
        });
    }

    pub(super) fn release_drawing(&mut self, mut d: Drawing, p: Pt, m: Modifiers, px: f64) -> bool {
        let id = match &mut d.draft {
            Draft::Erase { ids, .. } => return !ids.is_empty(),
            Draft::Text(_) => {
                if !self.keep {
                    self.tool = Tool::Selection;
                }
                self.write_at(d.start, p, m, px, d.before);
                return false;
            }
            Draft::Pencil(id, bounds) => {
                self.ed.edit(id, |e| {
                    let close = e.points.len() > 2 && dist(p, d.start) <= 8. * px;
                    let end = if close { d.start } else { p };
                    bounds.include(end);
                    (e.width, e.height) = (bounds.width(), bounds.height());
                    e.points.push(sub(end, d.start));
                    if e.simulate_pressure == Some(false) {
                        e.pressures.push(if close { 0.5 } else { 0. });
                    }
                });
                self.ed.place_in_frame(id, d.start);
                return true;
            }
            Draft::Pour => {
                // Where no lines close the area, there is nothing to fill.
                let before = self.ed.scene.elements.clone();
                let paint = self.paint().to_owned();
                return self.ed.pour(d.start, &paint).is_ok()
                    && !same_elements(&before, self.ed.elements());
            }
            Draft::Shape(id) if self.tool == Tool::Note => {
                let id = id.clone();
                return self.finish_note(id, d, p, m, px);
            }
            Draft::Shape(id) => {
                if self
                    .ed
                    .get(id)
                    .is_none_or(|e| e.width == 0. || e.height == 0.)
                {
                    self.ed.scene.elements = d.before;
                    return false;
                }
                if self.tool == Tool::Frame {
                    self.ed.fill_frame(id);
                }
                id.clone()
            }
            Draft::Linear(path) => {
                let Some(press) = path.press.take() else {
                    self.drawing = Some(d);
                    return false;
                };
                let id = path.element.id.clone();
                if !path.multi {
                    if dist(p, d.start) < 20. * px {
                        path.multi = true;
                        self.ed.selected = Ids::from([id]);
                        self.drawing = Some(d);
                        return false;
                    }
                } else {
                    let last = path.last();
                    let close = path.closes(press, px);
                    let repeated = path.points.len() > 1 && dist(press, last) < 8. * px;
                    let adds = !close && !repeated && dist(p, last) >= 8. * px;
                    if close {
                        path.points.push(d.start);
                    } else if adds {
                        path.points
                            .push(if m.shift { angle_point(last, p) } else { p });
                    }
                    if adds {
                        path.attach = attachment(m, p, px, self.side_midpoints);
                    }
                    if path.points.len() > 1 {
                        path.place(&mut self.ed, &d.before, &path.points, path.attach);
                    }
                    let attached = path.element.kind == Kind::Arrow
                        && !m.ctrl
                        && !m.alt
                        && self
                            .ed
                            .bind_target(p, (10. * px).clamp(15., 30.), &id)
                            .and_then(|id| self.ed.get(&id))
                            .is_some_and(|e| !encloses(e, p));
                    if !close && !repeated && !(adds && (path.element.is_elbow() || attached)) {
                        self.drawing = Some(d);
                        return false;
                    }
                    if repeated && press == last {
                        if path.element.kind == Kind::Arrow {
                            self.complete_shape(id.clone(), d.start);
                            self.begin_text(&id);
                            if let Some(field) = &mut self.field {
                                field.unlabelled =
                                    Some(std::mem::replace(&mut field.before, d.before));
                                return false;
                            }
                            return true;
                        }
                        if !self.keep {
                            self.line = Some(Line {
                                id: id.clone(),
                                points: vec![],
                            });
                        }
                    }
                }
                id
            }
        };
        self.complete_shape(id, d.start);
        true
    }

    /// A note is made by a click too, and its text is written at once. Both
    /// are one edit, which ends with the text.
    fn finish_note(&mut self, id: String, d: Drawing, p: Pt, m: Modifiers, px: f64) -> bool {
        let [w, h] = sub(p, d.start).map(f64::abs);
        let clicked = w == 0. || h == 0. || w.max(h) < 10. * px;
        self.ed.finish_note(&id, d.start, clicked, m.shift);
        self.complete_shape(id.clone(), d.start);
        if !self.keep {
            self.begin_text(&id);
        }
        let Some(field) = &mut self.field else {
            return true;
        };
        field.unlabelled = Some(std::mem::replace(&mut field.before, d.before));
        false
    }

    fn complete_shape(&mut self, id: String, start: Pt) {
        self.ed.place_in_frame(&id, start);
        if self.keep {
            self.ed.selected.clear();
        } else {
            self.ed.selected = Ids::from([id]);
            self.tool = Tool::Selection;
        }
    }

    pub(super) fn finish_line(&mut self) -> bool {
        let Some(Drawing {
            draft: Draft::Linear(path),
            before,
            start,
        }) = &self.drawing
        else {
            return false;
        };
        if !path.multi {
            return false;
        }
        if path.points.len() < 2 {
            self.cancel();
            return false;
        }
        path.place(&mut self.ed, before, &path.points, path.attach);
        self.complete_shape(path.element.id.clone(), *start);
        self.drawing = None;
        true
    }

    pub(super) fn write_at(&mut self, start: Pt, end: Pt, m: Modifiers, px: f64, before: Snapshot) {
        let width = (end[0] - start[0]).abs();
        let wide = width > 36. * px;
        let target = if wide {
            None
        } else if !m.ctrl
            && let Some((arrow, first)) = self.ed.loose_end(start, 11. * px)
        {
            self.ed.text_at_end(&arrow, first)
        } else if let Some(id) = self.ed.hit_all(start, 2. * px).into_iter().next()
            && self.ed.get(&id).is_some_and(|e| e.is_text())
        {
            Some(id)
        } else {
            self.ed
                .elements()
                .iter()
                .rev()
                .find(|e| {
                    let center = if e.kind == Kind::Arrow {
                        label_place(e)
                    } else {
                        shape::center(e)
                    };
                    !m.ctrl
                        && !e.locked
                        && e.can_hold_text()
                        && e.bound_text_id().is_none()
                        && self.ed.visible_in_frame(e, start)
                        && dist(center, start) < 30.
                })
                .map(|e| e.id.clone())
        };
        let id = target.unwrap_or_else(|| {
            let mut e = self.ed.new_element(Kind::Text, start);
            if wide {
                e.x = start[0].min(end[0]);
                e.width = width;
                e.auto_resize = Some(false);
            } else if start == end {
                e.y -= e.height / 2.;
            }
            let id = self.ed.add(e);
            self.ed.place_in_frame(&id, start);
            id
        });
        self.begin_text(&id);
        // The arrow may already be bound to a provisional text here.
        if let Some(field) = &mut self.field {
            field.before = before;
        } else {
            self.ed.scene.elements = before;
        }
    }
}

fn attachment(m: Modifiers, p: Pt, px: f64, midpoints: bool) -> Option<Attach> {
    m.attachment(p, px).map(|a| Attach { midpoints, ..a })
}

impl Drawing {
    pub(super) fn text_area(&self, ed: &Editor, px: f64) -> Option<[Pt; 2]> {
        let Draft::Text(end) = self.draft else {
            return None;
        };
        let height = ed.style.font_size * crate::text::default_line_height(ed.style.font);
        ((end[0] - self.start[0]).abs() > 36. * px)
            .then_some([self.start, [end[0], self.start[1] + height]])
    }

    pub(super) fn preview(
        &mut self,
        ed: &mut Editor,
        p: Pt,
        m: Modifiers,
        px: f64,
        midpoints: bool,
    ) {
        match &mut self.draft {
            Draft::Text(end) => *end = p,
            Draft::Shape(id) => {
                let mut delta = sub(p, self.start);
                // Shift makes a shape as wide as it is high. A note is so
                // without it.
                let note = ed.get(id).is_some_and(|e| e.kind == Kind::StickyNote);
                if m.shift != note {
                    let side = delta[0].abs().max(delta[1].abs());
                    delta = delta.map(|v| side.copysign(v));
                }
                let a = if m.alt {
                    sub(self.start, delta)
                } else {
                    self.start
                };
                let b = Bounds::from_corners(a, add(self.start, delta));
                ed.edit(id, |e| {
                    (e.x, e.y, e.width, e.height) = (b.x1, b.y1, b.width(), b.height());
                });
            }
            Draft::Pencil(id, bounds) => {
                ed.edit(id, |e| {
                    let q = sub(p, self.start);
                    if e.points.last().is_none_or(|l| dist(*l, q) >= 0.5 * px) {
                        e.points.push(q);
                        if e.simulate_pressure == Some(false) {
                            e.pressures.push(0.5);
                        }
                        bounds.include(p);
                        (e.width, e.height) = (bounds.width(), bounds.height());
                    }
                });
            }
            Draft::Linear(path) => {
                let mut points = path.points.clone();
                points.push(if path.closes(p, px) {
                    self.start
                } else if m.shift {
                    angle_point(path.last(), p)
                } else {
                    p
                });
                path.place(ed, &self.before, &points, attachment(m, p, px, midpoints));
            }
            Draft::Erase { last, ids, moved } if *last != p => {
                ed.scene.elements.clone_from(&self.before);
                if !*moved {
                    ids.clear();
                }
                *moved = true;
                let touched = erase_targets(ed, Some(*last), p, px);
                if m.alt {
                    ids.retain(|id| !touched.contains(id));
                } else {
                    ids.extend(touched);
                }
                *last = p;
                ed.delete(ids);
            }
            Draft::Erase { .. } | Draft::Pour => {}
        }
    }
}

impl Path {
    fn last(&self) -> Pt {
        self.points
            .last()
            .copied()
            .unwrap_or([self.element.x, self.element.y])
    }

    fn closes(&self, p: Pt, px: f64) -> bool {
        self.element.kind == Kind::Line
            && self.points.len() > 2
            && dist(p, self.points[0]) < 8. * px
    }

    fn place(&self, ed: &mut Editor, before: &Snapshot, points: &[Pt], attach: Option<Attach>) {
        let id = &self.element.id;
        // The preview may have bound both ends to other shapes. Restore
        // their original references before trying the next pair of targets.
        ed.scene.elements.clone_from(before);
        ed.scene.elements.push(self.element.clone());
        ed.edit(id, |e| set_global_points(e, points));
        if self.element.kind == Kind::Arrow
            && let [first, .., last] = points
        {
            ed.move_point(id, 0, *first, attach.map(|a| Attach { mouse: None, ..a }));
            if let Some(end) = ed.get(id).and_then(|e| e.points.len().checked_sub(1)) {
                ed.move_point(id, end, *last, attach);
            }
        }
    }
}

fn erase_targets(ed: &Editor, from: Option<Pt>, p: Pt, px: f64) -> Ids {
    let touched = from.map_or_else(|| ed.hit_all(p, 6. * px), |a| ed.touched(a, p, px));
    let mut ids = Ids::new();
    for id in touched {
        let id = ed
            .get(&id)
            .and_then(|e| e.container_id.clone())
            .unwrap_or(id);
        if from.is_some() {
            ids.extend(ed.whole_group(&id));
        } else {
            ids.insert(id);
        }
    }
    let mut all = ed.with_dependents(&ids);
    // Locked labels and their containers are inseparable. A hit on the
    // unlocked half must not erase the other half by following a binding.
    for e in ed.elements().iter().filter(|e| e.locked) {
        all.remove(&e.id);
        if let Some(id) = &e.container_id {
            all.remove(id);
        }
        if let Some(id) = e.bound_text_id() {
            all.remove(id);
        }
    }
    all
}
