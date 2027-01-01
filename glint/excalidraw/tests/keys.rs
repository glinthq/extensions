//! The commands that have a key in Excalidraw, through the guest API.

use excalidraw::Excalidraw;
use glint_extension_api::{
    Answer, Button, Cursor, Event, Extension, Mark, Paste, Phase, Point, Pointer, ViewFile,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

const VIEW: &str = "excalidraw.drawing";

thread_local! {
    /// The order of the layers that each session gave last. It gives one only
    /// when the order changes.
    static ORDERS: RefCell<HashMap<u64, Vec<String>>> = RefCell::default();
}

fn send(session: u64, event: Event) -> Answer {
    let answer = Excalidraw::edit(VIEW.into(), session, event).expect("an answer");
    if let Some(order) = &answer.order {
        ORDERS.with_borrow_mut(|all| all.insert(session, order.clone()));
    }
    answer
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

fn act(session: u64, id: &str) -> Answer {
    send(session, Event::Action(format!("excalidraw.{id}")))
}

fn pointer(phase: Phase, [x, y]: [f64; 2], shift: bool) -> Event {
    Event::Pointer(Pointer {
        phase,
        x,
        y,
        button: Button::Left,
        shift,
        alt: false,
        control: false,
        command: false,
        clicks: 1,
        units_per_pixel: 1.,
    })
}

fn drag(session: u64, from: [f64; 2], to: [f64; 2]) -> Answer {
    send(session, pointer(Phase::Down, from, false));
    send(session, pointer(Phase::Move, to, false));
    send(session, pointer(Phase::Up, to, false))
}

/// Selects what is at these places.
fn pick(session: u64, places: &[[f64; 2]]) {
    for (i, &at) in places.iter().enumerate() {
        send(session, pointer(Phase::Down, at, i > 0));
        send(session, pointer(Phase::Up, at, i > 0));
    }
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
}

/// The elements that are not deleted, after a check of their order. A deleted
/// one keeps its place, its index and its id, which nothing else may take.
fn live(text: &str) -> Vec<Value> {
    let file: Value = serde_json::from_str(text).unwrap();
    let all = file["elements"].as_array().unwrap();
    let different: BTreeSet<_> = all.iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(different.len(), all.len(), "an id is there twice: {text}");
    let live = all.iter().filter(|e| e["isDeleted"] != true);
    let live: Vec<_> = live.cloned().collect();
    let keys: Vec<_> = live.iter().filter_map(|e| e["index"].as_str()).collect();
    assert!(keys.windows(2).all(|k| k[0] < k[1]), "{keys:?}");
    live
}

/// Applies an answer, and checks that it is one revision of what it changes.
fn revise(text: &mut String, answer: &Answer) {
    let read = |text: &str| -> Vec<Value> {
        let mut file: Value = serde_json::from_str(text).unwrap();
        serde_json::from_value(file["elements"].take()).unwrap()
    };
    let before = read(text);
    apply(text, answer);
    for e in read(text) {
        let old = before.iter().find(|old| old["id"] == e["id"]);
        let version = old.map_or(0, |old| old["version"].as_i64().unwrap_or(0));
        let bumped = i64::from(old != Some(&e));
        assert_eq!(
            e["version"].as_i64().unwrap_or(0),
            version + bumped,
            "{old:?} became {e}"
        );
    }
}

fn ids(elements: &[Value]) -> Vec<&str> {
    elements.iter().map(|e| e["id"].as_str().unwrap()).collect()
}

fn on(answer: &Answer, id: &str) -> bool {
    let id = format!("excalidraw.{id}");
    answer.actions.iter().any(|a| a.id == id && a.on)
}

fn enabled(answer: &Answer, id: &str) -> bool {
    let id = format!("excalidraw.{id}");
    answer.actions.iter().any(|a| a.id == id && a.enabled)
}

/// Boxes of 100 by 50 at these places, filled so that a press inside takes them.
fn boxes(places: &[(&str, f64, f64)]) -> String {
    let elements: Vec<_> = places
        .iter()
        .enumerate()
        .map(|(i, (id, x, y))| {
            format!(
                r##"{{ "id":"{id}", "type":"rectangle","x":{x},"y":{y},"width":100,"height":50,"backgroundColor":"#fff","index":"a{i}","mine":1.0 }}"##
            )
        })
        .collect();
    format!(
        r#"{{"type":"excalidraw","elements":[{}]}}"#,
        elements.join(", ")
    )
}

#[test]
fn the_manifest_and_the_view_name_the_same_commands() {
    let manifest = include_str!("../glint-extension.json");
    let plain: String = manifest
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    let manifest: Value = serde_json::from_str(&plain).unwrap();
    let named: BTreeSet<_> = manifest["contributes"]["views"][0]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect();
    let known: BTreeSet<_> = start(1, "")
        .actions
        .into_iter()
        .map(|a| a.id)
        .filter(|id| !id.starts_with("edit."))
        .collect();
    assert_eq!(named, known);
    for id in named {
        send(1, Event::Action(id));
    }
}

#[test]
fn a_group_is_made_in_one_step_and_its_parts_stand_together() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.), ("c", 400., 0.)]);
    let other = text[text.find("{ \"id\":\"b\"").unwrap()..text.find(", { \"id\":\"c\"").unwrap()]
        .to_owned();
    start(2, &text);
    pick(2, &[[50., 25.], [450., 25.]]);
    let grouped = act(2, "group");
    assert!(!enabled(&grouped, "group") && enabled(&grouped, "ungroup"));
    apply(&mut text, &grouped);
    assert!(text.contains(&other), "{text}");
    let now = live(&text);
    assert_eq!(ids(&now), ["b", "a", "c"]);
    assert_eq!(now[1]["groupIds"], now[2]["groupIds"]);
    assert_eq!(now[1]["groupIds"].as_array().unwrap().len(), 1);
    // The next edit finds its places in the new text.
    apply(&mut text, &act(2, "right"));
    let now = live(&text);
    assert_eq!(
        (now[1]["x"].as_f64(), now[2]["x"].as_f64()),
        (Some(1.), Some(401.))
    );
    // So does another view of the file.
    start(3, &text);
    pick(3, &[[50., 25.]]);
    let apart = act(3, "ungroup");
    assert!(enabled(&apart, "group") && !enabled(&apart, "ungroup"));
    apply(&mut text, &apart);
    assert!(
        live(&text)
            .iter()
            .all(|e| { e["groupIds"].as_array().is_none_or(Vec::is_empty) && e["mine"] == 1. })
    );
}

#[test]
fn a_group_inside_an_open_group_is_a_part_of_it() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.), ("c", 400., 0.)]);
    start(4, &text);
    act(4, "selectAll");
    apply(&mut text, &act(4, "group"));
    let outer = live(&text)[0]["groupIds"][0].clone();
    let Event::Pointer(mut twice) = pointer(Phase::Down, [50., 25.], false) else {
        unreachable!()
    };
    twice.clicks = 2;
    send(4, Event::Pointer(twice));
    send(4, pointer(Phase::Up, [50., 25.], false));
    pick(4, &[[50., 25.], [250., 25.]]);
    apply(&mut text, &act(4, "group"));
    let now = live(&text);
    let groups = |i: usize| now[i]["groupIds"].as_array().unwrap().clone();
    assert_eq!((groups(0).len(), groups(2).len()), (2, 1));
    assert!((0..3).all(|i| groups(i).last() == Some(&outer)));
    apply(&mut text, &act(4, "ungroup"));
    assert!(live(&text).iter().all(|e| e["groupIds"] == json!([outer])));
}

#[test]
fn shapes_are_lined_up_spaced_out_and_mirrored() {
    let places = [("a", 0., 0.), ("b", 130., 40.), ("c", 400., 90.)];
    let at = |command: &str| {
        let mut text = boxes(&places);
        start(5, &text);
        act(5, "selectAll");
        apply(&mut text, &act(5, command));
        let now = live(&text);
        let of = |key: &str| {
            now.iter()
                .map(|e| e[key].as_f64().unwrap())
                .collect::<Vec<_>>()
        };
        (of("x"), of("y"))
    };
    let (x, y) = (vec![0., 130., 400.], vec![0., 40., 90.]);
    assert_eq!(at("alignLeft"), (vec![0.; 3], y.clone()));
    assert_eq!(at("alignRight"), (vec![400.; 3], y.clone()));
    assert_eq!(at("alignTop"), (x.clone(), vec![0.; 3]));
    assert_eq!(at("alignBottom"), (x.clone(), vec![90.; 3]));
    assert_eq!(
        at("distributeHorizontal"),
        (vec![0., 200., 400.], y.clone())
    );
    assert_eq!(at("distributeVertical"), (x.clone(), vec![0., 45., 90.]));
    assert_eq!(at("flipHorizontal"), (vec![400., 270., 0.], y));
    assert_eq!(at("flipVertical"), (x, vec![90., 50., 0.]));
    // Two shapes can be lined up, and there is nothing between them to space out.
    start(5, &boxes(&places[..2]));
    let two = act(5, "selectAll");
    assert!(enabled(&two, "alignTop") && !enabled(&two, "distributeHorizontal"));
}

#[test]
fn locked_shapes_are_left_alone_until_they_are_unlocked() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.)]);
    start(6, &text);
    pick(6, &[[50., 25.]]);
    let locked = act(6, "lock");
    assert!(locked.marks.is_empty() && enabled(&locked, "unlockAll"));
    apply(&mut text, &locked);
    assert_eq!(live(&text)[0]["locked"], true);
    act(6, "selectAll");
    apply(&mut text, &act(6, "right"));
    assert_eq!(live(&text)[0]["x"], 0);
    act(6, "tool.pencil");
    let unlocked = act(6, "unlockAll");
    apply(&mut text, &unlocked);
    assert!(on(&unlocked, "tool.selection") && !enabled(&unlocked, "unlockAll"));
    // What was unlocked is selected.
    apply(&mut text, &act(6, "delete"));
    assert_eq!(ids(&live(&text)), ["b"]);
}

#[test]
fn styles_go_to_a_shape_in_another_drawing() {
    let mut first = boxes(&[("a", 0., 0.)]);
    start(7, &first);
    pick(7, &[[50., 25.]]);
    for style in ["stroke.red", "width.bold", "line.dashed", "fill.zigzag"] {
        apply(&mut first, &act(7, style));
    }
    assert!(act(7, "copyStyles").edits.is_empty());
    let mut second = boxes(&[("z", 0., 0.)]);
    start(8, &second);
    pick(8, &[[50., 25.]]);
    apply(&mut second, &act(8, "pasteStyles"));
    let (from, to) = (&live(&first)[0], &live(&second)[0]);
    for key in ["strokeColor", "strokeWidth", "strokeStyle", "fillStyle"] {
        assert_eq!(from[key], to[key], "{key}");
    }
    assert_eq!(to["id"], "z");
}

#[test]
fn a_press_changes_the_size_of_a_text_by_a_tenth() {
    let mut text = boxes(&[("a", 0., 0.)]);
    start(9, &text);
    pick(9, &[[50., 25.]]);
    act(9, "enter");
    send(9, Event::Typed("One\ntwo".into()));
    apply(&mut text, &send(9, Event::TypingEnded));
    for (command, size) in [("textLarger", 22), ("textLarger", 24), ("textSmaller", 22)] {
        apply(&mut text, &act(9, command));
        assert_eq!(live(&text)[1]["fontSize"], size);
    }
    // The label still says what it did, on as many lines.
    assert_eq!(live(&text)[1]["originalText"], "One\ntwo");
}

#[test]
fn a_text_goes_into_a_shape_of_its_own_and_out_again() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 400., 0.)]);
    start(10, &text);
    act(10, "tool.text");
    drag(10, [200., 200.], [200., 200.]);
    send(10, Event::Typed("Free".into()));
    apply(&mut text, &send(10, Event::TypingEnded));
    apply(&mut text, &act(10, "backward"));
    assert_eq!(live(&text)[1]["text"], "Free");
    apply(&mut text, &act(10, "wrap"));
    let now = live(&text);
    assert_eq!(now.len(), 4);
    assert_eq!((&now[0]["id"], &now[3]["id"]), (&json!("a"), &json!("b")));
    assert_eq!(now[1]["boundElements"][0]["id"], now[2]["id"]);
    assert_eq!(now[2]["containerId"], now[1]["id"]);
    // The view that made it and a new one draw the same.
    same_as_reopened(10, &text);
    apply(&mut text, &act(10, "wrap"));
    let now = live(&text);
    assert_eq!(now.len(), 3);
    assert!(now[1]["containerId"].is_null());
}

#[test]
fn a_field_has_the_lines_of_its_text() {
    let mut text = boxes(&[("a", 0., 0.)]);
    start(11, &text);
    pick(11, &[[50., 25.]]);
    let field = act(11, "enter").field.unwrap();
    assert_eq!(field.line_height, 1.25);
    assert_eq!(field.wrap, Some(90.));
    send(11, Event::Typed("One\ntwo".into()));
    apply(&mut text, &send(11, Event::TypingEnded));
    let field = act(11, "enter").field.unwrap();
    assert_eq!(field.text, "One\ntwo");
    assert!(field.bounds.height >= 2. * field.size * field.line_height);
    send(11, Event::TypingEnded);
    act(11, "tool.text");
    let free = drag(11, [300., 300.], [300., 300.]).field.unwrap();
    assert_eq!(free.wrap, None);
    send(11, Event::TypingEnded);
    act(11, "tool.text");
    let wide = drag(11, [300., 300.], [480., 300.]).field.unwrap();
    assert_eq!(wide.wrap, Some(180.));
}

#[test]
fn undo_leaves_the_tool_and_the_selection() {
    let before = boxes(&[("a", 0., 0.), ("b", 200., 0.)]);
    start(12, &before);
    act(12, "tool.pencil");
    let stroke = drag(12, [0., 200.], [90., 260.]);
    assert!(!stroke.edits.is_empty());
    let undone = send(12, Event::TextChanged(before.clone()));
    assert!(on(&undone, "tool.pencil"));
    assert!(!drag(12, [0., 200.], [90., 260.]).edits.is_empty());

    start(12, &before);
    pick(12, &[[50., 25.], [250., 25.]]);
    let mut text = before.clone();
    apply(&mut text, &act(12, "right"));
    let undone = send(12, Event::TextChanged(before.clone()));
    assert!(!undone.marks.is_empty());
    text.clone_from(&before);
    apply(&mut text, &act(12, "duplicate"));
    assert_eq!(live(&text).len(), 4);
    // The copies are gone with the next Undo, and nothing is selected.
    assert!(
        send(12, Event::TextChanged(before.clone()))
            .marks
            .is_empty()
    );
}

#[test]
fn the_hand_moves_the_camera_and_gives_the_tool_back() {
    start(13, &boxes(&[("a", 0., 0.)]));
    send(13, pointer(Phase::Move, [50., 25.], false));
    act(13, "tool.rectangle");
    let hand = act(13, "tool.hand");
    assert!(matches!(hand.cursor, Cursor::Grab) && on(&hand, "tool.hand"));
    assert!(drag(13, [50., 25.], [60., 25.]).edits.is_empty());
    let back = act(13, "tool.hand");
    assert!(matches!(back.cursor, Cursor::Crosshair) && on(&back, "tool.rectangle"));
    let over = act(13, "tool.selection");
    assert!(matches!(over.cursor, Cursor::Move));
}

#[test]
fn a_tool_that_is_kept_draws_one_shape_after_another() {
    start(14, "");
    assert!(on(&act(14, "keepTool"), "keepTool"));
    act(14, "tool.ellipse");
    for x in [0., 200.] {
        let drawn = drag(14, [x, 0.], [x + 90., 60.]);
        assert!(!drawn.edits.is_empty() && drawn.marks.is_empty());
        assert!(on(&drawn, "tool.ellipse"));
    }
    let put = act(14, "keepTool");
    assert!(on(&put, "tool.selection") && !on(&put, "keepTool"));
}

#[test]
fn a_note_and_its_text_are_one_edit() {
    for (session, written) in [(18, ""), (19, "Buy milk")] {
        let mut text = boxes(&[("a", 0., 0.)]);
        start(session, &text);
        act(session, "tool.note");
        // A click is enough for a note. Its text is open at once.
        let drawn = drag(session, [400., 300.], [400., 300.]);
        assert!(drawn.edits.is_empty() && on(&drawn, "tool.selection"));
        assert!(drawn.field.is_some());
        send(session, Event::Typed(written.into()));
        let ended = send(session, Event::TypingEnded);
        assert!(!ended.marks.is_empty());
        apply(&mut text, &ended);
        let now = live(&text);
        assert_eq!(now.len(), if written.is_empty() { 2 } else { 3 });
        assert_eq!(now[1]["type"], "stickynote");
        assert_eq!([&now[1]["x"], &now[1]["width"]], [275, 250]);
        same_as_reopened(session, &text);
        // Its color is not that of the other shapes.
        let pink = act(session, "background.pink");
        apply(&mut text, &pink);
        assert!(on(&pink, "background.pink"));
        assert!(act(session, "background.transparent").edits.is_empty());
        assert_eq!(live(&text)[1]["backgroundColor"], "#ffc9c9");
        assert!(on(
            &act(session, "tool.rectangle"),
            "background.transparent"
        ));
    }
}

#[test]
fn a_frame_takes_what_it_is_drawn_around() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.), ("c", 400., 0.)]);
    start(20, &text);
    act(20, "tool.frame");
    let drawn = drag(20, [-20., -20.], [320., 80.]);
    assert!(on(&drawn, "tool.selection") && !drawn.marks.is_empty());
    apply(&mut text, &drawn);
    let now = live(&text);
    assert_eq!(now[3]["type"], "frame");
    assert_eq!([&now[0]["frameId"], &now[1]["frameId"]], [&now[3]["id"]; 2]);
    assert!(now[2]["frameId"].is_null());
    same_as_reopened(20, &text);
    // A press without a drag makes none, and the tool stays.
    act(20, "tool.frame");
    let none = drag(20, [0., 300.], [0., 300.]);
    assert!(none.edits.is_empty() && on(&none, "tool.frame"));
}

#[test]
fn the_bucket_pours_behind_the_lines_around_it() {
    let mut text = boxes(&[("a", 600., 0.), ("b", 800., 0.)]);
    start(21, &text);
    act(21, "tool.ellipse");
    apply(&mut text, &drag(21, [0., 0.], [200., 200.]));
    act(21, "tool.line");
    apply(&mut text, &drag(21, [-50., 100.], [250., 100.]));
    let others = text.clone();
    let bucket = act(21, "tool.bucket");
    assert!(on(&bucket, "background.green"));
    let poured = drag(21, [100., 50.], [100., 50.]);
    assert!(on(&poured, "tool.bucket"));
    apply(&mut text, &poured);
    let now = live(&text);
    assert_eq!(now.len(), 5);
    let paint = now.iter().position(|e| e["strokeColor"] == "transparent");
    assert_eq!(paint, Some(2));
    assert_eq!(now[2]["backgroundColor"], "#b2f2bb");
    assert_eq!(live(&others)[0], now[0]);
    same_as_reopened(21, &text);
    // The same paint changes nothing. Another one takes its place.
    assert!(drag(21, [100., 50.], [100., 50.]).edits.is_empty());
    assert!(on(&act(21, "tool.bucket"), "background.blue"));
    apply(&mut text, &drag(21, [100., 50.], [100., 50.]));
    let now = live(&text);
    assert_eq!(
        (now.len(), &now[2]["backgroundColor"]),
        (5, &json!("#a5d8ff"))
    );
    // There is nothing around this place.
    assert!(drag(21, [400., 400.], [400., 400.]).edits.is_empty());
    same_as_reopened(21, &text);
}

#[test]
fn the_points_of_an_arrow_open_with_their_own_command() {
    start(15, "");
    act(15, "tool.arrow");
    assert!(enabled(&drag(15, [0., 0.], [300., 100.]), "editPoints"));
    let frames = |a: &Answer| a.marks.iter().any(|m| matches!(m, Mark::Frame(_)));
    assert!(!frames(&act(15, "editPoints")));
    // Enter writes its label.
    act(15, "editPoints");
    assert!(act(15, "enter").field.is_some());
}

#[test]
fn clearing_the_drawing_is_one_edit() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.)]);
    start(16, &text);
    pick(16, &[[50., 25.]]);
    apply(&mut text, &act(16, "lock"));
    let cleared = act(16, "clear");
    apply(&mut text, &cleared);
    assert!(live(&text).is_empty());
    assert!(!enabled(&cleared, "clear"));
}

/// The shape that a third press makes again is another one for the file,
/// where the deleted one still is.
#[test]
fn a_text_goes_in_out_and_in_again() {
    let mut text = boxes(&[("a", 0., 0.)]);
    start(20, &text);
    act(20, "tool.text");
    drag(20, [200., 200.], [200., 200.]);
    send(20, Event::Typed("Free".into()));
    revise(&mut text, &send(20, Event::TypingEnded));
    for count in [3, 2, 3, 2, 3] {
        revise(&mut text, &act(20, "wrap"));
        assert_eq!(live(&text).len(), count);
        same_as_reopened(20, &text);
    }
    let now = live(&text);
    assert_eq!(now[1]["boundElements"][0]["id"], now[2]["id"]);
    assert_eq!(now[2]["containerId"], now[1]["id"]);
}

/// A deleted shape does not count when a label looks for its place.
#[test]
fn a_label_has_an_index_of_its_own_beside_a_deleted_shape() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.), ("c", 400., 0.)]);
    start(21, &text);
    pick(21, &[[250., 25.]]);
    revise(&mut text, &act(21, "delete"));
    act(21, "tool.rectangle");
    revise(&mut text, &drag(21, [0., 200.], [100., 260.]));
    revise(&mut text, &act(21, "backward"));
    assert_eq!(ids(&live(&text))[2], "c");
    pick(21, &[[50., 25.]]);
    act(21, "enter");
    send(21, Event::Typed("Tea".into()));
    revise(&mut text, &send(21, Event::TypingEnded));
    assert_eq!(live(&text)[1]["containerId"], "a");
    same_as_reopened(21, &text);
}

/// An element that the view cannot read stays in the file, and nothing takes
/// its index.
#[test]
fn a_label_has_an_index_of_its_own_beside_an_unknown_element() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.)]).replace(
        r#", { "id":"b""#,
        r#", {"id":"u","type":"hologram","index":"a0V"}, { "id":"b""#,
    );
    start(24, &text);
    pick(24, &[[50., 25.]]);
    act(24, "enter");
    send(24, Event::Typed("Tea".into()));
    revise(&mut text, &send(24, Event::TypingEnded));
    assert_eq!(ids(&live(&text))[2..], ["u", "b"]);
}

/// A shape brought to the front past a deleted one stays below a newer one.
#[test]
fn a_new_shape_is_above_all_others() {
    let mut text = boxes(&[("a", 0., 0.), ("b", 200., 0.), ("c", 400., 0.)]);
    start(22, &text);
    pick(22, &[[450., 25.]]);
    revise(&mut text, &act(22, "delete"));
    for at in [50., 250., 50., 250.] {
        pick(22, &[[at, 25.]]);
        revise(&mut text, &act(22, "front"));
    }
    act(22, "tool.rectangle");
    revise(&mut text, &drag(22, [0., 200.], [100., 260.]));
    let now = live(&text);
    assert_eq!(ids(&now)[..2], ["a", "b"]);
    assert_eq!(now.len(), 3);
}

#[test]
fn a_paste_puts_the_hand_down() {
    let text = boxes(&[("a", 0., 0.)]);
    start(23, &text);
    pick(23, &[[50., 25.]]);
    let copied = send(23, Event::Copy).clipboard.unwrap();
    assert_eq!(act(23, "tool.hand").cursor, Cursor::Grab);
    let pasted = send(
        23,
        Event::Paste(Paste {
            text: copied,
            at: Point { x: 300., y: 300. },
        }),
    );
    assert!(!pasted.edits.is_empty());
    assert!(on(&pasted, "tool.selection"));
    assert_ne!(pasted.cursor, Cursor::Grab);
}

/// Draws everything again and compares it with a view opened on the text.
fn same_as_reopened(session: u64, text: &str) {
    let layers = |answer: Answer| {
        let mut layers: Vec<_> = answer
            .changed
            .into_iter()
            .map(|l| (l.id, l.x, l.y, l.svg))
            .collect();
        layers.sort_by(|a, b| a.0.cmp(&b.0));
        layers
    };
    send(session, Event::Dark(true));
    let here = layers(send(session, Event::Dark(false)));
    let there = layers(start(session + 1000, text));
    assert_eq!(here, there);
    ORDERS.with_borrow(|all| assert_eq!(all[&session], all[&(session + 1000)]));
    send(session + 1000, Event::Closed);
}

#[test]
fn random_commands_write_what_the_view_shows() {
    let commands = [
        "group",
        "ungroup",
        "wrap",
        "wrap",
        "flipHorizontal",
        "flipVertical",
        "alignLeft",
        "alignBottom",
        "distributeHorizontal",
        "textLarger",
        "textSmaller",
        "autoSize",
        "copyStyles",
        "pasteStyles",
        "lock",
        "unlockAll",
        "duplicate",
        "front",
        "backward",
        "delete",
        "right",
    ];
    let runs = std::env::var("ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30u64);
    for seed in 0..runs {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut random = move |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n
        };
        let mut text = boxes(&[
            ("a", 0., 0.),
            ("b", 130., 40.),
            ("c", 300., 0.),
            ("d", 60., 120.),
        ]);
        start(17, &text);
        pick(17, &[[50., 25.]]);
        act(17, "enter");
        send(17, Event::Typed("Чай\nи мёд".into()));
        revise(&mut text, &send(17, Event::TypingEnded));
        act(17, "tool.text");
        drag(17, [20., 300.], [20., 300.]);
        send(17, Event::Typed("free".into()));
        revise(&mut text, &send(17, Event::TypingEnded));
        act(17, "tool.arrow");
        revise(&mut text, &drag(17, [110., 20.], [290., 30.]));
        let mut done = Vec::new();
        for _ in 0..14 {
            if random(3) == 0 {
                let places: Vec<_> = (0..1 + random(3))
                    .map(|_| [random(450) as f64, random(330) as f64])
                    .collect();
                pick(17, &places);
            } else if random(4) == 0 {
                act(17, "selectAll");
            }
            if random(5) == 0 {
                let tool = ["frame", "note", "bucket"][random(3) as usize];
                done.push(tool);
                act(17, &format!("tool.{tool}"));
                let [from, to] = [(); 2].map(|_| [random(450) as f64, random(330) as f64]);
                let drawn = drag(17, from, if random(3) == 0 { from } else { to });
                if drawn.field.is_some() {
                    assert!(drawn.edits.is_empty());
                    send(
                        17,
                        Event::Typed(["", "Чай\nи мёд"][random(2) as usize].into()),
                    );
                    revise(&mut text, &send(17, Event::TypingEnded));
                } else {
                    revise(&mut text, &drawn);
                }
                if tool == "bucket" {
                    act(17, "tool.selection");
                }
                live(&text);
                println!("{seed} {done:?}\n{text}");
                same_as_reopened(17, &text);
            }
            let command = commands[random(commands.len() as u64) as usize];
            done.push(command);
            let answer = act(17, command);
            if answer.field.is_some() {
                send(17, Event::TypingEnded);
            }
            revise(&mut text, &answer);
            live(&text);
            println!("{seed} {done:?}\n{text}");
            same_as_reopened(17, &text);
        }
    }
}
