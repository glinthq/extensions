//! Selection and editing in drawing coordinates. A drag is recomputed from
//! its starting snapshot, so missing intermediate pointer moves do not
//! change the result. The caller owns the document and all undo history.

mod creation;

use crate::editor::{
    Aim, Attach, Editor, Handle, Ids, Snapshot, global_points, is_closed, label_place,
    same_elements, set_global_points,
};
use crate::geom::{Bounds, Pt, add, dist, lerp, rotate, sub};
use crate::model::{Element, Kind, Scene};
use crate::{color, shape};
use creation::{Drawing, Tool};
use std::f64::consts::PI;

/// The platform's command modifier is passed as ctrl.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// Overlay geometry is in scene units. The host chooses handle sizes and colors.
#[derive(Default, Debug)]
pub struct Marks {
    pub frames: Vec<[Pt; 4]>,
    pub handles: Vec<Pt>,
    pub lines: Vec<[Pt; 2]>,
    pub area: Option<[Pt; 2]>,
}

/// Active interaction of a single view.
pub struct Canvas {
    pub ed: Editor,
    drag: Option<Drag>,
    tool: Tool,
    previous: Tool,
    /// The tool stays after a shape is drawn with it.
    keep: bool,
    drawing: Option<Drawing>,
    field: Option<Field>,
    line: Option<Line>,
    /// Whether an arrow near the middle of a side attaches at its center.
    pub side_midpoints: bool,
}

struct Field {
    id: String,
    before: Snapshot,
    editing: Snapshot,
    // Completing an arrow with a double click also starts its label.
    // An empty label leaves the new arrow in the document.
    unlabelled: Option<Snapshot>,
}

struct Line {
    id: String,
    points: Vec<usize>,
}

struct Drag {
    start: Pt,
    last: Pt,
    modifiers: Modifiers,
    selected: Ids,
    from: Snapshot,
    target: Target,
    changed: bool,
    copies: Option<Copies>,
}

struct Copies {
    original: Ids,
    copied: Ids,
    elements: Snapshot,
}

enum Target {
    Point(String, usize, Pt),
    Middle(String, usize),
    Resize(Handle, Pt),
    Rotate(Pt, f64),
    Move(Option<String>, bool),
    Box(Ids, bool),
    Insert,
}

fn direction(p: Pt, center: Pt) -> f64 {
    (p[1] - center[1]).atan2(p[0] - center[0])
}

/// Projection of a pointer onto the nearest fifteen-degree ray.
pub fn angle_point(origin: Pt, p: Pt) -> Pt {
    let step = PI / 12.;
    let a = (direction(p, origin) / step).round() * step;
    let d = sub(p, origin);
    let along = d[0] * a.cos() + d[1] * a.sin();
    add(origin, [along * a.cos(), along * a.sin()])
}

impl Modifiers {
    /// Attachment and aiming constraints for the end of an arrow.
    pub fn attachment(self, p: Pt, px: f64) -> Option<Attach> {
        (!self.ctrl).then_some(Attach {
            reach: (10. * px).clamp(15., 30.),
            midpoints: true,
            aim: if self.alt { Aim::Exact } else { Aim::Along },
            mouse: self.shift.then_some(p),
        })
    }
}

impl Canvas {
    /// Opens the in-memory view of the document.
    pub fn new(scene: Scene) -> Self {
        Self {
            ed: Editor::new(scene),
            drag: None,
            tool: Tool::Selection,
            previous: Tool::Selection,
            keep: false,
            drawing: None,
            field: None,
            line: None,
            side_midpoints: true,
        }
    }

    /// Goes on from another view of the same document, after it was changed
    /// elsewhere or undone. What is still there stays selected.
    pub fn resume(&mut self, old: &Canvas) {
        (self.tool, self.previous, self.keep) = (old.tool, old.previous, old.keep);
        self.side_midpoints = old.side_midpoints;
        self.ed.style = old.ed.style.clone();
        self.ed.open_group = old
            .ed
            .open_group
            .clone()
            .filter(|g| self.ed.elements().iter().any(|e| e.group_ids.contains(g)));
        // A label is selected through its shape, and a group as a whole.
        self.ed.selected = old
            .ed
            .selected
            .iter()
            .filter(|id| self.ed.get(id).is_some_and(|e| e.container_id.is_none()))
            .flat_map(|id| self.ed.group_of(id))
            .collect();
    }

    /// The id of the label or standalone text being edited.
    pub fn editing(&self) -> Option<&str> {
        self.field.as_ref().map(|f| f.id.as_str())
    }

    /// The selected line has its own point selection.
    pub fn line_editing(&self) -> bool {
        self.line.is_some()
    }

    fn single(&self) -> Option<&Element> {
        if self.ed.selected.len() != 1 {
            return None;
        }
        self.ed.get(self.ed.selected.first()?).map(AsRef::as_ref)
    }

    fn frame(&self, px: f64) -> Option<(Bounds, f64)> {
        if self.ed.selected.is_empty() {
            return None;
        }
        let (b, angle) = self
            .ed
            .transform_box(&self.ed.scene.elements, &self.ed.selected)?;
        let margin = if self.single().is_some_and(Element::is_linear) {
            12.
        } else {
            6.
        };
        Some((b.expand(px * margin), angle))
    }

    fn can_resize(&self) -> bool {
        !self
            .single()
            .is_some_and(|e| e.is_linear() && (e.points.len() < 3 || e.is_elbow()))
    }

    fn rotation(&self, b: Bounds, angle: f64, px: f64) -> Option<Pt> {
        if self.ed.selection().iter().any(|e| e.kind == Kind::Frame) {
            return None;
        }
        Some(rotate([b.center()[0], b.y1 - 16. * px], b.center(), angle))
    }

    fn vertices(&self, px: f64) -> Vec<(Pt, Target)> {
        let Some(e) = self.single().filter(|e| e.is_linear()) else {
            return vec![];
        };
        let pts = global_points(e);
        let mut out = Vec::new();
        for (i, &p) in pts.iter().enumerate().rev() {
            if !e.is_elbow() || i == 0 || i + 1 == pts.len() {
                out.push((p, Target::Point(e.id.clone(), i, p)));
            }
        }
        if !e.is_elbow() && (self.line.is_some() || pts.len() == 2) {
            let curve = (e.roundness.is_some() && pts.len() > 2).then(|| shape::centerline(e));
            for (i, w) in pts.windows(2).enumerate() {
                if dist(w[0], w[1]) < 40. * px {
                    continue;
                }
                let p = curve
                    .as_ref()
                    .and_then(|line| line.get(i * 12 + 6))
                    .map(|&p| rotate(add([e.x, e.y], p), shape::center(e), e.angle))
                    .unwrap_or_else(|| lerp(w[0], w[1], 0.5));
                out.push((p, Target::Middle(e.id.clone(), i + 1)));
            }
        }
        out
    }

    /// The box, handles, and any drag selection above the current layers.
    pub fn marks(&self, px: f64) -> Marks {
        let mut marks = Marks::default();
        if let Some(drawing) = &self.drawing {
            marks.area = drawing.text_area(&self.ed, px);
        }
        if let Some(Drag {
            start,
            last,
            target: Target::Box(..),
            ..
        }) = &self.drag
        {
            marks.area = Some([*start, *last]);
        }
        marks
            .handles
            .extend(self.vertices(px).into_iter().map(|(p, _)| p));
        if self.line.is_none()
            && let Some((b, a)) = self.frame(px)
        {
            let turn = |p| rotate(p, b.center(), a);
            marks.frames.push(b.corners().map(turn));
            if self.can_resize() {
                marks.handles.extend(Handle::ALL.map(|h| turn(h.at(b))));
                if let Some(p) = self.rotation(b, a, px) {
                    marks.lines.push([turn(Handle::N.at(b)), p]);
                    marks.handles.push(p);
                }
            }
        }
        marks
    }

    fn target(&self, p: Pt, px: f64) -> Target {
        if let Some((_, vertex)) = self
            .vertices(px)
            .into_iter()
            .find(|(q, _)| dist(*q, p) <= 11. * px)
        {
            return vertex;
        }
        let frame = self.frame(px);
        if self.line.is_none()
            && self.can_resize()
            && let Some((b, a)) = frame
        {
            let center = b.center();
            if self
                .rotation(b, a, px)
                .is_some_and(|q| dist(p, q) <= 6. * px)
            {
                return Target::Rotate(center, a);
            }
            let q = rotate(p, center, -a);
            let element = b.expand(
                -6. * px
                    * if self.single().is_some_and(Element::is_linear) {
                        2.
                    } else {
                        1.
                    },
            );
            let resize = |h: Handle| Target::Resize(h, sub(rotate(h.at(element), center, a), p));
            for h in Handle::ALL.into_iter().filter(|h| h.is_corner()) {
                if dist(h.at(b), q) <= 7. * px {
                    return resize(h);
                }
            }
            // In the element's coordinates each edge is axis-aligned.
            // Projecting onto it can round the other coordinate enough
            // to reject a press even inside a painted handle.
            let reach = 8. * px;
            let edge = element.expand(reach);
            let [x, y] = q;
            let across = (edge.x1..=edge.x2).contains(&x);
            let along = (edge.y1..=edge.y2).contains(&y);
            for (within, distance, h) in [
                (across, y - edge.y1, Handle::N),
                (along, x - edge.x2, Handle::E),
                (across, y - edge.y2, Handle::S),
                (along, x - edge.x1, Handle::W),
            ] {
                if within && distance.abs() < reach {
                    return resize(h);
                }
            }
        }
        if let Some(id) = self
            .ed
            .hit(p, 6. * px)
            .filter(|id| self.ed.get(id).is_some_and(|e| !e.locked))
        {
            return Target::Move(Some(id), false);
        }
        if frame.is_some_and(|(b, a)| b.contains(rotate(p, b.center(), -a)))
            && !self.single().is_some_and(Element::is_linear)
        {
            return Target::Move(None, true);
        }
        Target::Box(Ids::new(), false)
    }

    /// Suggested pointer for the exact same hit targets used on press.
    pub fn cursor(&self, p: Pt, px: f64) -> &'static str {
        if self.field.is_some() {
            return "text";
        }
        match self.tool {
            Tool::Selection => {}
            Tool::Text => return "text",
            Tool::Hand => return "grab",
            _ => return "crosshair",
        }
        let hovered;
        let target = if let Some(drag) = &self.drag {
            &drag.target
        } else {
            hovered = self.target(p, px);
            &hovered
        };
        self.cursor_for(target)
    }

    /// The cursor and mark scale for a hover. A camera change must not
    /// pull a visible handle out from under the pointer before a press.
    pub fn hover(&self, p: Pt, px: f64, painted: f64) -> (&'static str, f64) {
        if self.tool == Tool::Selection
            && self.field.is_none()
            && let Some(target) = self.painted_handle(p, px, painted)
        {
            return (self.cursor_for(&target), painted);
        }
        (self.cursor(p, px), px)
    }

    fn cursor_for(&self, target: &Target) -> &'static str {
        match target {
            Target::Move(..) => "move",
            Target::Resize(h, _) => {
                let (x, y) = h.dir();
                let a = self.single().map_or(0., |e| e.angle) + f64::from(y).atan2(f64::from(x));
                match ((a / (PI / 4.)).round().rem_euclid(4.)) as u8 {
                    0 => "resize-ew",
                    1 => "resize-nwse",
                    2 => "resize-ns",
                    _ => "resize-nesw",
                }
            }
            Target::Point(..) | Target::Middle(..) | Target::Insert => "pointer",
            Target::Rotate(..) => "crosshair",
            Target::Box(..) => {
                if self.drag.is_some() {
                    "crosshair"
                } else {
                    "default"
                }
            }
        }
    }

    fn below(&self, p: Pt, px: f64) -> Option<Ids> {
        let mut groups = vec![];
        for id in self.ed.hit_all(p, 6. * px) {
            let e = self.ed.get(&id)?;
            let group = self.ed.group_of(e.container_id.as_deref().unwrap_or(&id));
            if !group.is_empty() && !groups.contains(&group) {
                groups.push(group)
            }
        }
        let i = groups.iter().position(|g| g == &self.ed.selected)?;
        groups.get((i + 1) % groups.len()).cloned()
    }

    /// Begin a primary-button press. Glint handles panning before this call.
    pub fn down(&mut self, p: Pt, m: Modifiers, clicks: u32, px: f64) {
        self.down_with_marks(p, m, clicks, px, px);
    }

    // A camera zoom moves the squares immediately, but their centers
    // still come from the preceding answer until the next pointer event.
    // Only padded frame handles shift in drawing units. In particular,
    // a line's vertices must always use the current scale for hit testing.
    fn painted_handle(&self, p: Pt, px: f64, previous: f64) -> Option<Target> {
        if px == previous || self.line.is_some() || !self.can_resize() {
            return None;
        }
        let (frame, angle) = self.frame(previous)?;
        let center = frame.center();
        let inside = |q: Pt| (p[0] - q[0]).abs() <= 4. * px && (p[1] - q[1]).abs() <= 4. * px;
        if self.rotation(frame, angle, previous).is_some_and(inside) {
            return Some(Target::Rotate(center, angle));
        }
        let (element, _) = self.frame(0.)?;
        let h = Handle::ALL
            .into_iter()
            .filter(|h| inside(rotate(h.at(frame), center, angle)))
            .min_by(|a, b| {
                let distance = |h: Handle| dist(p, rotate(h.at(frame), center, angle));
                distance(*a).total_cmp(&distance(*b))
            })?;
        Some(Target::Resize(
            h,
            sub(rotate(h.at(element), center, angle), p),
        ))
    }

    /// Begin a press with the units per screen pixel of both the camera
    /// and the last selection marks supplied to the host.
    pub fn down_with_marks(&mut self, p: Pt, m: Modifiers, clicks: u32, px: f64, previous: f64) {
        if self.field.is_some() {
            return;
        }
        if self.drag.is_some() {
            self.cancel();
        }
        if self.tool != Tool::Selection {
            self.start_drawing(p, px);
            return;
        }
        if clicks >= 2 && !m.alt {
            self.double_click(p, m, px);
            return;
        }
        let mut target = self
            .painted_handle(p, px, previous)
            .unwrap_or_else(|| self.target(p, px));
        let selected = self.ed.selected.clone();
        let from = self.ed.scene.elements.clone();
        if let Some(line) = &mut self.line {
            match &target {
                Target::Point(_, index, _) => {
                    if !m.shift {
                        line.points.clear();
                    }
                    if !line.points.contains(index) {
                        line.points.push(*index)
                    }
                }
                Target::Middle(..) => line.points.clear(),
                _ if m.alt => {
                    let id = line.id.clone();
                    let n = self.ed.get(&id).map_or(0, |e| e.points.len());
                    self.ed.insert_point(&id, n, p);
                    line.points.clear();
                    target = Target::Insert;
                }
                _ => {
                    self.line = None;
                    return;
                }
            }
        }
        match &mut target {
            Target::Move(id, _) if m.ctrl => {
                let base = if m.shift {
                    selected.clone()
                } else {
                    Ids::new()
                };
                self.ed.selected = base.clone();
                if let Some(id) = id {
                    if !self.ed.selected.remove(id) {
                        self.ed.selected.insert(id.clone());
                    }
                    self.ed.open_innermost();
                }
                target = Target::Box(base, true);
            }
            Target::Move(Some(id), was) => {
                self.ed.stay_in_group(Some(id));
                let group = self.ed.group_of(id);
                *was = group.is_subset(&selected);
                if !*was && !(m.alt && !m.shift && self.below(p, px).is_some()) {
                    if !m.shift {
                        self.ed.selected.clear()
                    }
                    self.ed.selected.extend(group);
                }
            }
            Target::Box(base, _) => {
                self.ed.stay_in_group(None);
                if m.shift {
                    *base = selected.clone();
                }
                self.ed.selected = base.clone();
            }
            Target::Point(_, _, at) => *at = sub(*at, p),
            _ => {}
        }
        self.drag = Some(Drag {
            start: p,
            last: p,
            modifiers: m,
            selected,
            from,
            target,
            changed: false,
            copies: None,
        });
    }

    /// Preview, without a revision or a write. All coordinates are in drawing units.
    pub fn moved(&mut self, p: Pt, m: Modifiers, px: f64) {
        if let Some(d) = &mut self.drawing {
            d.preview(&mut self.ed, p, m, px, self.side_midpoints);
            return;
        }
        let Some(d) = &mut self.drag else { return };
        if d.last == p && d.modifiers == m {
            return;
        }
        d.last = p;
        d.modifiers = m;
        // Returning to the grab point must not leave approximated arrow
        // paths, resized labels, or a newly inserted vertex in the file.
        if p == d.start && !matches!(d.target, Target::Box(..) | Target::Insert) {
            self.ed.scene.elements.clone_from(&d.from);
            if let Some(copies) = &d.copies {
                self.ed.selected.clone_from(&copies.original);
            }
            return;
        }
        match &d.target {
            Target::Box(base, deep) => {
                if *deep && dist(d.start, p) < 3. * px {
                    return;
                }
                self.ed.stay_in_group(None);
                self.ed.selected = base.clone();
                self.ed.selected.extend(self.ed.boxed(
                    Bounds::from_corners(d.start, p),
                    false,
                    *deep || m.ctrl,
                ));
                if *deep || m.ctrl {
                    self.ed.open_innermost();
                }
            }
            Target::Move(..) => {
                if !d.changed && dist(p, d.start) < 3. * px {
                    return;
                }
                let mut delta = sub(p, d.start);
                if m.shift {
                    delta[usize::from(delta[0].abs() > delta[1].abs())] = 0.;
                }
                // Allocate ids once per drag. Releasing Alt should move the
                // originals again, including all their original bindings.
                let from = if m.alt {
                    let copies = d.copies.get_or_insert_with(|| {
                        self.ed.scene.elements.clone_from(&d.from);
                        let original = self.ed.selected.clone();
                        self.ed.duplicate([0., 0.]);
                        Copies {
                            original,
                            copied: self.ed.selected.clone(),
                            elements: self.ed.scene.elements.clone(),
                        }
                    });
                    self.ed.selected.clone_from(&copies.copied);
                    &copies.elements
                } else {
                    if let Some(copies) = &d.copies {
                        self.ed.selected.clone_from(&copies.original);
                    }
                    &d.from
                };
                self.ed.translate(from, &self.ed.selected.clone(), delta);
                d.changed = true;
            }
            Target::Resize(h, offset) => {
                // A note's text grows with it from a corner, unless with Shift.
                let keep = match &self.ed.selection()[..] {
                    [e] if e.kind == Kind::StickyNote => h.is_corner(),
                    all => all.iter().all(|e| e.kind == Kind::Image),
                };
                self.ed.resize(
                    &d.from,
                    &self.ed.selected.clone(),
                    *h,
                    add(p, *offset),
                    m.shift != keep,
                    m.alt,
                );
                d.changed = true;
            }
            Target::Rotate(center, base) => {
                let mut a = direction(p, *center) - direction(d.start, *center);
                if m.shift {
                    let step = PI / 12.;
                    a = ((base + a) / step).round() * step - base;
                }
                self.ed
                    .rotate(&d.from, &self.ed.selected.clone(), *center, a);
                d.changed = true;
            }
            Target::Point(id, i, offset) => {
                self.ed.scene.elements.clone_from(&d.from);
                let mut point = add(p, *offset);
                if m.shift
                    && let Some(e) = self.ed.get(id)
                {
                    let neighbor = if *i == 0 { 1 } else { *i - 1 };
                    if let Some(&from) = global_points(e).get(neighbor) {
                        point = angle_point(from, point)
                    }
                }
                let attach = m.attachment(p, px).map(|a| Attach {
                    midpoints: self.side_midpoints,
                    ..a
                });
                self.ed.move_point(id, *i, point, attach);
                d.changed = true;
            }
            Target::Middle(id, i) => {
                let threshold = if self.line.is_some() { 1. } else { 10. };
                if !d.changed && dist(p, d.start) < threshold * px {
                    return;
                }
                self.ed.scene.elements.clone_from(&d.from);
                self.ed.insert_point(id, *i, p);
                if let Some(line) = &mut self.line {
                    line.points = vec![*i];
                }
                d.changed = true;
            }
            Target::Insert => {}
        }
    }

    /// Ends a gesture, accounting for a final position even without a move.
    /// Returns whether this event finished an edit.
    pub fn up(&mut self, p: Pt, m: Modifiers, px: f64) -> bool {
        self.moved(p, m, px);
        if let Some(d) = self.drawing.take() {
            return self.release_drawing(d, p, m, px);
        }
        let Some(d) = self.drag.take() else {
            return false;
        };
        if let Target::Move(clicked, was) = d.target {
            if d.changed {
                if p == d.start {
                    return false;
                }
                self.ed.update_frames(&self.ed.selected.clone(), p);
            } else if m.alt
                && !m.ctrl
                && !m.shift
                && clicked.is_some()
                && let Some(next) = self.below(p, px)
            {
                self.ed.selected = next;
            } else if let Some(id) = clicked {
                if was {
                    let group = self.ed.group_of(&id);
                    if m.shift {
                        self.ed.selected.retain(|i| !group.contains(i));
                    } else {
                        let alone = self.ed.selected.len() == 1 && self.ed.selected.contains(&id);
                        self.ed.selected = group;
                        if alone
                            && !m.alt
                            && !m.ctrl
                            && let Some(text) = self.ed.hit_all(d.start, px * 2.).first().cloned()
                            && self.ed.get(&text).is_some_and(|e| e.is_text())
                        {
                            self.begin_text(&text);
                        }
                    }
                }
            } else if !m.shift {
                self.ed.selected.clear();
            }
        }
        self.field.is_none() && !same_elements(self.ed.elements(), &d.from)
    }

    /// Escape or focus loss. A live field is completed separately by Glint.
    pub fn cancel(&mut self) {
        if self.tool != Tool::Selection {
            if let Some(d) = self.drawing.take() {
                self.ed.scene.elements = d.before;
            }
            self.ed.selected.clear();
            self.tool = if matches!(self.tool, Tool::Eraser | Tool::Hand) {
                self.previous
            } else {
                Tool::Selection
            };
        } else if let Some(d) = self.drag.take() {
            self.ed.scene.elements = d.from;
            self.ed.selected = d.selected;
        } else if let Some(field) = self.field.take() {
            self.ed.scene.elements = field.before;
        } else if self.line.take().is_none() && !self.ed.leave_group() {
            self.ed.selected.clear();
        }
    }

    fn double_click(&mut self, p: Pt, m: Modifiers, px: f64) {
        if self.line.is_some() {
            return;
        }
        let hit = self.ed.hit(p, 6. * px);
        if let Some(id) = &hit
            && self.ed.get(id).is_some_and(|e| !e.locked)
        {
            if self.ed.enter_group(id) {
                return;
            }
            if self
                .ed
                .get(id)
                .is_some_and(|e| e.kind == Kind::Line || (m.ctrl && e.is_linear() && !e.is_elbow()))
            {
                self.ed.selected = Ids::from([id.clone()]);
                self.line = Some(Line {
                    id: id.clone(),
                    points: vec![],
                });
                return;
            }
        }
        if let Some(id) = self.ed.hit_all(p, 2. * px).first().cloned()
            && self.ed.get(&id).is_some_and(|e| e.is_text())
        {
            self.begin_text(&id);
            return;
        }
        if m.ctrl {
            return;
        }
        // A transparent shape can still take a label at its center.
        let container = self
            .ed
            .elements()
            .iter()
            .rev()
            .find(|e| {
                if e.locked || !e.can_hold_text() || !self.ed.visible_in_frame(e, p) {
                    return false;
                }
                let mid = if e.kind == Kind::Arrow {
                    label_place(e)
                } else {
                    shape::center(e)
                };
                let inside = if e.kind == Kind::Arrow {
                    self.ed.hits(e, p, 6. * px)
                } else {
                    shape::scene_bounds(e).contains(p)
                };
                inside
                    && (dist(p, mid) < 30.
                        || e.bound_text_id().is_some()
                        || !color::is_transparent(&e.background_color)
                        || self.ed.hits(e, p, 6. * px))
            })
            .map(|e| e.id.clone());
        if let Some(id) = container {
            self.begin_text(&id);
        } else if hit.is_none() {
            self.write_at(p, p, m, px, self.ed.scene.elements.clone());
        }
    }

    /// Start writing a text or its container's label. New labels are provisional.
    pub fn begin_text(&mut self, id: &str) {
        let Some(e) = self.ed.get(id).filter(|e| !e.locked) else {
            return;
        };
        if e.container_id
            .as_ref()
            .and_then(|id| self.ed.get(id))
            .is_some_and(|c| c.locked)
        {
            return;
        }
        let before = self.ed.scene.elements.clone();
        let target = if e.is_text() {
            Some(id.to_owned())
        } else {
            self.ed.ensure_label(id)
        };
        if let Some(id) = target
            && self.ed.get(&id).is_some_and(|e| !e.locked)
        {
            self.field = Some(Field {
                id,
                before,
                editing: self.ed.scene.elements.clone(),
                unlabelled: None,
            });
            self.line = None;
            self.ed.selected.clear();
        }
    }

    /// Replaces the whole draft, including an input method's composition.
    pub fn typed(&mut self, text: &str) {
        if let Some(field) = &self.field {
            // Replacing a long draft by a short one must also undo any
            // temporary growth of its container, including its arrows.
            self.ed.scene.elements.clone_from(&field.editing);
            if self
                .ed
                .get(&field.id)
                .is_some_and(|e| e.source_text() != text)
            {
                self.ed.type_text(&field.id, text);
            }
        }
    }

    /// Commits a label or removes an emptied text, keeping both binding ends.
    pub fn end_typing(&mut self) -> bool {
        let Some(Field {
            id,
            before,
            unlabelled,
            ..
        }) = self.field.take()
        else {
            return false;
        };
        let Some(t) = self.ed.get(&id) else {
            return false;
        };
        let container = t.container_id.clone();
        let empty = t.source_text().trim().is_empty();
        // With a tool that stays, the next shape begins with nothing selected.
        let select = |ids: Ids| {
            if self.tool == Tool::Selection {
                ids
            } else {
                Ids::new()
            }
        };
        if empty {
            if !before.iter().any(|e| e.id == id) {
                let new_arrow = unlabelled.is_some();
                self.ed.scene.elements = unlabelled.unwrap_or(before);
                self.ed.selected = select(container.into_iter().collect());
                return new_arrow;
            }
            self.ed.scene.elements.clone_from(&before);
            self.ed.delete(&Ids::from([id]));
            self.ed.selected = select(container.into_iter().collect());
        } else {
            self.ed.selected = select(Ids::from([container.unwrap_or(id)]));
        }
        !same_elements(&before, self.ed.elements())
    }

    fn delete_points(&mut self) {
        let Some(line) = self.line.as_mut() else {
            return;
        };
        let Some(e) = self.ed.get(&line.id) else {
            return;
        };
        if line.points.is_empty() {
            return;
        }
        let mut pts = global_points(e);
        let closed = is_closed(e);
        if closed && (line.points.contains(&0) || line.points.contains(&(pts.len() - 1))) {
            line.points.extend([0, pts.len() - 1]);
        }
        let mut i = 0;
        pts.retain(|_| {
            i += 1;
            !line.points.contains(&(i - 1))
        });
        if closed && line.points.contains(&0) {
            pts.extend(pts.first().copied());
        }
        let id = line.id.clone();
        if pts.len() < 2 {
            self.ed.delete(&Ids::from([id]));
            self.line = None;
        } else {
            self.ed.edit(&id, |e| set_global_points(e, &pts));
            self.ed.refresh(&[id].into());
            line.points.clear();
        }
    }

    /// Whether the selection is a line or an arrow with points to edit one by one.
    pub fn has_points(&self) -> bool {
        self.single()
            .is_some_and(|e| e.is_linear() && !e.is_elbow())
    }

    /// Whether the tool stays after a shape is drawn with it.
    pub fn keeps_tool(&self) -> bool {
        self.keep
    }

    fn toggle_points(&mut self) {
        self.line = match (self.line.take(), self.single()) {
            (None, Some(e)) if self.has_points() => Some(Line {
                id: e.id.clone(),
                points: vec![],
            }),
            _ => None,
        };
    }

    /// Runs a command suffix from the view manifest. True means commit.
    pub fn action(&mut self, id: &str) -> bool {
        if self.field.is_some() || self.drag.is_some() {
            return false;
        }
        if self.drawing.is_some() {
            return matches!(id, "enter" | "escape") && self.finish_line();
        }
        if let Some(tool) = id.strip_prefix("tool.") {
            self.choose_tool(tool);
            return false;
        }
        match id {
            "selectAll" => {
                self.tool = Tool::Selection;
                self.line = None;
                self.ed.select_all();
                false
            }
            "enter" => {
                if self.line.is_some() || self.single().is_some_and(|e| e.kind == Kind::Line) {
                    self.toggle_points();
                } else if let Some(id) = self.single().map(|e| e.id.clone()) {
                    self.begin_text(&id);
                }
                false
            }
            "editPoints" => {
                self.toggle_points();
                false
            }
            "keepTool" => {
                self.keep = !self.keep;
                if !self.keep {
                    self.choose_tool("selection");
                }
                false
            }
            "duplicate" => {
                if self.ed.selected.is_empty() {
                    return false;
                }
                // Point indices belong to the original line. Delete after
                // duplication must operate on the newly selected copy.
                self.line = None;
                let before = self.ed.elements().len();
                self.ed.duplicate([10., 10.]);
                self.ed.elements().len() != before
            }
            "delete" => {
                let before = self.ed.scene.elements.clone();
                if self.line.is_some() {
                    self.delete_points()
                } else {
                    self.ed.delete_selected()
                }
                !same_elements(&before, self.ed.elements())
            }
            _ => {
                let direction = match id {
                    "left" | "shiftLeft" => [-1., 0.],
                    "right" | "shiftRight" => [1., 0.],
                    "up" | "shiftUp" => [0., -1.],
                    "down" | "shiftDown" => [0., 1.],
                    _ => return false,
                };
                if self.ed.selected.is_empty() {
                    return false;
                }
                let step = if id.starts_with("shift") { 5. } else { 1. };
                self.ed.nudge([direction[0] * step, direction[1] * step]);
                true
            }
        }
    }
}
