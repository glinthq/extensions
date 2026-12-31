//! A read repairs backlinks in memory and leaves the document's version alone.
use excalidraw_core::editor::Editor;
use excalidraw_core::model::{Element, Kind, Scene};
use serde_json::json;
use std::sync::Arc;

fn scene() -> Scene {
    let contents = [
        json!({"type":"rectangle","id":"box","x":10,"y":10,"width":100,"height":100,
               "version":2147483647,"startBinding":{"elementId":"box"}}),
        json!({"type":"text","id":"title","containerId":"box","text":"Hello"}),
        json!({"type":"arrow","id":"arrow","points":[[0,0],[1,2]],"startBinding":{"elementId":"box"}}),
        json!({"type":"rectangle","id":"locked","locked":true,"groupIds":["g"]}),
        json!({"type":"rectangle","id":"loose","groupIds":["g"]}),
    ];
    Scene {
        elements: contents
            .iter()
            .filter_map(Element::from_json)
            .map(Arc::new)
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_missing_backlink_and_a_non_arrow_binding() {
    let ed = Editor::new(scene());
    let b = ed.get("box").unwrap();
    assert!(b.start_binding.is_none());
    assert_eq!(b.bound_text_id(), Some("title"));
    assert!(b.bound_elements.iter().flatten().any(|r| r.id == "arrow"));
}
#[test]
fn previews_have_no_revision_of_their_own() {
    let mut ed = Editor::new(scene());
    ed.selected.insert("box".into());
    ed.nudge([5., 0.]);
    assert_eq!(ed.get("box").unwrap().version, 2147483647);
}
#[test]
fn a_group_skips_locked_members() {
    let ed = Editor::new(scene());
    assert!(!ed.group_of("loose").contains("locked"));
}

use excalidraw_core::gestures::{Canvas, Modifiers};

fn board() -> Canvas {
    let data = include_str!("../../tests/every-kind.excalidraw");
    Canvas::new(Scene::parse(data).unwrap())
}

#[test]
fn renaming_a_label_only_updates_arrows_if_its_shape_grows() {
    for words in ["Новая подпись", ""] {
        let mut c = board();
        let before = c.ed.scene.elements.clone();
        c.down([25., 677.], Modifiers::default(), 1, 1.);
        c.up([25., 677.], Modifiers::default(), 1.);
        assert_eq!(c.ed.selected, ["box".into()].into());
        assert!(!c.action("enter"));
        c.typed(words);
        assert!(c.end_typing());
        for element in &before {
            if element.id == "box-text" {
                continue;
            }
            let after = c.ed.get(&element.id).unwrap();
            if words.is_empty() && element.id == "box" {
                let mut box_before = (**element).clone();
                box_before.remove_bound("box-text");
                assert_eq!(box_before, **after);
            } else {
                assert_eq!(
                    element, after,
                    "{} changed while writing {words}",
                    element.id
                );
            }
        }
    }
}

#[test]
fn transient_wrapping_does_not_stretch_the_saved_shape() {
    let mut c = board();
    let before = c.ed.scene.elements.clone();
    c.begin_text("box");
    c.typed(&"abc ".repeat(100));
    assert!(c.ed.get("box").unwrap().height > 100.);
    c.typed("Text inside\na shape");
    assert!(!c.end_typing());
    assert_eq!(before, c.ed.scene.elements);
}

#[test]
fn translating_a_box_does_not_reflow_its_saved_label() {
    let mut c = board();
    let mut label = (**c.ed.get("box-text").unwrap()).clone();
    c.ed.selected.insert("box".into());
    assert!(c.action("right"));
    label.x += 1.;
    assert_eq!(&label, &**c.ed.get("box-text").unwrap());
}

#[test]
fn missing_points_are_never_indexed() {
    let mut ed = Editor::new(Scene::default());
    let id = ed.add(Element::new(Kind::Arrow));
    assert!(ed.text_at_end(&id, false).is_none());
}

#[test]
fn dragging_an_arrow_segment_moves_its_label() {
    let mut c = board();
    let m = Modifiers::default();
    c.down([275., 690.], m, 1, 1.);
    c.up([275., 690.], m, 1.);
    assert!(c.ed.selected.contains("labelled"));
    c.down([320., 690.], m, 1, 1.);
    c.moved([330., 633.], m, 1.);
    assert!(c.up([330., 633.], m, 1.));
    let label = c.ed.get("label").unwrap();
    let arrow = c.ed.get("labelled").unwrap();
    let center = excalidraw_core::shape::center(label);
    assert_eq!(arrow.points.len(), 3);
    assert!((center[1] - 633.).abs() < 5., "label center {center:?}");
    assert_eq!(label.width, 60., "the label itself did not change");
    let anchor = excalidraw_core::editor::label_place(arrow);
    assert!(excalidraw_core::geom::dist(center, anchor) < 0.1);
}
#[test]
fn locked_geometry_rejects_clicks_and_actions() {
    let mut c = board();
    c.ed.edit("box", |e| e.locked = true);
    let before = c.ed.scene.elements.clone();
    for clicks in [1, 2] {
        c.down([100., 680.], Modifiers::default(), clicks, 1.);
        c.up([100., 680.], Modifiers::default(), 1.);
        assert!(c.editing().is_none());
        assert!(c.ed.selected.is_empty());
        assert!(!c.action("delete"));
        assert_eq!(before, c.ed.scene.elements);
    }
}

#[test]
fn text_uses_all_the_manifest_font_files() {
    for font in [1, 2, 3, 5, 6, 7, 8] {
        let files = excalidraw_core::text::family_files(font);
        assert_eq!(files.len(), 1);
        let (bytes, index) = files[0];
        let face = rustybuzz::Face::from_slice(bytes, index).unwrap();
        assert!(face.glyph_index('A').is_some());
        assert!(excalidraw_core::text::line_width(font, 20., "Test") > 20.);
    }
    let width = excalidraw_core::text::line_width(5, 20., "Текст");
    assert!(width > 20. && width < 200.);
}

#[test]
fn returning_to_the_press_position_restores_every_element() {
    let m = Modifiers::default();
    let mut c = board();
    let before = c.ed.scene.elements.clone();
    for start in [[25., 677.], [226., 746.], [110., 618.]] {
        c.down(start, m, 1, 1.);
        c.moved([start[0] + 20., start[1] + 10.], m, 1.);
        c.moved(start, m, 1.);
        assert!(!c.up(start, m, 1.), "extraneous edit from {start:?}");
        assert_eq!(c.ed.scene.elements, before, "motion from {start:?}");
    }
}

#[test]
fn a_bad_line_cannot_turn_into_an_editable_arrow() {
    assert!(
        Element::from_json(&json!({"id":"incomplete","type":"arrow","points":[[1,1],["bad",4]]}))
            .is_none()
    );
    assert!(Element::from_json(&json!({"id":"single","type":"line","points":[[1,1]]})).is_none());
    assert!(
        Element::from_json(&json!({"id":"large","type":"ellipse","width":1e90,"height":20}))
            .is_none()
    );
    assert!(Element::from_json(&json!({"id":"dot","type":"freedraw","points":[[1,1]]})).is_some());
}
