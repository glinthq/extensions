//! A layer is reusable across moves, including moves of a whole frame.
use excalidraw_svg::{Renderer, draw, parse};
use std::sync::Arc;

#[test]
fn translation_keeps_the_svg_even_when_the_origin_is_not_a_whole_number() {
    let mut scene = parse(r#"{"type":"excalidraw","elements":[{"id":"box","type":"rectangle","x":-2.5,"y":12.25,"width":180,"height":60,"angle":0.2}]}"#).unwrap();
    let first = Renderer::new(&scene, false).layer(&scene.elements[0]);
    Arc::make_mut(&mut scene.elements[0]).x += 432.125;
    let second = Renderer::new(&scene, false).layer(&scene.elements[0]);
    assert_eq!(first.svg, second.svg);
    assert_eq!(first.x + 432.125, second.x);
    assert_eq!(first.y, second.y);
}

#[test]
fn drawing_never_loads_a_link_instead_of_an_image() {
    let doc = r#"{"type":"excalidraw","elements":[{"type":"image","x":5,"y":4,"width":30,"height":30,"fileId":"outside"}],"files":{"outside":{"id":"outside","mimeType":"image/png","dataURL":"https://example.org/not-a-picture.png"}}}"#;
    let drawing = draw(doc, false).unwrap();
    assert!(!drawing.svg.contains("example.org"));
    assert_eq!(drawing.differences.len(), 1);
}

#[test]
fn label_removes_the_piece_of_arrow_behind_it() {
    let scene=parse(r#"{"type":"excalidraw","elements":[{"id":"a","type":"arrow","points":[[0,0],[100,0]],"boundElements":[{"type":"text","id":"b"}]},{"type":"text","id":"b","containerId":"a","text":"ok","x":40,"y":-10,"width":20,"height":20}]}"#).unwrap();
    let renderer = Renderer::new(&scene, false);
    let arrow = renderer.layer(&scene.elements[0]);
    assert!(arrow.svg.contains("<mask") || arrow.svg.contains("<clipPath"));
}

#[test]
fn the_arrow_break_uses_the_label_box_and_only_vector_images_switch_colors() {
    let scene = parse(include_str!("../../tests/every-kind.excalidraw")).unwrap();
    let layer = |id: &str, dark| {
        let e = scene.elements.iter().find(|e| e.id == id).unwrap();
        Renderer::new(&scene, dark).layer(e).svg
    };
    assert_eq!(layer("picture-png", false), layer("picture-png", true));
    assert_ne!(layer("picture-svg", false), layer("picture-svg", true));
    assert!(layer("labelled", false).contains(r#"width="60" height="25" fill="#));
}
