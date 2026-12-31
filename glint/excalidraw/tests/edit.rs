//! Events through the guest API, with the document kept by the caller.

use excalidraw::Excalidraw;
use glint_extension_api::{Answer, Button, Event, Extension, Phase, Pointer, ViewFile};
use serde_json::Value;

const VIEW: &str = "excalidraw.drawing";
const BOX: &str = r##"{"type":"excalidraw","elements":[{"id":"box","type":"rectangle","x":1,"y":4,"width":130,"height":70,"backgroundColor":"#fff","index":"a0","version":11,"versionNonce":10,"updated":9}]}"##;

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

#[test]
fn a_move_is_a_preview_then_a_single_document_transaction() {
    let mut text = BOX.to_owned();
    let first = start(1, &text);
    assert!(first.edits.is_empty());
    assert_eq!(first.changed.len(), 1);
    let before = first.changed[0].x;
    send(1, pointer(Phase::Down, 30., 20.));
    for i in 1..15 {
        let moved = send(1, pointer(Phase::Move, 30. + f64::from(i) * 6., 20.));
        assert!(moved.edits.is_empty());
        assert_eq!(moved.changed.len(), 1);
        assert!(moved.changed[0].svg.is_none());
        assert_eq!(moved.changed[0].x, before + f64::from(i) * 6.);
        assert!(moved.order.is_none());
    }
    let end = send(1, pointer(Phase::Up, 125., 20.));
    apply(&mut text, &end);
    assert!(
        text.contains(r#""x":96,"y":4,"width":130,"height":70"#),
        "{text}"
    );
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["elements"][0]["index"], "a0");
    assert_eq!(v["elements"][0]["version"], 12);
    assert_ne!(v["elements"][0]["versionNonce"], 10);
    assert_ne!(v["elements"][0]["updated"], 9);
    assert!(end.edits.iter().all(|edit| edit.end - edit.start < 10));
    send(1, Event::Closed);
}

fn action(id: &str) -> Event {
    Event::Action(format!("excalidraw.{id}"))
}

#[test]
fn a_rename_an_empty_label_and_two_tabs() {
    let mut text = BOX.to_string();
    start(10, &text);
    start(11, &text);
    send(10, pointer(Phase::Down, 40., 30.));
    send(10, pointer(Phase::Up, 40., 30.));
    assert!(send(11, action("delete")).edits.is_empty());
    let field = send(10, action("enter"));
    assert!(field.field.is_some());
    assert!(field.edits.is_empty());
    assert!(send(10, Event::Typed("Кофе".into())).edits.is_empty());
    apply(&mut text, &send(10, Event::TypingEnded));
    let file: Value = serde_json::from_str(&text).unwrap();
    let label = &file["elements"][1];
    assert_eq!(label["containerId"], "box");
    assert_eq!(label["text"], "Кофе");
    assert_eq!(file["elements"][0]["boundElements"][0]["id"], label["id"]);
    send(10, Event::TextChanged(text.clone()));
    send(10, pointer(Phase::Down, 25., 25.));
    send(10, pointer(Phase::Up, 25., 25.));
    let field = send(10, action("enter")).field.expect("the label");
    assert_eq!(field.text, "Кофе");
    send(10, Event::Typed(String::new()));
    apply(&mut text, &send(10, Event::TypingEnded));
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["elements"][1]["isDeleted"], true);
    assert!(
        file["elements"][0]["boundElements"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );
    for n in [10, 11] {
        send(n, Event::Closed);
    }
}

#[test]
fn untouched_bytes_survive_multiple_edits_and_offsets_follow_insertions() {
    let retired = r#"{"id":"gone",  "type":"text", "isDeleted": true, "text":"zzz" }"#;
    let broken = r#"{"id":"broken","type":"line", "points":[]}"#;
    let other = r#"{ "id": "kept","type": "rectangle", "x": 401.0, "width": 100, "height":70, "locked":true }"#;
    let picture = r#""files": {"png":{"dataURL":"data:image/png;base64,aAbB", "other":"ok"}}"#;
    let mut text = format!(
        "\u{feff}{{\r\n  \"type\": \"excalidraw\",\r\n  \"elements\": [\r\n    {broken},\r\n    {retired},\r\n    {{\"id\":\"first\",\"type\":\"rectangle\", \"x\":10, \"width\":145,\"height\":60,\"backgroundColor\":\"red\",\"custom\": {{ \"a\": 0.500 }} }},\r\n    {other},\r\n    {{\"id\":\"last\", \"type\": \"rectangle\",\"x\":240,\"width\":110,\"height\":80,\"backgroundColor\":\"red\"}}\r\n  ],\r\n  {picture}\r\n}}"
    );
    start(3, &text);
    for x in [35., 250., 36., 251.] {
        send(3, pointer(Phase::Down, x, 32.));
        apply(&mut text, &send(3, pointer(Phase::Up, x, 32.)));
        apply(&mut text, &send(3, action("right")));
        for same in [
            retired,
            broken,
            other,
            picture,
            r#""custom": { "a": 0.500 }"#,
        ] {
            assert!(text.contains(same), "{text}");
        }
        assert!(!text.replace("\r\n", "").contains('\n'));
    }
    let file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    assert_eq!(file["elements"][2]["x"], 12);
    assert_eq!(file["elements"][4]["x"], 242);
    send(3, Event::Closed);
}

#[test]
fn cancel_or_outside_edits_end_the_drag() {
    start(4, BOX);
    for event in [
        Event::Cancelled,
        Event::TextChanged(BOX.replace("\"x\":1,", "\"x\":2,")),
    ] {
        send(4, pointer(Phase::Down, 45., 20.));
        send(4, pointer(Phase::Move, 89., 75.));
        assert!(send(4, event).edits.is_empty());
        assert!(send(4, pointer(Phase::Up, 89., 75.)).edits.is_empty());
    }
    send(4, Event::Closed);
}

#[test]
fn moving_a_labelled_box_reuses_the_svg_of_both_layers() {
    start(18, include_str!("every-kind.excalidraw"));
    send(18, pointer(Phase::Down, 25., 677.));
    let a = send(18, pointer(Phase::Move, 35., 690.));
    for id in ["e:box", "e:box-text"] {
        let layer = a.changed.iter().find(|l| l.id == id).expect("moved");
        assert!(layer.svg.is_none(), "{id} only moved");
    }
    send(18, Event::Closed);
}

#[test]
fn label_uses_the_existing_indentation_and_keeps_crlf() {
    let mut text = String::from(
        "{\r\n\t\"type\": \"excalidraw\",\r\n\t\"elements\": [\r\n\t\t{\r\n\t\t\t\"id\": \"box\",\r\n\t\t\t\"type\": \"rectangle\",\r\n\t\t\t\"width\": 100,\r\n\t\t\t\"height\": 60,\r\n\t\t\t\"backgroundColor\": \"red\"\r\n\t\t}\r\n\t]\r\n}",
    );
    start(19, &text);
    send(19, pointer(Phase::Down, 25., 20.));
    send(19, pointer(Phase::Up, 25., 20.));
    send(19, action("enter"));
    send(19, Event::Typed("Вечер".into()));
    apply(&mut text, &send(19, Event::TypingEnded));
    assert!(text.contains("},\r\n\t\t{\r\n\t\t\t\""));
    assert!(text.contains("\r\n\t\t\t\"text\": \"Вечер\""));
    assert!(!text.replace("\r\n", "").contains('\n'));
    send(19, Event::Closed);
}

#[test]
fn never_patch_a_skipped_record_even_if_it_reuses_the_next_id() {
    let bad = r#"{"id":"a", "type":"line","points":[]}"#;
    let mut text = format!(
        r#"{{"type":"excalidraw","elements":[{bad},{{"id":"a","type":"rectangle","width":120,"height":60,"version":11.0}},{{"type":"diamond","id":null,"isDeleted":null,"x":300,"width":80,"height":40}}]}}"#
    );
    start(25, &text);
    send(25, action("selectAll"));
    apply(&mut text, &send(25, action("right")));
    assert!(text.contains(bad), "{text}");
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["elements"][1]["x"], 1);
    assert_eq!(value["elements"][1]["version"], 12);
    assert_eq!(value["elements"][2]["x"], 301);
    send(25, Event::Closed);
}

#[test]
fn a_line_with_a_nonzero_origin_reopens_where_it_was_dragged() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"s","type":"line","x":10,"y":0,"points":[[5,0,0.25],[105,0,0.75]]}]}"#.to_string();
    start(26, &text);
    send(26, action("selectAll"));
    apply(&mut text, &send(26, action("right")));
    assert_eq!(excalidraw_svg::parse(&text).unwrap().elements[0].x, 16.);
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["elements"][0]["points"][0][2], 0.25);
    send(26, Event::Closed);
}

#[test]
fn inserting_an_anchor_keeps_extra_coordinates_on_both_ends() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"s","type":"line","x":10,"y":0,"width":100,"height":0,"points":[[0,0,0.25],[100,0,0.75]]}]}"#.to_string();
    start(27, &text);
    send(27, action("selectAll"));
    send(27, pointer(Phase::Down, 60., 0.));
    send(27, pointer(Phase::Move, 60., 25.));
    apply(&mut text, &send(27, pointer(Phase::Up, 60., 25.)));
    let value: Value = serde_json::from_str(&text).unwrap();
    let points = &value["elements"][0]["points"];
    assert_eq!(points[0][2], 0.25);
    assert_eq!(points[2][2], 0.75);
    send(27, Event::Closed);
}

#[test]
fn a_frame_moving_with_a_photo_needs_no_new_pixels() {
    let text = r#"{"type":"excalidraw","elements":[{"id":"f","type":"frame","x":0,"y":0,"width":300,"height":200},{"id":"pic","type":"image","x":25,"y":25,"width":100,"height":100,"frameId":"f","fileId":"png"}]}"#;
    start(28, text);
    send(28, pointer(Phase::Down, 4., 1.));
    let a = send(28, pointer(Phase::Move, 54., 51.));
    let moved = a
        .changed
        .iter()
        .find(|l| l.id == "e:pic")
        .expect("photo moves with frame");
    assert!(moved.svg.is_none());
    send(28, Event::Closed);
}

#[test]
fn inserting_a_label_keeps_the_layer_order_on_reload() {
    let mut text = BOX.replace(
        "}]}",
        r#"},{"id":"cover","type":"rectangle","x":100,"width":170,"height":80}]}"#,
    );
    start(29, &text);
    send(29, pointer(Phase::Down, 20., 24.));
    send(29, pointer(Phase::Up, 20., 24.));
    send(29, action("enter"));
    send(29, Event::Typed("Order".into()));
    let a = send(29, Event::TypingEnded);
    apply(&mut text, &a);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["elements"][1]["containerId"], "box");
    assert_eq!(v["elements"][2]["id"], "cover");
    let b = start(29, &text);
    assert_eq!(b.order, a.order);
    send(29, pointer(Phase::Down, 160., 32.));
    // The cover is transparent. Its middle selects nothing. Pick
    // its right edge before testing the offset of the following record.
    let middle = send(29, pointer(Phase::Up, 160., 32.));
    assert!(middle.marks.is_empty());
    send(29, pointer(Phase::Down, 270., 32.));
    let picked = send(29, pointer(Phase::Up, 270., 32.));
    assert!(!picked.marks.is_empty());
    apply(&mut text, &send(29, action("left")));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["elements"][2]["x"], 99);
    send(29, Event::Closed);
}

#[test]
fn a_frame_and_new_child_stack_the_same_after_reload() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"frame","type":"frame","width":300,"height":200},{"id":"s","type":"rectangle","x":400,"width":120,"height":80,"backgroundColor":"blue"}]}"#.to_string();
    start(32, &text);
    send(32, pointer(Phase::Down, 420., 30.));
    send(32, pointer(Phase::Move, 100., 60.));
    let end = send(32, pointer(Phase::Up, 100., 60.));
    apply(&mut text, &end);
    let reopened = start(32, &text);
    assert_eq!(end.order, reopened.order);
    send(32, Event::Closed);
}

#[test]
fn a_translated_arrow_keeps_equivalent_binding_bytes() {
    let binding = r#"{ "mode":"inside", "elementId":"a", "fixedPoint":[1,0.5], "extra":3.00 }"#;
    let mut text = format!(
        r#"{{"type":"excalidraw","elements":[{{"id":"a","type":"rectangle","width":100,"height":100,"boundElements":[{{"id":"b","type":"arrow"}}]}},{{"id":"b","type":"arrow","x":100,"y":50,"width":100,"height":0,"points":[[0,0],[100,0]],"startBinding":{binding}}}]}}"#
    );
    start(33, &text);
    send(33, action("selectAll"));
    apply(&mut text, &send(33, action("right")));
    assert!(text.contains(binding), "{text}");
    send(33, Event::Closed);
}

fn check_ties(file: &Value) {
    let elements = file["elements"].as_array().unwrap();
    let find = |id: &Value| {
        elements
            .iter()
            .find(|e| e["id"] == *id && e["isDeleted"] != true)
            .expect("live target")
    };
    for e in elements.iter().filter(|e| e["isDeleted"] != true) {
        for id in [
            &e["containerId"],
            &e["startBinding"]["elementId"],
            &e["endBinding"]["elementId"],
        ] {
            if id.is_string() {
                assert!(
                    find(id)["boundElements"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|b| b["id"] == e["id"])
                );
            }
        }
        for reference in e["boundElements"].as_array().into_iter().flatten() {
            let target = find(&reference["id"]);
            assert!(
                [
                    &target["containerId"],
                    &target["startBinding"]["elementId"],
                    &target["endBinding"]["elementId"]
                ]
                .contains(&&e["id"])
            );
        }
    }
}

fn spellings(text: &str) -> std::collections::HashMap<String, &str> {
    use serde_json::value::RawValue;
    #[derive(serde::Deserialize)]
    struct Raw<'a> {
        #[serde(borrow)]
        elements: Vec<&'a RawValue>,
    }
    let raw: Raw = serde_json::from_str(text).unwrap();
    raw.elements
        .iter()
        .map(|v| {
            let obj: Value = serde_json::from_str(v.get()).unwrap();
            (obj["id"].as_str().unwrap().to_owned(), v.get())
        })
        .collect()
}

#[test]
fn random_gestures_preserve_bytes_revisions_and_both_sides_of_ties() {
    use serde_json::json;
    let mut fixture: Value = serde_json::from_str(include_str!("every-kind.excalidraw")).unwrap();
    let list = fixture["elements"].as_array_mut().unwrap();
    list.retain(|e| {
        matches!(
            e["id"].as_str(),
            Some(
                "box"
                    | "box-text"
                    | "oval"
                    | "oval-text"
                    | "labelled"
                    | "label"
                    | "frame"
                    | "in-frame"
                    | "frame-text"
            )
        )
    });
    for item in &mut *list {
        item["customData"] = json!({"future":[1,2,"Мир"]});
        item["version"] = json!(2);
        item["versionNonce"] = json!(12);
        item["updated"] = json!(1);
    }
    list.push(json!({"type":"line","id":"skipped","points":[]}));
    list.push(json!({"type":"ellipse","id":"deleted","isDeleted":true,"width":80,"height":80}));
    let data = serde_json::to_string_pretty(&fixture)
        .unwrap()
        .replace('\n', "\r\n");
    let runs = std::env::var("ITERATIONS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20);
    let first = std::env::var("SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0u64);
    for seed in first..first + runs {
        let mut state = seed + 1;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            state >> 32
        };
        let mut text = data.clone();
        start(42, &text);
        let mut undo = Vec::new();
        let mut redo = Vec::new();
        for step in 0..36 {
            let op = next() % 12;
            if op == 0 && !undo.is_empty() {
                redo.push(text);
                text = undo.pop().unwrap();
                send(42, Event::TextChanged(text.clone()));
                continue;
            } else if op == 1 && !redo.is_empty() {
                undo.push(text);
                text = redo.pop().unwrap();
                send(42, Event::TextChanged(text.clone()));
                continue;
            }
            let old = text.clone();
            let v: Value = serde_json::from_str(&text).unwrap();
            let live = v["elements"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| {
                    e["isDeleted"] != true && e["id"] != "skipped" && !e["containerId"].is_string()
                })
                .collect::<Vec<_>>();
            if live.is_empty() {
                break;
            }
            let e = live[next() as usize % live.len()];
            let mut x = e["x"].as_f64().unwrap_or(0.) + e["width"].as_f64().unwrap_or(0.) / 2.;
            let mut y = e["y"].as_f64().unwrap_or(0.) + e["height"].as_f64().unwrap_or(0.) / 2.;
            if e["type"] == "frame" {
                y = e["y"].as_f64().unwrap();
            }
            send(42, Event::Cancelled);
            send(42, pointer(Phase::Down, x, y));
            let clicked = send(42, pointer(Phase::Up, x, y));
            let answer = match op {
                2 => send(42, action("delete")),
                3 | 4 => {
                    if send(42, action("enter")).field.is_some() {
                        let words = if op == 3 {
                            String::new()
                        } else {
                            format!("Этап {step} из тридцати шести")
                        };
                        let partial = send(42, Event::Typed(words));
                        assert!(partial.edits.is_empty());
                    }
                    send(42, Event::TypingEnded)
                }
                5 => send(42, action("shiftLeft")),
                6 => send(42, action("down")),
                _ => {
                    if op >= 9
                        && let Some(glint_extension_api::Mark::Handle(p)) = clicked
                            .marks
                            .iter()
                            .rev()
                            .find(|m| matches!(m, glint_extension_api::Mark::Handle(_)))
                    {
                        x = p.x;
                        y = p.y;
                    }
                    send(42, pointer(Phase::Down, x, y));
                    let dx = (next() % 75) as f64 - 35.;
                    let dy = (next() % 65) as f64 - 30.;
                    let preview = send(42, pointer(Phase::Move, x + dx, y + dy));
                    assert!(preview.edits.is_empty());
                    if op == 7 {
                        send(42, Event::Cancelled)
                    } else {
                        send(42, pointer(Phase::Up, x + dx, y + dy))
                    }
                }
            };
            if answer.edits.is_empty() {
                continue;
            }
            apply(&mut text, &answer);
            let before = spellings(&old);
            let after = spellings(&text);
            for (id, entry) in before {
                let new = after[&id];
                if new == entry {
                    continue;
                }
                assert!(!matches!(id.as_str(), "deleted" | "skipped"));
                let a: Value = serde_json::from_str(entry).unwrap();
                let b: Value = serde_json::from_str(new).unwrap();
                assert_eq!(
                    b["version"],
                    a["version"].as_i64().unwrap() + 1,
                    "{seed}/{step} {id}"
                );
                assert_ne!(b["versionNonce"], a["versionNonce"]);
                assert_ne!(b["updated"], a["updated"]);
                assert_eq!(a["customData"], b["customData"]);
                assert_eq!(a["index"], b["index"]);
                assert_ne!(
                    a.as_object()
                        .unwrap()
                        .iter()
                        .filter(|(k, _)| !matches!(
                            k.as_str(),
                            "version" | "versionNonce" | "updated"
                        ))
                        .collect::<Vec<_>>(),
                    b.as_object()
                        .unwrap()
                        .iter()
                        .filter(|(k, _)| !matches!(
                            k.as_str(),
                            "version" | "versionNonce" | "updated"
                        ))
                        .collect::<Vec<_>>(),
                    "metadata alone {seed}/{step}"
                );
            }
            assert!(!text.replace("\r\n", "").contains('\n'));
            let actual: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(actual["files"], fixture["files"]);
            check_ties(&actual);
            undo.push(old);
            redo.clear();
        }
        send(42, Event::Closed);
    }
}

#[test]
fn an_inserted_label_has_its_own_position_between_implicit_indices() {
    let mut text = include_str!("every-kind.excalidraw").to_owned();
    start(73, &text);
    send(73, pointer(Phase::Down, 419., 40.));
    send(73, pointer(Phase::Up, 419., 40.));
    send(73, action("enter"));
    send(73, Event::Typed("Решение".into()));
    apply(&mut text, &send(73, Event::TypingEnded));
    let scene: Value = serde_json::from_str(&text).unwrap();
    let label = &scene["elements"][3];
    assert_eq!(label["containerId"], "rectangle-solid");
    let key = label["index"].as_str().expect("the label has an index");
    assert!("a2" < key && key < "a3");
    send(73, Event::Closed);
}

#[test]
fn a_label_fits_between_tightly_packed_existing_indices() {
    let mut text=BOX.replace("}]}",r#"},{"id":"other","index":"a00A","type":"rectangle","x":400,"y":200,"width":80,"height":50}]}"#);
    start(74, &text);
    send(74, pointer(Phase::Down, 40., 30.));
    send(74, pointer(Phase::Up, 40., 30.));
    send(74, action("enter"));
    send(74, Event::Typed("Tea".into()));
    apply(&mut text, &send(74, Event::TypingEnded));
    let scene: Value = serde_json::from_str(&text).unwrap();
    let pos = scene["elements"][1]["index"].as_str().unwrap();
    assert!("a0" < pos && pos < "a00A");
    assert_eq!(scene["elements"][2]["index"], "a00A");
    send(74, Event::Closed);
}

#[test]
fn a_frame_exit_restores_original_stacking_order() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"f","type":"frame","width":300,"height":200},{"id":"cover","type":"rectangle","x":400,"width":140,"height":80,"backgroundColor":"red"},{"id":"box","type":"rectangle","x":400,"width":120,"height":80,"backgroundColor":"blue"}]}"#.to_string();
    let initial = start(75, &text);
    for (from, to) in [(420., 100.), (100., 420.)] {
        send(75, pointer(Phase::Down, from, 30.));
        send(75, pointer(Phase::Move, to, 30.));
        let up = send(75, pointer(Phase::Up, to, 30.));
        apply(&mut text, &up);
        if to == 420. {
            assert_eq!(up.order, initial.order);
        }
    }
    assert_eq!(initial.order, start(75, &text).order);
    send(75, Event::Closed);
}

#[test]
fn a_photo_fully_inside_its_frame_moves_without_a_new_svg() {
    start(
        76,
        r#"{"type":"excalidraw","elements":[{"id":"pic","type":"image","x":25,"y":25,"width":100,"height":100,"frameId":"f","fileId":"png"},{"id":"f","type":"frame","x":0,"y":0,"width":300,"height":200}]}"#,
    );
    send(76, pointer(Phase::Down, 60., 60.));
    let a = send(76, pointer(Phase::Move, 80., 90.));
    assert!(
        a.changed
            .iter()
            .find(|l| l.id == "e:pic")
            .expect("photo")
            .svg
            .is_none()
    );
    send(76, Event::Closed);
}

#[test]
fn cutting_a_vertex_keeps_extra_coordinates_with_the_right_vertices() {
    for (x, wanted) in [(100., [0.1, 0.2]), (0., [0.2, 0.3])] {
        let mut text=r#"{"type":"excalidraw","elements":[{"id":"s","type":"line","points":[[0,0,0.1],[50,10,0.2],[100,0,0.3]],"width":100,"height":10}]}"#.to_string();
        start(77, &text);
        send(77, action("selectAll"));
        send(77, action("enter"));
        send(77, pointer(Phase::Down, x, 0.));
        send(77, pointer(Phase::Up, x, 0.));
        apply(&mut text, &send(77, action("delete")));
        let v: Value = serde_json::from_str(&text).unwrap();
        let ps = &v["elements"][0]["points"];
        assert_eq!(ps.as_array().unwrap().len(), 2);
        assert_eq!(ps[0][2], wanted[0]);
        assert_eq!(ps[1][2], wanted[1]);
        send(77, Event::Closed);
    }
}

#[test]
fn alt_click_does_not_select_a_locked_owner_through_its_label() {
    start(
        78,
        r#"{"type":"excalidraw","elements":[{"id":"locked","type":"rectangle","locked":true,"width":100,"height":100,"boundElements":[{"id":"txt","type":"text"}]},{"id":"txt","type":"text","containerId":"locked","x":10,"y":20,"width":80,"height":25,"text":"locked"},{"id":"top","type":"rectangle","width":100,"height":100,"backgroundColor":"red"}]}"#,
    );
    for alt in [false, true] {
        for phase in [Phase::Down, Phase::Up] {
            let mut e = pointer(phase, 30., 30.);
            if let Event::Pointer(p) = &mut e {
                p.alt = alt
            }
            send(78, e);
        }
    }
    let end = send(78, action("delete"));
    assert!(!end.removed.iter().any(|id| id == "e:locked"));
    send(78, Event::Closed);
}

#[test]
fn a_partially_readable_line_keeps_its_coordinate_system() {
    let mut text=r#"{"type":"excalidraw","elements":[{"id":"line","type":"line","x":10,"points":[["bad",0],[5,0,0.25],[105,0,0.75]]}]}"#.to_string();
    start(79, &text);
    send(79, action("selectAll"));
    apply(&mut text, &send(79, action("right")));
    let after = excalidraw_svg::parse(&text).unwrap();
    assert_eq!(after.elements[0].x, 16.);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["elements"][0]["points"][1][2], 0.75);
    send(79, Event::Closed);
}

#[test]
fn a_bent_arrow_centers_its_label_on_the_middle_vertex() {
    let mut text = include_str!("every-kind.excalidraw").to_owned();
    start(80, &text);
    send(80, pointer(Phase::Down, 275., 690.));
    send(80, pointer(Phase::Up, 275., 690.));
    send(80, pointer(Phase::Down, 320., 690.));
    send(80, pointer(Phase::Move, 330., 633.));
    apply(&mut text, &send(80, pointer(Phase::Up, 330., 633.)));
    let scene = excalidraw_svg::parse(&text).unwrap();
    let label = scene.elements.iter().find(|e| e.id == "label").unwrap();
    assert_eq!(
        [label.x + label.width / 2., label.y + label.height / 2.],
        [330., 633.]
    );
    send(80, Event::Closed);
}
