//! Events through the guest API, with the document kept by the caller.

use excalidraw::Excalidraw;
use glint_extension_api::{Answer, Button, Event, Extension, Phase, Pointer, ViewFile};
use serde_json::Value;

const VIEW: &str = "excalidraw.drawing";

fn send(session: u64, event: Event) -> Answer {
    Excalidraw::edit(VIEW.into(), session, event).expect("an answer")
}

fn start(session: u64, text: &str) -> Answer {
    send(
        session,
        Event::Opened(ViewFile {
            name: "flow.excalidraw".into(),
            text: text.into(),
            dark: false,
        }),
    )
}

fn pointer(phase: Phase, x: f64, y: f64) -> Event {
    Event::Pointer(Pointer {
        phase,
        x,
        y,
        button: Button::Left,
        shift: false,
        alt: false,
        control: false,
        command: false,
        clicks: 1,
        units_per_pixel: 1.,
    })
}

fn apply(text: &mut String, answer: &Answer) {
    let mut at = 0;
    for edit in &answer.edits {
        assert!(at <= edit.start && edit.start <= edit.end);
        at = edit.end;
    }
    for edit in answer.edits.iter().rev() {
        text.replace_range(
            usize::try_from(edit.start).unwrap()..usize::try_from(edit.end).unwrap(),
            &edit.text,
        );
    }
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).unwrap();
}

fn action(id: &str) -> Event {
    Event::Action(format!("excalidraw.{id}"))
}
fn draw(n: u64, text: &mut String, tool: &str, x: f64) {
    let chosen = send(n, action(&format!("tool.{tool}")));
    assert!(
        chosen
            .actions
            .iter()
            .any(|a| a.id == format!("excalidraw.tool.{tool}") && a.on)
    );
    assert!(send(n, pointer(Phase::Down, x, 50.)).edits.is_empty());
    assert!(
        send(n, pointer(Phase::Move, x + 100., 120.))
            .edits
            .is_empty()
    );
    let drawn = send(n, pointer(Phase::Up, x + 100., 120.));
    assert!(!drawn.edits.is_empty());
    apply(text, &drawn);
    assert!(
        drawn
            .actions
            .iter()
            .any(|a| a.id == "excalidraw.tool.selection" && a.on)
    );
}
fn read(text: &str) -> Value {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap()
}
fn pasted(text: String) -> Event {
    Event::Paste(glint_extension_api::Paste {
        text,
        at: glint_extension_api::Point { x: 250., y: 110. },
    })
}
#[test]
fn a_first_shape_and_a_second_edit_in_empty_or_retired_drawings() {
    for s in [
        "",
        "\u{feff}  \n",
        r#"{"type":"excalidraw","other": true}"#,
        r#"{"type":"excalidraw","elements":null}"#,
        r#"{"type":"excalidraw","elements":[  ]}"#,
        r#"{"type":"excalidraw","elements":[{"id":"old", "isDeleted":true},42]}"#,
    ] {
        let mut text = s.to_owned();
        start(1, s);
        draw(1, &mut text, "rectangle", 10.);
        apply(&mut text, &send(1, action("right")));
        draw(1, &mut text, "ellipse", 150.);
        let v = read(&text);
        let a = v["elements"].as_array().unwrap();
        assert_eq!(v["type"], "excalidraw");
        assert_eq!(a[a.len() - 2]["x"], 11);
        assert_eq!(a.last().unwrap()["type"], "ellipse");
        assert!(
            a[a.len() - 2]["index"].as_str().unwrap()
                < a.last().unwrap()["index"].as_str().unwrap()
        );
        if s.contains("other") {
            assert!(text.contains("\"other\": true"));
        }
        if s.contains("old") {
            assert!(text.contains(r#"{"id":"old", "isDeleted":true},42"#));
        }
        assert_eq!(start(2, &text).changed.len(), 2);
    }
}
#[test]
fn styles_change_selected_and_new_shapes_and_bound_text() {
    let mut text = String::new();
    start(2, &text);
    for name in [
        "stroke.blue",
        "background.yellow",
        "width.bold",
        "line.dashed",
        "fill.hachure",
        "roughness.2",
    ] {
        assert!(send(2, action(name)).edits.is_empty());
    }
    draw(2, &mut text, "diamond", 10.);
    apply(&mut text, &send(2, action("stroke.red")));
    let e = &read(&text)["elements"][0];
    assert_eq!(e["strokeColor"], "#e03131");
    assert_eq!(e["backgroundColor"], "#ffec99");
    assert_eq!(e["strokeWidth"], 4);
    assert_eq!(e["fillStyle"], "hachure");
    assert_eq!(e["strokeStyle"], "dashed");
    assert_eq!(e["roughness"], 2);
    send(2, action("enter"));
    send(2, Event::Typed("Счёт".into()));
    apply(&mut text, &send(2, Event::TypingEnded));
    send(2, action("selectAll"));
    apply(&mut text, &send(2, action("size.28")));
    assert_eq!(read(&text)["elements"][1]["fontSize"], 28);
    draw(2, &mut text, "rectangle", 300.);
    assert_eq!(read(&text)["elements"][2]["strokeColor"], "#e03131");
}
#[test]
fn clipboard_cut_paste_duplicate_and_new_ids_preserve_ties() {
    let mut text = String::new();
    start(3, "");
    assert!(send(3, Event::Copy).clipboard.is_none());
    draw(3, &mut text, "rectangle", 10.);
    send(3, action("enter"));
    send(3, Event::Typed("Label".into()));
    apply(&mut text, &send(3, Event::TypingEnded));
    send(3, action("selectAll"));
    let copy = send(3, Event::Copy).clipboard.unwrap();
    assert_eq!(read(&copy)["type"], "excalidraw/clipboard");
    assert_eq!(read(&copy)["elements"].as_array().unwrap().len(), 2);
    apply(&mut text, &send(3, action("duplicate")));
    let cut = send(3, Event::Cut);
    assert!(cut.clipboard.is_some());
    apply(&mut text, &cut);
    assert_eq!(read(&text)["elements"][2]["isDeleted"], true);
    apply(&mut text, &send(3, pasted(copy)));
    apply(&mut text, &send(3, action("right")));
    let v = read(&text);
    let e = v["elements"].as_array().unwrap();
    assert_eq!(e.len(), 6);
    assert_ne!(e[4]["id"], e[0]["id"]);
    assert_eq!(e[4]["boundElements"][0]["id"], e[5]["id"]);
    assert_eq!(e[5]["containerId"], e[4]["id"]);
    assert!(
        e.windows(2)
            .all(|pair| pair[0]["index"].as_str().unwrap() < pair[1]["index"].as_str().unwrap())
    );
    assert!(send(3, pasted("plain".into())).edits.is_empty());
    assert_eq!(start(4, &text).changed.len(), 4);
}
#[test]
fn stack_commands_preserve_neighbours_and_survive_reopening() {
    let one =
        r#"{ "id":"one", "type":"rectangle","width":100,"height":50,"index":"a0","custom":1.00 }"#;
    let two = r#"{"id":"two", "type":"ellipse","width":100,"height":50,"index":"a1"}"#;
    let mut text = format!(r#"{{"type":"excalidraw","elements":[{one},false,{two}]}}"#);
    start(4, &text);
    draw(4, &mut text, "rectangle", 300.);
    for (name, pos) in [("backward", 2), ("back", 0), ("forward", 2), ("front", 3)] {
        apply(&mut text, &send(4, action(name)));
        assert!(text.contains(one) && text.contains(two), "{text}");
        let v = read(&text);
        assert_eq!(v["elements"][pos]["x"], 300, "{name}");
        let indices: Vec<_> = v["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["index"].as_str())
            .collect();
        assert!(indices.windows(2).all(|p| p[0] < p[1]), "{indices:?}");
        assert_eq!(start(5, &text).changed.len(), 3);
    }
}

#[test]
fn pasting_a_picture_keeps_only_its_own_data_and_preserves_existing_files() {
    let image =
        r#"{"id":"icon","type":"image","x":20,"y":20,"width":40,"height":40,"fileId":"pic"}"#;
    let file = r#"{"id":"pic","mimeType":"image/png","dataURL":"data:image/png;base64,AA=="}"#;
    let source = format!(
        r#"{{"type":"excalidraw","elements":[{image}],"files":{{"pic":{file},"other":{file}}}}}"#
    );
    start(6, &source);
    send(6, action("selectAll"));
    let copy = send(6, Event::Copy).clipboard.unwrap();
    assert!(!copy.contains("other"));
    for s in [
        "",
        r#"{"type":"excalidraw","files":{"preserved": 13},"elements":[]}"#,
        r#"{"type":"excalidraw","elements":[],"files":null}"#,
        r#"{"type":"excalidraw"}"#,
    ] {
        let mut text = s.to_owned();
        start(7, s);
        apply(&mut text, &send(7, pasted(copy.clone())));
        apply(&mut text, &send(7, action("right")));
        apply(&mut text, &send(7, pasted(copy.clone())));
        if s.contains("preserved") {
            assert!(text.contains("\"preserved\": 13"));
        }
        let v = read(&text);
        assert_eq!(v["files"]["pic"]["dataURL"], "data:image/png;base64,AA==");
        assert_eq!(text.matches("base64").count(), 1);
        assert_eq!(start(8, &text).changed.len(), 2);
    }
}

#[test]
fn a_line_copy_exits_point_editing_and_keeps_explicit_arrowheads() {
    let mut text = String::new();
    start(31, "");
    draw(31, &mut text, "line", 10.);
    send(31, action("enter"));
    send(31, pointer(Phase::Down, 10., 50.));
    send(31, pointer(Phase::Up, 10., 50.));
    apply(&mut text, &send(31, action("duplicate")));
    apply(&mut text, &send(31, action("delete")));
    assert_ne!(read(&text)["elements"][0]["isDeleted"], true);
    assert_eq!(read(&text)["elements"][1]["isDeleted"], true);
    let mut arrow=r#"{"type":"excalidraw","elements":[{"id":"arrow","type":"arrow","points":[[0,0],[100,0]],"width":100,"height":0,"endArrowhead":null}]}"#.to_string();
    start(32, &arrow);
    send(32, action("selectAll"));
    apply(&mut arrow, &send(32, action("duplicate")));
    assert_eq!(
        read(&arrow)["elements"][1].get("endArrowhead"),
        Some(&Value::Null)
    );
}

#[test]
fn the_whole_label_moves_with_its_shape_in_a_single_step() {
    let mut text = String::new();
    start(33, "");
    draw(33, &mut text, "rectangle", 10.);
    send(33, action("enter"));
    send(33, Event::Typed("One".into()));
    apply(&mut text, &send(33, Event::TypingEnded));
    draw(33, &mut text, "diamond", 200.);
    apply(&mut text, &send(33, action("backward")));
    assert_eq!(read(&text)["elements"][0]["type"], "diamond");
    apply(&mut text, &send(33, action("forward")));
    assert_eq!(read(&text)["elements"][2]["type"], "diamond");
}

#[test]
fn copy_outside_a_frame_is_visible_and_cutting_a_frame_moves_its_contents_once() {
    let mut text=r##"{"type":"excalidraw","elements":[{"id":"frame","type":"frame","index":"a0","width":110,"height":100},{"id":"child","type":"rectangle","index":"a1","frameId":"frame","x":10,"y":10,"width":60,"height":50,"backgroundColor":"#ffec99"}]}"##.to_string();
    start(34, &text);
    send(34, pointer(Phase::Down, 30., 30.));
    send(34, pointer(Phase::Up, 30., 30.));
    let copy = send(34, Event::Copy).clipboard.unwrap();
    apply(&mut text, &send(34, pasted(copy)));
    assert!(read(&text)["elements"][2]["frameId"].is_null());
    assert!(send(34, action("front")).edits.is_empty());
    send(34, pointer(Phase::Down, 0., 50.));
    send(34, pointer(Phase::Up, 0., 50.));
    let cut = send(34, Event::Cut);
    assert_eq!(
        read(cut.clipboard.as_deref().unwrap())["elements"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    apply(&mut text, &cut);
    assert_eq!(read(&text)["elements"][1]["isDeleted"], true);
}

#[test]
fn escape_finishes_a_polyline_at_its_last_fixed_vertex() {
    start(35, "");
    send(35, action("tool.line"));
    for (x, y) in [(10., 10.), (80., 60.), (140., 10.)] {
        send(35, pointer(Phase::Down, x, y));
        send(35, pointer(Phase::Up, x, y));
    }
    let hover = send(35, pointer(Phase::Move, 200., 60.));
    assert!(
        hover
            .actions
            .iter()
            .any(|a| a.id == "excalidraw.escape" && a.enabled)
    );
    let mut text = String::new();
    apply(&mut text, &send(35, action("escape")));
    assert_eq!(
        read(&text)["elements"][0]["points"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn sparse_indices_and_unknown_file_entries_survive_paste() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"a","type":"rectangle","width":100,"height":50,"index":"a9"},{"id":"b","type":"rectangle","width":100,"height":50}],"files":{"pic":13}}"#.to_string();
    start(36, &text);
    draw(36, &mut text, "rectangle", 200.);
    let v = read(&text);
    assert!(v["elements"][2]["index"].as_str().is_none_or(|s| s > "aA"));
    let image = r#"{"type":"excalidraw/clipboard","elements":[{"id":"icon","type":"image","x":20,"y":20,"width":40,"height":40,"fileId":"pic"}],"files":{"pic":{"id":"pic","mimeType":"image/png","dataURL":"data:image/png;base64,AA=="}}}"#;
    apply(&mut text, &send(36, pasted(image.into())));
    assert_eq!(read(&text)["files"]["pic"], 13);
    assert_ne!(read(&text)["elements"][3]["fileId"], "pic");
}

#[test]
fn a_pasted_locked_shape_cannot_be_nudged_or_deleted() {
    start(37, "");
    let data = r#"{"type":"excalidraw/clipboard","elements":[{"id":"fixed","type":"rectangle","width":40,"height":40,"locked":true}]}"#;
    let paste = send(37, pasted(data.into()));
    assert!(!paste.edits.is_empty());
    assert!(send(37, action("right")).edits.is_empty());
    assert!(send(37, action("delete")).edits.is_empty());
}

#[test]
fn border_width_does_not_remeasure_a_label() {
    let label = r#"{"id":"t","type":"text","text":"Width","x":7,"y":6,"width":87,"height":31,"containerId":"a","locked":true}"#;
    let mut text = format!(
        r#"{{"type":"excalidraw","elements":[{{"id":"a","type":"rectangle","width":120,"height":60,"boundElements":[{{"id":"t","type":"text"}}]}},{label}]}}"#
    );
    start(38, &text);
    send(38, action("selectAll"));
    apply(&mut text, &send(38, action("width.bold")));
    assert_eq!(read(&text)["elements"][0]["strokeWidth"], 4);
    assert!(text.contains(label));
}

#[test]
fn random_creation_and_layer_order_match_a_list_of_ids() {
    let runs = std::env::var("ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(12);
    for seed in 0..runs {
        let mut state = seed + 1u64;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            state >> 32
        };
        let mut text = String::new();
        let mut model = Vec::<String>::new();
        let n = 40;
        start(n, &text);
        send(n, action("background.blue"));
        let mut selected = 0;
        for step in 0..40 {
            let op = next() % 9;
            if model.is_empty() || op == 0 {
                draw(
                    n,
                    &mut text,
                    ["rectangle", "ellipse", "diamond"][usize::try_from(next() % 3).unwrap()],
                    f64::from(step) * 160.,
                );
                selected = model.len();
                model.push(
                    read(&text)["elements"].as_array().unwrap().last().unwrap()["id"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                );
            } else if op == 1 || op == 2 {
                let a = if op == 1 {
                    action("duplicate")
                } else {
                    pasted(send(n, Event::Copy).clipboard.unwrap())
                };
                apply(&mut text, &send(n, a));
                selected = model.len();
                model.push(
                    read(&text)["elements"].as_array().unwrap().last().unwrap()["id"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                );
            } else if op == 3 {
                let id = model.remove(selected);
                let cut = send(n, Event::Cut);
                assert_eq!(
                    read(cut.clipboard.as_deref().unwrap())["elements"][0]["id"],
                    id
                );
                apply(&mut text, &cut);
                apply(&mut text, &send(n, pasted(cut.clipboard.unwrap())));
                selected = model.len();
                model.push(
                    read(&text)["elements"].as_array().unwrap().last().unwrap()["id"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                );
            } else {
                let (command, to) = match op {
                    4 => ("front", model.len() - 1),
                    5 => ("back", 0),
                    6 => ("forward", (selected + 1).min(model.len() - 1)),
                    7 => ("backward", selected.saturating_sub(1)),
                    _ => ("right", selected),
                };
                apply(&mut text, &send(n, action(command)));
                let id = model.remove(selected);
                model.insert(to, id);
                selected = to;
            }
            let v = read(&text);
            let live: Vec<_> = v["elements"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["isDeleted"] != true)
                .collect();
            let ids: Vec<_> = live.iter().map(|e| e["id"].as_str().unwrap()).collect();
            assert_eq!(ids, model, "seed {seed}, step {step}");
            assert_eq!(
                ids.iter().collect::<std::collections::HashSet<_>>().len(),
                model.len()
            );
            assert!(
                live.windows(2)
                    .all(|pair| pair[0]["index"].as_str().unwrap()
                        < pair[1]["index"].as_str().unwrap()),
                "seed {seed}, step {step}"
            );
            assert_eq!(
                start(n + 1, &text).order.unwrap(),
                model.iter().map(|id| format!("e:{id}")).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn font_size_tracks_the_base_size_in_newer_text_objects() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"caption","type":"text","width":100,"height":24,"text":"Title","fontSize":16,"baseFontSize":16}]}"#.to_owned();
    start(43, &text);
    send(43, action("selectAll"));
    apply(&mut text, &send(43, action("size.36")));
    assert_eq!(read(&text)["elements"][0]["baseFontSize"], 36);
}

#[test]
fn one_step_moves_a_shape_across_an_entire_frame() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"frame","type":"frame","index":"a0","width":110,"height":100},{"id":"child","type":"rectangle","index":"a1","frameId":"frame","x":10,"y":10,"width":60,"height":50}]}"#.to_string();
    start(44, &text);
    draw(44, &mut text, "rectangle", 300.);
    let top = read(&text)["elements"][2]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    apply(&mut text, &send(44, action("backward")));
    let layers = start(45, &text).order.unwrap();
    assert_eq!(layers[0], format!("e:{top}"));
    apply(&mut text, &send(44, action("forward")));
    assert_eq!(
        start(45, &text).order.unwrap().last(),
        Some(&format!("e:{top}"))
    );
}

#[test]
fn layer_moves_respect_real_indices_on_either_side_of_a_gap() {
    let mut text=r#"{"type":"excalidraw","elements":[{"type":"rectangle","id":"one","width":20,"height":20,"index":"a9"},{"type":"rectangle","id":"two","width":20,"height":20},{"type":"rectangle","id":"three","width":20,"height":20,"index":"aB"}]}"#.to_string();
    start(46, &text);
    draw(46, &mut text, "diamond", 300.);
    apply(&mut text, &send(46, action("backward")));
    let v = read(&text);
    let a = v["elements"].as_array().unwrap();
    assert_eq!(a[2]["type"], "diamond");
    let indices: Vec<_> = a.iter().filter_map(|e| e["index"].as_str()).collect();
    assert!(indices.windows(2).all(|p| p[0] < p[1]), "{indices:?}");
}

#[test]
fn a_child_can_move_both_ways_when_the_frame_precedes_its_children() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"frame","type":"frame","index":"a0","width":150,"height":160},{"id":"child","type":"rectangle","index":"a1","frameId":"frame","x":10,"y":10,"width":60,"height":30}]}"#.to_string();
    start(47, &text);
    draw(47, &mut text, "rectangle", 5.);
    let original = start(48, &text).order.unwrap();
    assert_eq!(original[0], "e:child");
    assert_eq!(original[2], "e:frame");
    apply(&mut text, &send(47, action("backward")));
    let lowered = start(48, &text).order.unwrap();
    assert_eq!(lowered[1], "e:child");
    apply(&mut text, &send(47, action("forward")));
    assert_eq!(start(48, &text).order.unwrap(), original);
}

#[test]
fn a_late_child_does_not_count_as_a_second_layer_for_its_frame() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"frame","type":"frame","index":"a0","width":150,"height":160}]}"#.to_owned();
    start(49, &text);
    for x in [300., 5., 500.] {
        draw(49, &mut text, "rectangle", x);
    }
    let original = start(50, &text).order.unwrap();
    assert_eq!(original[1], "e:frame");
    let mut swapped = original.clone();
    swapped.swap(2, 3);
    apply(&mut text, &send(49, action("backward")));
    assert_eq!(start(50, &text).order.unwrap(), swapped);
    apply(&mut text, &send(49, action("forward")));
    assert_eq!(start(50, &text).order.unwrap(), original);
}

#[test]
fn a_press_on_the_last_painted_handle_still_resizes_after_zooming() {
    let mut text=r##"{"type":"excalidraw","elements":[{"id":"item","type":"ellipse","x":690,"y":300,"width":180,"height":110,"backgroundColor":"#ffec99"}]}"##.to_owned();
    start(52, &text);
    send(52, pointer(Phase::Down, 780., 355.));
    let selected = send(52, pointer(Phase::Up, 780., 355.));
    let handle = selected
        .marks
        .iter()
        .find_map(|mark| match mark {
            glint_extension_api::Mark::Handle(p) if p.x == 780. && p.y > 410. => Some(*p),
            _ => None,
        })
        .unwrap();
    // Only the camera changed. No hover has told the guest the new scale yet.
    let event = |phase, y| {
        let mut event = pointer(phase, handle.x, y);
        if let Event::Pointer(ref mut p) = event {
            p.units_per_pixel = 1. / 3.;
        }
        event
    };
    send(52, event(Phase::Down, handle.y));
    let preview = send(52, event(Phase::Move, handle.y + 20.));
    assert!(
        !preview
            .marks
            .iter()
            .any(|m| matches!(m, glint_extension_api::Mark::Area(_)))
    );
    apply(&mut text, &send(52, event(Phase::Up, handle.y + 20.)));
    assert_eq!(read(&text)["elements"][0]["height"], 130);
}

fn scaled(phase: Phase, x: f64, y: f64, px: f64) -> Event {
    let mut event = pointer(phase, x, y);
    if let Event::Pointer(ref mut p) = event {
        p.units_per_pixel = px;
    }
    event
}
#[test]
fn the_bottom_of_the_visible_handle_survives_zoom_out() {
    let mut text=r##"{"type":"excalidraw","elements":[{"id":"item","type":"ellipse","x":690,"y":300,"width":180,"height":110,"backgroundColor":"#ffec99"}]}"##.to_owned();
    start(53, &text);
    send(53, pointer(Phase::Down, 780., 355.));
    send(53, pointer(Phase::Up, 780., 355.));
    // The camera halves the scale. The mark is centered at 416 until
    // the next reply, 3.5 screen pixels from this press.
    let press = send(53, scaled(Phase::Down, 780., 409., 2.));
    send(53, scaled(Phase::Move, 780., 429., 2.));
    apply(&mut text, &send(53, scaled(Phase::Up, 780., 429., 2.)));
    assert_eq!(read(&text)["elements"][0]["height"], 130);
    assert_eq!(press.cursor, glint_extension_api::Cursor::ResizeNs);
}
#[test]
fn zooming_in_on_a_short_line_does_not_move_the_other_end() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"edge","type":"line","points":[[0,0],[15,0]],"width":15,"height":0}]}"#.to_owned();
    start(54, &text);
    send(54, scaled(Phase::Down, 7., 0., 2.));
    send(54, scaled(Phase::Up, 7., 0., 2.));
    send(54, scaled(Phase::Down, 0., 0., 0.5));
    send(54, scaled(Phase::Move, -40., 0., 0.5));
    apply(&mut text, &send(54, scaled(Phase::Up, -40., 0., 0.5)));
    let edge = &read(&text)["elements"][0];
    assert_eq!(edge["x"], -40);
    assert_eq!(edge["points"][1][0], 55);
}

#[test]
fn a_zoom_hover_cannot_pull_the_handle_from_under_a_press() {
    let mut text=r##"{"type":"excalidraw","elements":[{"id":"item","type":"ellipse","x":690,"y":300,"width":180,"height":110,"backgroundColor":"#ffec99"}]}"##.to_owned();
    start(55, &text);
    send(55, pointer(Phase::Down, 780., 355.));
    send(55, pointer(Phase::Up, 780., 355.));
    for _ in 0..2 {
        let mut hover = scaled(Phase::Move, 780., 416., 1. / 3.);
        if let Event::Pointer(ref mut p) = hover {
            p.button = Button::None;
        }
        let response = send(55, hover);
        assert_eq!(response.cursor, glint_extension_api::Cursor::ResizeNs);
        assert!(
            response
                .marks
                .iter()
                .any(|m| matches!(m,glint_extension_api::Mark::Handle(p) if p.x==780.&&p.y==416.))
        );
    }
    let down = send(55, scaled(Phase::Down, 780., 416., 1. / 3.));
    assert_eq!(down.cursor, glint_extension_api::Cursor::ResizeNs);
    apply(&mut text, &send(55, scaled(Phase::Up, 780., 436., 1. / 3.)));
    assert_eq!(read(&text)["elements"][0]["height"], 130);
}
