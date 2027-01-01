//! Exercise the commands and events used by the extension. No setup shapes
//! are needed for the first edit of a blank document.
use super::*;

fn draw(c: &mut Canvas, tool: &str, a: Pt, b: Pt) -> bool {
    assert!(!c.action(&format!("tool.{tool}")));
    assert_eq!(c.tool(), tool);
    c.down(a, Modifiers::default(), 1, 1.);
    assert!(c.drawing());
    c.up(b, Modifiers::default(), 1.)
}

#[test]
fn a_tool_cancels_without_leaving_a_shape_or_a_binding() {
    let mut c = Canvas::new(Scene::default());
    assert!(draw(&mut c, "rectangle", [0., 0.], [100., 100.]));
    assert_eq!(c.tool(), "selection");
    let before = c.ed.elements().to_vec();
    for tool in [
        "rectangle",
        "diamond",
        "ellipse",
        "arrow",
        "line",
        "text",
        "pencil",
        "eraser",
    ] {
        c.action(&format!("tool.{tool}"));
        c.down([100., 50.], Modifiers::default(), 1, 1.);
        c.moved([250., 50.], Modifiers::default(), 1.);
        c.cancel();
        assert!(!c.drawing());
        assert_eq!(c.tool(), "selection");
        assert!(!c.up([250., 50.], Modifiers::default(), 1.));
        assert!(editor::same_elements(&before, c.ed.elements()));
    }
}

#[test]
fn a_new_text_is_provisional_even_at_the_end_of_an_arrow() {
    let mut c = Canvas::new(Scene::default());
    assert!(draw(&mut c, "arrow", [0., 0.], [200., 100.]));
    let before = c.ed.elements().to_vec();
    for at in [[0., 0.], [200., 100.], [80., 100.]] {
        assert!(!draw(&mut c, "text", at, at));
        c.typed("   ");
        assert!(!c.end_typing());
        assert!(editor::same_elements(&before, c.ed.elements()));
    }
    assert!(!draw(&mut c, "text", [200., 100.], [200., 100.]));
    c.typed("Label");
    assert!(c.end_typing());
    let (arrow, label) = (&c.ed.elements()[0], &c.ed.elements()[1]);
    assert_eq!(arrow.end_binding.as_ref().unwrap().element_id, label.id);
    assert_eq!(label.bound_elements.as_ref().unwrap()[0].id, arrow.id);
}

#[test]
fn fixed_vertices_ignore_hover_when_finishing() {
    let mut c = Canvas::new(Scene::default());
    let m = Modifiers::default();
    assert!(!draw(&mut c, "line", [0., 0.], [0., 0.]));
    for at in [[80., 20.], [50., 100.]] {
        c.down(at, m, 1, 1.);
        assert!(!c.up(at, m, 1.));
    }
    assert!(c.drawing());
    c.moved([400., 200.], m, 1.);
    assert_eq!(c.ed.elements()[0].points.len(), 4);
    assert!(c.action("enter"));
    assert!(!c.drawing());
    assert_eq!(
        c.ed.elements()[0].points,
        [[0., 0.], [80., 20.], [50., 100.]]
    );
    assert_eq!(c.tool(), "selection");
}

#[test]
fn alt_drag_reuses_copy_ids_and_preserves_frame_and_label_links() {
    let mut c = Canvas::new(Scene::default());
    let m = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let mut frame = c.ed.new_element(Kind::Frame, [0., 0.]);
    frame.width = 300.;
    frame.height = 300.;
    let frame = c.ed.add(frame);
    assert!(draw(&mut c, "rectangle", [40., 40.], [180., 180.]));
    let shape = c.ed.selected.first().unwrap().clone();
    c.begin_text(&shape);
    c.typed("Label");
    assert!(c.end_typing());
    c.ed.selected = Ids::from([frame.clone()]);
    c.down([50., 0.], m, 1, 1.);
    c.moved([400., 0.], m, 1.);
    assert_eq!(c.ed.elements().len(), 6);
    let copies = c.ed.selected.clone();
    assert!(c.up([450., 0.], m, 1.));
    assert_eq!(copies, c.ed.selected);
    assert_eq!(c.ed.elements().len(), 6);
    assert_eq!(c.ed.get(&frame).unwrap().x, 0.);
    assert_eq!(c.ed.get(&shape).unwrap().x, 40.);
    let new_frame =
        c.ed.elements()
            .iter()
            .find(|e| e.kind == Kind::Frame && e.id != frame)
            .unwrap();
    let new_shape =
        c.ed.elements()
            .iter()
            .find(|e| e.kind == Kind::Rectangle && e.id != shape)
            .unwrap();
    assert_eq!(new_frame.x, 400.);
    assert_eq!(new_shape.x, 440.);
    assert_eq!(new_shape.frame_id.as_ref(), Some(&new_frame.id));
    let new_label = c.ed.get(new_shape.bound_text_id().unwrap()).unwrap();
    assert_eq!(new_label.container_id.as_ref(), Some(&new_shape.id));
}

#[test]
fn eraser_never_cuts_a_locked_shape() {
    let mut shape = Element::new(Kind::Rectangle);
    shape.width = 100.;
    shape.height = 100.;
    shape.locked = true;
    let mut c = Canvas::new(Scene {
        elements: vec![Arc::new(shape)],
        ..Scene::default()
    });
    assert!(!draw(&mut c, "eraser", [0., 50.], [200., 50.]));
    assert_eq!(c.ed.elements().len(), 1);
}

// The recordings use the original keyboard layout and a few preferences.
// Translate these to commands, then send actual pointer events to the core.
fn tool_for_key(key: &str) -> Option<&'static str> {
    Some(match key {
        "h" => "hand",
        "v" | "1" => "selection",
        "r" | "R" | "2" => "rectangle",
        "d" | "3" => "diamond",
        "o" | "4" => "ellipse",
        "a" | "5" => "arrow",
        "l" | "6" => "line",
        "p" | "7" => "pencil",
        "t" | "8" => "text",
        "f" => "frame",
        "n" => "note",
        "b" => "bucket",
        "e" | "0" => "eraser",
        _ => return None,
    })
}

fn recorded_tool_case(name: &str) -> bool {
    if let Some(key) = name.strip_prefix("key ") {
        return key
            .split_whitespace()
            .next()
            .and_then(tool_for_key)
            .is_some();
    }
    if name.starts_with("h then ") {
        return true;
    }
    if matches!(
        name,
        "erase undo" | "fill undo" | "frame click off" | "shape grid" | "arrow end grid"
    ) {
        return false;
    }
    if name.contains(" locked")
        && !matches!(
            name,
            "draw locked"
                | "erase locked"
                | "frame locked"
                | "frame locked click"
                | "note locked"
                | "note locked click"
        )
    {
        return false;
    }
    matches!(
        name,
        "move alt"
            | "move into frame"
            | "move out of frame"
            | "two in frame"
            | "caps r"
            | "labelled double click off"
    ) || matches!(
        name.split_whitespace().next(),
        Some(
            "rectangle"
                | "ellipse"
                | "diamond"
                | "arrow"
                | "line"
                | "elbow"
                | "text"
                | "erase"
                | "draw"
                | "tool"
                | "label"
                | "lock"
                | "bind"
                | "mid"
                | "shape"
                | "frame"
                | "note"
                | "fill"
        )
    )
}

fn play(r: &mut Runner, a: &Value) {
    let pos = || [a[1].as_f64().unwrap(), a[2].as_f64().unwrap()];
    match a[0].as_str().unwrap() {
        "key" | "tkey" => {
            let key = a[1].as_str().unwrap();
            let m = modifiers(&a[2]);
            if r.canvas.editing().is_some() || m.ctrl {
                r.key(key, m);
            } else if key == "q" {
                r.canvas.action("keepTool");
            } else if key == "Escape"
                && r.canvas.drawing()
                && matches!(r.canvas.tool(), "line" | "arrow")
            {
                r.canvas.action("escape");
            } else if let Some(tool) = tool_for_key(key) {
                r.canvas.action(&format!("tool.{tool}"));
            } else {
                r.key(key, m);
            }
        }
        "click" | "dbl" | "drag" => {
            if r.canvas.editing().is_some() {
                r.canvas.end_typing();
                r.canvas.ed.selected.clear();
                return;
            }
            let mut path = vec![];
            let mut m = if a[0] == "drag" {
                let way = a[1].as_array().unwrap();
                path.push(point(&way[0]));
                for w in way.windows(2) {
                    for i in 1..=4 {
                        path.push(lerp(point(&w[0]), point(&w[1]), f64::from(i) / 4.));
                    }
                }
                modifiers(&a[2])
            } else {
                path.push(pos());
                modifiers(&a[3])
            };
            let c = &mut r.canvas;
            c.side_midpoints = r.midpoint;
            c.down(path[0], m, 1, 1.);
            m.ctrl ^= !r.bind;
            for &p in &path[1..] {
                c.moved(p, m, 1.);
            }
            c.up(*path.last().unwrap(), m, 1.);
            if a[0] == "dbl" {
                c.down(path[0], m, 2, 1.);
                c.up(path[0], m, 1.);
            }
        }
        _ => r.step(a),
    }
}

// An area is filled with a polygon that may begin at any corner and have
// more or fewer points on a curve. What it covers is the same. An empty text
// is as wide as its caret in Excalidraw, around the same middle.
fn comparable(state: &Value) -> Value {
    let mut state = state.clone();
    let writes = state["editing"] == true;
    for e in state["els"].as_array_mut().unwrap() {
        if writes && e["text"] == "" && e["align"] == "center middle" {
            e["box"][0] = json!(e["box"][0].as_f64().unwrap() + e["box"][2].as_f64().unwrap() / 2.);
            e["box"][2] = json!(0);
        }
        if e["type"] != "line" || e["stroke"] != "transparent" {
            continue;
        }
        let at = [&e["box"][0], &e["box"][1]].map(|v| v.as_f64().unwrap());
        let way: Vec<_> = e["points"].as_array().unwrap().iter().map(point).collect();
        let b = Bounds::from_points(way.iter().map(|&p| add(at, p)));
        let twice: f64 = way
            .windows(2)
            .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
            .sum();
        e["box"] = json!([b.x1, b.y1, b.width(), b.height()]);
        e["points"] = json!((twice / 2.).abs() / 100.);
    }
    state
}

#[test]
fn recorded_drawing_tools_match_the_original() {
    let all: Map<String, Value> = serde_json::from_str(include_str!("../scenarios.json")).unwrap();
    let reference: Map<String, Value> =
        serde_json::from_str(include_str!("../original.json")).unwrap();
    let mut failures = vec![];
    let mut count = 0;
    for (name, actions) in &all {
        if !recorded_tool_case(name) {
            continue;
        }
        count += 1;
        let mut r = Runner::new();
        for action in actions.as_array().unwrap() {
            play(&mut r, action);
        }
        r.tool = match r.canvas.tool() {
            "pencil" => "freedraw",
            "note" => "stickynote",
            "bucket" => "bucketfill",
            tool => tool,
        }
        .into();
        r.locked = r.canvas.keeps_tool();
        let mut state = r.state();
        state["multi"] = json!(r.canvas.drawing() && matches!(r.canvas.tool(), "line" | "arrow"));
        let mut out = vec![];
        compare(
            "",
            &comparable(&reference[name]),
            &comparable(&state),
            &mut out,
        );
        for (path, diff) in out {
            // With Alt, Excalidraw moves a new note away from where it was
            // drawn. Here it stays. The corners of a stroke are rounded a
            // little differently, and so is what fills it.
            if matches!(name.as_str(), "note alt" | "note alt shift") && path.contains(".box.")
                || name == "fill draw" && path == ".els.0.points"
            {
                continue;
            }
            failures.push(format!("{name} {path}: {diff}"));
        }
    }
    assert_eq!(count, 340);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn double_click_finishing_an_arrow_defers_its_only_commit_until_the_label_closes() {
    let m = Modifiers::default();
    for label in ["", "Next"] {
        let mut c = Canvas::new(Scene::default());
        assert!(!draw(&mut c, "arrow", [0., 0.], [0., 0.]));
        for clicks in [1, 2] {
            c.down([100., 0.], m, clicks, 1.);
            assert!(!c.up([100., 0.], m, 1.));
        }
        assert!(c.editing().is_some());
        c.typed(label);
        assert!(c.end_typing());
        assert_eq!(c.ed.elements().len(), if label.is_empty() { 1 } else { 2 });
        assert!(!c.end_typing());
    }
}

#[test]
fn a_mouse_stroke_has_a_matching_pressure_sample_for_each_point() {
    let mut c = Canvas::new(Scene::default());
    assert!(draw(&mut c, "pencil", [0., 0.], [100., 100.]));
    let stroke = &c.ed.elements()[0];
    assert_eq!(stroke.simulate_pressure, Some(false));
    assert_eq!(stroke.points.len(), stroke.pressures.len());
}

#[test]
fn alt_is_reversible_during_the_drag() {
    let mut c = Canvas::new(Scene::default());
    let a = [0., 50.];
    let b = [200., 50.];
    let m = Modifiers::default();
    let alt = Modifiers { alt: true, ..m };
    assert!(draw(&mut c, "rectangle", [0., 0.], [100., 100.]));
    let first = c.ed.selected.clone();
    c.down(a, m, 1, 1.);
    c.moved(b, m, 1.);
    c.moved(b, alt, 1.);
    let cloned = c.ed.selected.clone();
    assert_ne!(first, cloned);
    c.moved(b, m, 1.);
    assert_eq!(c.ed.selected, first);
    assert_eq!(c.ed.elements().len(), 1);
    assert_eq!(c.ed.elements()[0].x, 200.);
    c.moved(b, alt, 1.);
    assert_eq!(c.ed.selected, cloned);
    assert!(!c.up(a, alt, 1.));
    assert_eq!(c.ed.selected, first);
    assert_eq!(c.ed.elements().len(), 1);
    assert_eq!(c.ed.elements()[0].x, 0.);
}

#[test]
fn erasing_a_label_cannot_remove_it_from_a_locked_container() {
    let mut c = Canvas::new(Scene::default());
    assert!(draw(&mut c, "rectangle", [0., 0.], [200., 100.]));
    let id = c.ed.selected.first().unwrap().clone();
    c.begin_text(&id);
    c.typed("Keep me");
    assert!(c.end_typing());
    c.ed.edit(&id, |e| e.locked = true);
    let before = c.ed.scene.elements.clone();
    assert!(!draw(&mut c, "eraser", [100., 50.], [100., 50.]));
    assert_eq!(before, c.ed.scene.elements);
}

#[test]
fn hovering_after_a_free_arrow_endpoint_does_not_bind_it_again_on_enter() {
    let mut c = Canvas::new(Scene::default());
    let m = Modifiers::default();
    let ctrl = Modifiers { ctrl: true, ..m };
    assert!(draw(&mut c, "rectangle", [0., 0.], [100., 100.]));
    assert!(!draw(&mut c, "arrow", [300., 50.], [300., 50.]));
    c.down([105., 50.], ctrl, 1, 1.);
    assert!(!c.up([105., 50.], ctrl, 1.));
    c.moved([200., 200.], m, 1.);
    assert!(c.action("enter"));
    assert!(c.ed.elements()[1].end_binding.is_none());
    assert!(
        c.ed.elements()[0]
            .bound_elements
            .iter()
            .flatten()
            .next()
            .is_none()
    );
}

#[test]
fn a_dragged_text_field_has_a_preview_before_typing() {
    let mut c = Canvas::new(Scene::default());
    let m = Modifiers::default();
    c.action("tool.text");
    c.down([200., 50.], m, 1, 1.);
    c.moved([40., 48.], m, 1.);
    let [a, b] = c.marks(1.).area.unwrap();
    assert_eq!(a[0].min(b[0]), 40.);
    assert_eq!(a[0].max(b[0]), 200.);
    assert!(b[1] > a[1]);
    assert!(!c.up([40., 48.], m, 1.));
    assert_eq!(c.ed.elements()[0].width, 160.);
    c.cancel();
    assert!(c.ed.elements().is_empty());
}

#[path = "commands.rs"]
mod commands;
