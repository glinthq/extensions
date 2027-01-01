use super::*;
use excalidraw_core::editor::{Editor, Order};

fn labelled() -> Canvas {
    let mut c = Canvas::new(Scene::default());
    assert!(draw(&mut c, "rectangle", [0., 0.], [120., 60.]));
    c.action("enter");
    c.typed("Width");
    assert!(c.end_typing());
    c
}

#[test]
fn stroke_width_refreshes_arrows_without_measuring_the_label() {
    let mut c = labelled();
    let label = c.ed.elements()[1].id.clone();
    c.ed.edit(&label, |e| {
        e.width = 87.;
        e.height = 31.;
        e.x = 7.;
        e.y = 6.;
        e.locked = true;
    });
    let before = c.ed.get(&label).unwrap().clone();
    let owner = c.ed.elements()[0].id.clone();
    c.ed.edit(&owner, |e| e.stroke_width = 4.);
    c.ed.refresh_arrows(&[owner].into());
    assert_eq!(c.ed.get(&label), Some(&before));
}

#[test]
fn recorded_duplicate_matches_the_original() {
    let all: Map<String, Value> = serde_json::from_str(include_str!("../scenarios.json")).unwrap();
    let reference: Map<String, Value> =
        serde_json::from_str(include_str!("../original.json")).unwrap();
    let mut r = Runner::new();
    for step in all["duplicate"].as_array().unwrap() {
        if step[0] == "key" && step[1] == "d" && modifiers(&step[2]).ctrl {
            assert!(r.canvas.action("duplicate"));
        } else {
            play(&mut r, step);
        }
    }
    r.tool = r.canvas.tool().into();
    let mut out = vec![];
    compare("", &reference["duplicate"], &r.state(), &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn deleting_a_duplicate_does_not_delete_a_vertex_of_the_original() {
    let mut c = Canvas::new(Scene::default());
    assert!(!c.action("duplicate"));
    let m = Modifiers::default();
    assert!(draw(&mut c, "line", [40., 40.], [260., 100.]));
    let before = c.ed.scene.elements.clone();
    c.action("enter");
    c.down([40., 40.], m, 1, 1.);
    c.up([40., 40.], m, 1.);
    assert!(c.line_editing());
    assert!(c.action("duplicate"));
    assert!(!c.line_editing());
    assert!(c.action("delete"));
    assert_eq!(before, c.ed.scene.elements);
}

#[test]
fn locked_copies_are_kept_but_not_selected() {
    let mut locked = Element::new(Kind::Rectangle);
    locked.locked = true;
    locked.width = 20.;
    locked.height = 40.;
    let mut e = Editor::default();
    e.paste(
        &Scene {
            elements: vec![Arc::new(locked)],
            ..Default::default()
        },
        [100., 100.],
    );
    assert_eq!(e.elements().len(), 1);
    assert!(e.selected.is_empty());
    e.delete_selected();
    assert_eq!(e.elements().len(), 1);
}

#[test]
fn locked_children_of_an_alt_dragged_frame_stay_locked() {
    let mut c = Canvas::new(Scene::default());
    let mut frame = c.ed.new_element(Kind::Frame, [0., 0.]);
    frame.width = 200.;
    frame.height = 200.;
    let frame = c.ed.add(frame);
    let mut item = c.ed.new_element(Kind::Ellipse, [20., 20.]);
    item.width = 50.;
    item.height = 50.;
    item.locked = true;
    item.frame_id = Some(frame.clone());
    c.ed.add(item);
    c.ed.selected = Ids::from([frame]);
    let alt = Modifiers {
        alt: true,
        ..Default::default()
    };
    c.down([50., 0.], alt, 1, 1.);
    assert!(c.up([350., 0.], alt, 1.));
    assert_eq!(c.ed.elements().len(), 4);
    assert_eq!(c.ed.selected.len(), 1);
    assert!(c.ed.selection().iter().all(|e| !e.locked));
    let copies = c.ed.with_dependents(&c.ed.selected);
    assert!(
        c.ed.elements_of(&copies)
            .iter()
            .any(|e| e.locked && e.x == 320.)
    );
}

#[test]
fn all_stack_commands_advance_whole_labelled_shapes() {
    let mut c = labelled();
    let first = c.ed.elements()[0].id.clone();
    let label = c.ed.elements()[1].id.clone();
    assert!(draw(&mut c, "diamond", [160., 0.], [300., 60.]));
    let middle = c.ed.elements()[2].id.clone();
    assert!(draw(&mut c, "ellipse", [340., 0.], [520., 60.]));
    c.action("enter");
    c.typed("Other");
    assert!(c.end_typing());
    let last = c.ed.elements()[3].id.clone();
    let other = c.ed.elements()[4].id.clone();
    let start = [&first, &label, &middle, &last, &other];
    let low = [&middle, &first, &label, &last, &other];
    let high = [&first, &label, &last, &other, &middle];
    c.ed.selected = Ids::from([middle.clone()]);
    for (order, expected) in [
        (Order::Backward, low),
        (Order::Forward, start),
        (Order::Forward, high),
        (Order::Backward, start),
        (Order::Front, high),
        (Order::Back, low),
        (Order::Back, low),
    ] {
        c.ed.reorder(order);
        let result = c.ed.elements().iter().map(|e| &e.id).collect::<Vec<_>>();
        assert_eq!(result, expected, "{order:?}");
    }
}

#[test]
fn changing_order_does_not_rearrange_unrelated_entries_in_an_old_file() {
    let mut c = labelled();
    assert!(draw(&mut c, "ellipse", [160., 0.], [300., 60.]));
    c.ed.scene.elements.swap(1, 2);
    let before = c.ed.scene.elements.clone();
    assert!(draw(&mut c, "diamond", [340., 0.], [520., 60.]));
    let moved = c.ed.selected.clone();
    for order in [Order::Back, Order::Forward, Order::Front, Order::Backward] {
        c.ed.reorder(order);
        let untouched: Vec<_> =
            c.ed.elements()
                .iter()
                .filter(|e| !moved.contains(&e.id))
                .cloned()
                .collect();
        assert_eq!(untouched, before);
    }
}

#[test]
fn a_moved_shape_takes_its_label_even_if_the_file_stored_it_separately() {
    let mut c = labelled();
    let owner = c.ed.elements()[0].id.clone();
    let label = c.ed.elements()[1].id.clone();
    assert!(draw(&mut c, "ellipse", [160., 0.], [300., 60.]));
    let other = c.ed.elements()[2].id.clone();
    c.ed.scene.elements.swap(1, 2);
    assert!(draw(&mut c, "diamond", [340., 0.], [520., 60.]));
    let top = c.ed.elements()[3].id.clone();
    c.ed.selected = Ids::from([owner.clone()]);
    c.ed.reorder(Order::Forward);
    let result = c.ed.elements().iter().map(|e| &e.id).collect::<Vec<_>>();
    assert_eq!(result, [&other, &owner, &label, &top]);
}

fn framed() -> Editor {
    let raw = [
        json!({"type":"frame","id":"frame","width":300,"height":200}),
        json!({"type":"ellipse","id":"first","frameId":"frame","width":120,"height":60}),
        json!({"type":"text","id":"label","containerId":"first","text":"Hello"}),
        json!({"type":"rectangle","id":"child","frameId":"frame","width":80,"height":60}),
        json!({"type":"diamond","id":"outside","width":60,"height":50,"x":400}),
    ];
    Editor::new(Scene {
        elements: raw
            .iter()
            .map(|v| Arc::new(Element::from_json(v).unwrap()))
            .collect(),
        ..Scene::default()
    })
}

fn order(ed: &Editor) -> Vec<&str> {
    ed.elements().iter().map(|e| e.id.as_str()).collect()
}

#[test]
fn an_outside_shape_moves_past_a_whole_frame() {
    let mut e = framed();
    let before = ["first", "label", "child", "frame", "outside"];
    let behind = ["outside", "first", "label", "child", "frame"];
    assert_eq!(order(&e), before);
    e.selected = Ids::from(["outside".into()]);
    e.reorder(Order::Backward);
    assert_eq!(order(&e), behind);
    assert_eq!(order(&Editor::new(e.scene.clone())), behind);
    e.reorder(Order::Forward);
    assert_eq!(order(&e), before);
    e.selected = Ids::from(["frame".into()]);
    e.reorder(Order::Forward);
    assert_eq!(order(&e), behind);
    e.reorder(Order::Backward);
    assert_eq!(order(&e), before);
}

#[test]
fn frame_children_can_only_move_past_siblings() {
    let mut e = framed();
    let before = ["first", "label", "child", "frame", "outside"];
    let behind = ["child", "first", "label", "frame", "outside"];
    e.selected = Ids::from(["child".into()]);
    for (how, wanted) in [
        (Order::Front, before),
        (Order::Backward, behind),
        (Order::Forward, before),
        (Order::Forward, before),
        (Order::Back, behind),
        (Order::Front, before),
    ] {
        e.reorder(how);
        assert_eq!(order(&e), wanted);
    }
}

#[test]
fn moving_past_a_frame_preserves_interleaved_unselected_layers() {
    let mut e = framed();
    let mut separate = Element::new(Kind::Rectangle);
    separate.id = "separate".into();
    e.scene.elements.insert(2, Arc::new(separate));
    e.selected = Ids::from(["outside".into()]);
    e.reorder(Order::Backward);
    assert_eq!(
        order(&e),
        ["outside", "first", "label", "separate", "child", "frame"]
    );
    e.reorder(Order::Forward);
    assert_eq!(
        order(&e),
        ["first", "label", "separate", "child", "frame", "outside"]
    );
    e.selected = Ids::from(["first".into()]);
    e.reorder(Order::Front);
    assert_eq!(
        order(&e),
        ["separate", "child", "first", "label", "frame", "outside"]
    );
}

#[test]
fn every_subset_of_four_shapes_matches_the_layer_order_model() {
    // Compute the target by counting how many unselected layers each
    // selected one should sit above. Try all choices of attached labels.
    for labelled in 0..16 {
        let mut e = Editor::default();
        let mut units = vec![];
        for i in 0..4 {
            let shape = e.add(Element::new(Kind::Rectangle));
            let start = e.elements().len() - 1;
            if labelled & (1 << i) != 0 {
                e.ensure_label(&shape).unwrap();
            }
            units.push(e.elements()[start..].to_vec());
        }
        let original = e.scene.elements.clone();
        for mask in 0..16 {
            let on = |i: usize| mask & (1 << i) != 0;
            e.selected = (0..4)
                .filter(|&i| on(i))
                .map(|i| units[i][0].id.clone())
                .collect();
            let rest = (0..4).filter(|&i| !on(i)).collect::<Vec<_>>();
            for how in [Order::Front, Order::Forward, Order::Back, Order::Backward] {
                let mut expected = vec![];
                for slot in 0..=rest.len() {
                    for i in (0..4).filter(|&i| on(i)) {
                        let below = rest.iter().filter(|&&j| j < i).count();
                        let want = match how {
                            Order::Front => rest.len(),
                            Order::Back => 0,
                            Order::Forward => (below + 1).min(rest.len()),
                            Order::Backward => below.saturating_sub(1),
                        };
                        if want == slot {
                            expected.extend(units[i].iter().cloned());
                        }
                    }
                    if let Some(&i) = rest.get(slot) {
                        expected.extend(units[i].iter().cloned());
                    }
                }
                e.scene.elements.clone_from(&original);
                e.reorder(how);
                assert_eq!(e.elements(), expected, "{labelled} {mask} {how:?}");
            }
        }
    }
}
