//! Window-independent editing of an existing drawing.
use excalidraw_core::{
    gestures::{Canvas, Modifiers},
    model::{Element, Kind, Scene},
};
use std::sync::Arc;

#[test]
fn move_and_cancel() {
    let mut item = Element::new(Kind::Rectangle);
    item.background_color = "#ffc000".into();
    item.width = 200.;
    item.height = 100.;
    let mut c = Canvas::new(Scene {
        elements: vec![Arc::new(item)],
        ..Scene::default()
    });
    c.down([20., 30.], Modifiers::default(), 1, 1.);
    c.moved([50., 60.], Modifiers::default(), 1.);
    assert_eq!(c.ed.elements()[0].x, 30.);
    c.cancel();
    assert_eq!(c.ed.elements()[0].x, 0.);
    c.down([20., 30.], Modifiers::default(), 1, 1.);
    assert!(c.up([50., 60.], Modifiers::default(), 1.));
    assert_eq!(c.ed.elements()[0].x, 30.);
}

use excalidraw_core::{
    editor::{self, ArrowType, Ids},
    geom::{Bounds, Pt, add, dist, lerp, sub},
    gestures::angle_point,
    shape,
};
use serde_json::{Map, Value, json};

/// The user's existing drawing starts in the tests as a sequence of tool
/// gestures. Creation stays in this test binary. Drawing tools that are
/// outside this milestone, undo from the host, and snapping are separate.
fn relevant(name: &str) -> bool {
    if matches!(
        name,
        "move alt" | "duplicate" | "group lasso" | "embed enter"
    ) {
        return false;
    }
    [
        "lock ",
        "select ",
        "selection ",
        "move",
        "resize ",
        "rotate ",
        "nudge",
        "group ",
        "escape selection",
        "press past",
        "click stacked",
        "alt click",
        "delete ",
        "line ",
        "arrow ",
        "elbow ",
        "mid ",
        "bind ",
        "text",
        "label",
        "shape ",
        "double click",
        "selected double click",
        "unselected double click",
        "filled double click",
        "other selected double click",
        "frame ",
        "two in frame",
        "draw in frame",
        "draw partly in frame",
        "rectangle ",
        "ellipse ",
        "diamond ",
        "tool ",
        "hand clears selection",
        "lasso clears selection",
        "draw locked",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

// Individual differences recorded by the upstream comparison, narrowed
// to the properties that differ. See GLINT.md for the reasons.
const DIFFERENCES: &[(&str, &str)] = &[
    ("move esc", ".els.0.box.0"),
    ("move esc", ".els.0.box.1"),
    ("move esc", ".selected"),
    ("text small drag", ".els.0.box.1"),
    ("filled double click off", ".els.1.bg"),
];

fn compare(path: &str, expected: &Value, got: &Value, out: &mut Vec<(String, String)>) {
    match (expected, got) {
        (Value::Number(x), Value::Number(y)) => {
            let tolerance = if path.contains("points") || path.contains("box") {
                1.5
            } else {
                0.021
            };
            if (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() > tolerance {
                out.push((path.into(), format!("{expected} in Excalidraw, {got} here")));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                compare(&format!("{path}.{i}"), x, y, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().filter(|key| !b.contains_key(*key)) {
                out.push((format!("{path}.{key}"), "missing field".into()));
            }
            for (key, got) in b {
                compare(
                    &format!("{path}.{key}"),
                    a.get(key).unwrap_or(&Value::Null),
                    got,
                    out,
                );
            }
        }
        _ if expected != got => {
            out.push((path.into(), format!("{expected} in Excalidraw, {got} here")))
        }
        _ => {}
    }
}

#[test]
fn recorded_gestures_match_the_original() {
    let all: Map<String, Value> = serde_json::from_str(include_str!("scenarios.json")).unwrap();
    let reference: Map<String, Value> =
        serde_json::from_str(include_str!("original.json")).unwrap();
    assert_eq!(all.len(), 550);
    assert_eq!(reference.len(), 550);
    let mut failures = Vec::new();
    let mut count = 0;
    let mut exceptions = std::collections::BTreeSet::new();
    for (name, actions) in &all {
        if !relevant(name) {
            continue;
        }
        count += 1;
        let mut runner = Runner::new();
        for step in actions.as_array().unwrap() {
            runner.step(step);
        }
        let mut out = Vec::new();
        compare("", &reference[name], &runner.state(), &mut out);
        for (path, diff) in out {
            if DIFFERENCES.contains(&(name.as_str(), path.as_str())) {
                exceptions.insert(name);
            } else {
                failures.push(format!("{name} {path}: {diff}"));
            }
        }
    }
    println!(
        "Replayed {count} of {} scenarios. Recorded exceptions: {exceptions:?}",
        all.len()
    );
    assert_eq!(count, 295);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

struct Runner {
    canvas: Canvas,
    tool: String,
    previous: String,
    locked: bool,
    grid: bool,
    bind: bool,
    midpoint: bool,
    points: Option<(String, Vec<Pt>)>,
}

fn point(a: &Value) -> Pt {
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap()]
}
fn modifiers(a: &Value) -> Modifiers {
    Modifiers {
        ctrl: a["ctrl"] == true,
        shift: a["shift"] == true,
        alt: a["alt"] == true,
    }
}

impl Runner {
    fn new() -> Self {
        Self {
            canvas: Canvas::new(Scene::default()),
            tool: "selection".into(),
            previous: "selection".into(),
            locked: false,
            grid: false,
            bind: true,
            midpoint: true,
            points: None,
        }
    }

    fn state(&self) -> Value {
        let ed = &self.canvas.ed;
        let els = ed.elements();
        let ix = |id: &str| els.iter().position(|e| e.id == id);
        let mut selected: Vec<_> = ed.selected.iter().filter_map(|id| ix(id)).collect();
        selected.sort();
        let n = |x: f64| (x * 10.).round() / 10.;
        let r = |x: f64| (x * 100.).round() / 100.;
        let items:Vec<_>=els.iter().map(|e|{
            let link=|b:&Option<excalidraw_core::model::Binding>|b.as_ref().map(|b|{
                let p=b.fixed_point.unwrap_or([-9.,-9.]);
                json!([ix(&b.element_id),r(p[0]),r(p[1]),b.mode])
            });
            let mut item=json!({
                "type":e.kind,"box":[n(e.x),n(e.y),n(e.width),n(e.height)],"angle":(e.angle*1000.).round()/1000.,
                "bg":e.background_color,"stroke":e.stroke_color,"strokeWidth":e.stroke_width,"fill":e.fill_style,
                "opacity":e.opacity,"round":e.roundness.map(|v|v.kind),"start":link(&e.start_binding),
                "end":link(&e.end_binding),"container":e.container_id.as_deref().and_then(ix),
                "frame":e.frame_id.as_deref().and_then(ix),"groups":e.group_ids.len()
            });
            if !e.points.is_empty(){item["points"]=json!(e.points.iter().map(|p|p.map(n)).collect::<Vec<_>>());}
            if e.kind==Kind::Line {item["polygon"]=json!(editor::is_closed(e));}
            if e.kind==Kind::Freedraw {item["simulate"]=json!(e.simulate_pressure);}
            if e.kind==Kind::Arrow{
                item["heads"]=json!([e.start_arrowhead,e.end_arrowhead]);item["elbowed"]=json!(e.elbowed);
            }
            if e.is_text(){
                item["text"]=json!(e.text);item["size"]=json!(e.font_size);item["autoResize"]=json!(e.auto_resize);
                item["align"]=json!(format!("{} {}",e.text_align.as_deref().unwrap_or_default(),e.vertical_align.as_deref().unwrap_or_default()));
            }
            item
        }).collect();
        json!({"tool":self.tool,"locked":self.locked,"editing":self.canvas.editing().is_some(),
          "lineEditing":self.canvas.line_editing(),"multi":self.points.is_some(),"selected":selected,
          "bg":ed.style.background,"els":items,
          "popup":null,"scroll":[0,0],"toast":null,"error":null,"guides":null})
    }

    fn step(&mut self, a: &Value) {
        let pos = || [a[1].as_f64().unwrap(), a[2].as_f64().unwrap()];
        match a[0].as_str().unwrap() {
            "key" | "tkey" => self.key(a[1].as_str().unwrap(), modifiers(&a[2])),
            "grid" => self.grid = true,
            "bg" => self.canvas.ed.style.background = a[1].as_str().unwrap().into(),
            "hold" | "let" | "wait" => {}
            "nobind" => self.bind = false,
            "nomid" => self.midpoint = false,
            "tool" => {
                self.canvas.ed.selected.clear();
                self.tool = a[1].as_str().unwrap().into();
            }
            "click" => self.gesture(&[pos()], modifiers(&a[3])),
            "dbl" => {
                let p = pos();
                self.gesture(&[p], Modifiers::default());
                self.canvas.down(p, Modifiers::default(), 2, 1.);
                self.canvas.up(p, Modifiers::default(), 1.);
                // Double-clicking empty space is a text creation gesture.
                if self.canvas.editing().is_none() && self.canvas.ed.selected.is_empty() {
                    self.text(p, p, Modifiers::default());
                }
            }
            "drag" => {
                let path = a[1].as_array().unwrap();
                let mut points = vec![point(&path[0])];
                for w in path.windows(2) {
                    for i in 1..=4 {
                        points.push(lerp(point(&w[0]), point(&w[1]), f64::from(i) / 4.));
                    }
                }
                self.gesture(&points, modifiers(&a[2]));
            }
            "down" => self.canvas.down(pos(), modifiers(&a[3]), 1, 1.),
            "move" => {
                if let Some((id, points)) = &self.points {
                    let mut preview = points.clone();
                    preview.push(pos());
                    self.canvas
                        .ed
                        .edit(id, |e| editor::set_global_points(e, &preview));
                } else {
                    self.canvas.moved(pos(), modifiers(&a[3]), 1.);
                }
            }
            "up" => {
                self.canvas.up(pos(), modifiers(&a[3]), 1.);
            }
            "type" | "retype" => {
                let id = self.canvas.editing().expect("a field");
                let mut text = self.canvas.ed.get(id).unwrap().source_text().to_owned();
                if a[0] == "retype" {
                    text.clear();
                }
                text.push_str(a[1].as_str().unwrap());
                self.canvas.typed(&text);
            }
            _ => panic!("unexpected step {a}"),
        }
    }

    fn key(&mut self, key: &str, m: Modifiers) {
        if self.canvas.editing().is_some() {
            assert!(key == "Escape" || (key == "Enter" && m.ctrl));
            self.canvas.end_typing();
            self.done();
            return;
        }
        if let Some((id, pts)) = self.points.take() {
            if matches!(key, "Escape" | "Enter") {
                if pts.len() < 2 {
                    self.canvas.ed.delete(&Ids::from([id]));
                } else {
                    self.place(&id, &pts, *pts.last().unwrap(), m);
                }
                if !self.locked {
                    self.tool = "selection".into();
                }
            } else {
                self.points = Some((id, pts));
            }
            return;
        }
        match key {
            "a" if m.ctrl => {
                self.canvas.action("selectAll");
            }
            "g" if m.ctrl => self.canvas.ed.group_selected(),
            "ArrowRight" | "ArrowLeft" | "ArrowDown" | "ArrowUp" => {
                let dir = key.strip_prefix("Arrow").unwrap();
                let command = if m.shift {
                    format!("shift{dir}")
                } else {
                    dir.to_lowercase()
                };
                self.canvas.action(&command);
            }
            "Enter" => {
                self.canvas.action("enter");
            }
            "Delete" | "Backspace" => {
                self.canvas.action("delete");
                self.tool = "selection".into();
            }
            "Escape" => {
                self.canvas.cancel();
                self.tool = "selection".into();
            }
            "q" => self.locked = !self.locked,
            "v" => self.tool = "selection".into(),
            "h" if self.tool == "hand" => self.tool = self.previous.clone(),
            _ => {
                self.canvas.ed.selected.clear();
                if key == "a" && self.tool == "arrow" {
                    let arrow = &mut self.canvas.ed.style.arrow;
                    *arrow = match arrow {
                        ArrowType::Round => ArrowType::Elbow,
                        ArrowType::Elbow => ArrowType::Sharp,
                        ArrowType::Sharp => ArrowType::Round,
                    };
                }
                self.previous = self.tool.clone();
                self.tool = match key {
                    "r" => "rectangle",
                    "d" => "diamond",
                    "o" => "ellipse",
                    "a" => "arrow",
                    "l" => "line",
                    "t" => "text",
                    "p" => "freedraw",
                    "h" => "hand",
                    "f" => "frame",
                    "n" => "stickynote",
                    _ => panic!("unsupported key {key}"),
                }
                .into();
            }
        }
    }

    fn done(&mut self) {
        if self.locked {
            self.canvas.ed.selected.clear();
        } else {
            self.tool = "selection".into();
        }
    }

    fn place(&mut self, id: &str, pts: &[Pt], mouse: Pt, mut m: Modifiers) {
        let ed = &mut self.canvas.ed;
        ed.edit(id, |e| editor::set_global_points(e, pts));
        if ed.get(id).unwrap().kind == Kind::Arrow {
            m.ctrl ^= !self.bind;
            let last = *pts.last().unwrap();
            let attach = m.attachment(mouse, 1.).map(|a| editor::Attach {
                midpoints: self.midpoint && !self.grid,
                ..a
            });
            ed.move_point(
                id,
                0,
                pts[0],
                attach.map(|a| editor::Attach { mouse: None, ..a }),
            );
            let end = ed.get(id).unwrap().points.len() - 1;
            ed.move_point(id, end, last, attach);
        }
    }

    fn text(&mut self, start: Pt, end: Pt, m: Modifiers) {
        let width = (end[0] - start[0]).abs();
        if width <= 36. {
            let ed = &mut self.canvas.ed;
            if self.bind != m.ctrl
                && let Some((arrow, first)) = ed.loose_end(start, 11.)
                && let Some(text) = ed.text_at_end(&arrow, first)
            {
                self.canvas.begin_text(&text);
                return;
            }
            if let Some(id) = ed
                .hit_all(start, 2.)
                .first()
                .filter(|id| ed.get(id).is_some_and(|e| e.is_text()))
            {
                self.canvas.begin_text(id);
                return;
            }
            let container = ed
                .elements()
                .iter()
                .rev()
                .find(|e| {
                    let center = if e.kind == Kind::Arrow {
                        editor::label_place(e)
                    } else {
                        shape::center(e)
                    };
                    !m.ctrl
                        && e.can_hold_text()
                        && e.bound_text_id().is_none()
                        && dist(center, start) < 30.
                })
                .map(|e| e.id.clone());
            if let Some(id) = container {
                self.canvas.begin_text(&id);
                return;
            }
        }
        let mut e = self.canvas.ed.new_element(Kind::Text, start);
        if width > 36. {
            e.x = start[0].min(end[0]);
            e.width = width;
            e.auto_resize = Some(false);
        } else if dist(start, end) <= 10. {
            e.y -= e.height / 2.;
        }
        let id = self.canvas.ed.add(e);
        self.canvas.ed.place_in_frame(&id, start);
        self.canvas.begin_text(&id);
    }

    fn gesture(&mut self, path: &[Pt], m: Modifiers) {
        let start = path[0];
        let end = *path.last().unwrap();
        if self.canvas.editing().is_some() {
            self.canvas.end_typing();
            self.done();
            self.canvas.ed.selected.clear();
            return;
        }
        if let Some((id, mut points)) = self.points.take() {
            let last = *points.last().unwrap();
            let line = self.canvas.ed.get(&id).unwrap().kind == Kind::Line;
            let looped = line && points.len() > 2 && dist(points[0], start) < 8.;
            let finishes = looped || (points.len() > 1 && dist(start, last) < 8.);
            if looped {
                points.push(points[0]);
            }
            let adds = !finishes && dist(last, end) >= 8.;
            if adds {
                points.push(if m.shift { angle_point(last, end) } else { end });
            }
            if points.len() > 1 {
                self.place(&id, &points, end, m);
            }
            let ed = &self.canvas.ed;
            let attached = ed
                .bind_target(end, 15., &id)
                .and_then(|id| ed.get(&id))
                .is_some_and(|e| {
                    (!m.ctrl == self.bind) && !line && !m.alt && !editor::encloses(e, end)
                });
            if finishes || adds && (ed.get(&id).unwrap().is_elbow() || attached) {
                if !self.locked {
                    self.tool = "selection".into();
                }
                if start == last {
                    self.canvas.down(start, m, 2, 1.);
                    self.canvas.up(start, m, 1.);
                }
            } else {
                self.points = Some((id, points));
            }
            return;
        }
        if self.tool == "selection" {
            let grid = self.grid;
            self.canvas.side_midpoints = self.midpoint;
            self.canvas.down(start, m, 1, 1.);
            // The binding preference affects only a dragged endpoint.
            let m = Modifiers {
                ctrl: m.ctrl ^ !self.bind,
                ..m
            };
            let origin = self
                .canvas
                .ed
                .bounds_of(&self.canvas.ed.selected)
                .map(|b| [b.x1, b.y1])
                .unwrap_or(start);
            let grid_point = |q: Pt| {
                if grid {
                    let snapped = add(origin, sub(q, start)).map(|x| (x / 20.).round() * 20.);
                    add(start, sub(snapped, origin))
                } else {
                    q
                }
            };
            for &p in &path[1..] {
                self.canvas.moved(grid_point(p), m, 1.);
            }
            self.canvas.up(grid_point(end), m, 1.);
            return;
        }
        if self.tool == "text" {
            return self.text(start, end, m);
        }
        let grid = |p: Pt| {
            if self.grid {
                p.map(|x| (x / 20.).round() * 20.)
            } else {
                p
            }
        };
        let a = grid(start);
        let b = grid(end);
        let kind = Kind::from(self.tool.clone());
        let mut e = self.canvas.ed.new_element(kind.clone(), a);
        if e.is_linear() {
            e.points.push([0., 0.]);
            let id = self.canvas.ed.add(e);
            let p = if m.shift { angle_point(a, b) } else { b };
            if a != b {
                self.place(&id, &[a, p], b, m);
            }
            self.canvas.ed.selected = Ids::from([id.clone()]);
            if dist(a, b) < 20. {
                self.points = Some((id, vec![a]));
                return;
            }
            self.canvas.ed.place_in_frame(&id, a);
            self.done();
            return;
        }
        if kind == Kind::Freedraw {
            // The recorded pointer exposes a pressure value.
            e.simulate_pressure = Some(false);
            let mut points = path.to_vec();
            points.push(end);
            editor::set_global_points(&mut e, &points);
            self.canvas.ed.add(e);
            return;
        }
        if kind == Kind::StickyNote {
            let id = self.canvas.ed.add(e);
            self.canvas.ed.finish_note(&id, a, true, false);
            self.canvas.begin_text(&id);
            return;
        }
        let mut delta = sub(b, a);
        if m.shift {
            let side = delta[0].abs().max(delta[1].abs());
            delta = delta.map(|v| side.copysign(v));
        }
        let bb = Bounds::from_corners(if m.alt { sub(a, delta) } else { a }, add(a, delta));
        if bb.width() == 0. || bb.height() == 0. {
            return;
        }
        (e.x, e.y, e.width, e.height) = (bb.x1, bb.y1, bb.width(), bb.height());
        let id = self.canvas.ed.add(e);
        if kind == Kind::Frame {
            self.canvas.ed.fill_frame(&id);
        }
        self.canvas.ed.selected = Ids::from([id.clone()]);
        self.canvas.ed.place_in_frame(&id, a);
        self.done();
    }
}

#[path = "cases/creation.rs"]
mod creation;
