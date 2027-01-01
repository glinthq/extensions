//! The host paints an eight-pixel square around each handle, even on
//! a rotated selection. Hit testing takes place in drawing units.
use excalidraw_core::gestures::{Canvas, Modifiers};
use excalidraw_core::model::{Element, Kind, Scene};

fn selected_ellipse(angle: f64) -> Canvas {
    let mut canvas = Canvas::new(Scene::default());
    let mut oval = Element::new(Kind::Ellipse);
    oval.id = "oval".into();
    oval.y = 300.;
    oval.width = 180.;
    oval.height = 110.;
    oval.stroke_width = 2.;
    oval.angle = angle;
    let id = canvas.ed.add(oval);
    canvas.ed.selected.insert(id);
    canvas
}

#[test]
fn dragging_inside_the_lower_handle_resizes_instead_of_selecting_an_area() {
    let mut canvas = selected_ellipse(0.);
    let m = Modifiers::default();
    assert!(canvas.marks(1.).handles.contains(&[90., 416.]));
    canvas.down([89., 419.], m, 1, 1.);
    canvas.moved([89., 439.], m, 1.);
    assert!(canvas.marks(1.).area.is_none());
    assert!(canvas.up([89., 439.], m, 1.));
    assert!(canvas.ed.selected.contains("oval"));
    let oval = canvas.ed.get("oval").unwrap();
    assert_eq!([oval.y, oval.width, oval.height], [300., 180., 130.]);
}

#[test]
fn each_painted_resize_handle_uses_the_same_cursor_across_its_square() {
    for angle in [0., 0.36, std::f64::consts::FRAC_PI_4] {
        let canvas = selected_ellipse(angle);
        for scale in [1., 0.87_f32, 0.5, 1.25, 3.] {
            let px = f64::from(scale).recip();
            let marks = canvas.marks(px);
            // The last mark above the box is for rotation.
            for &[x, y] in &marks.handles[..8] {
                let expected = canvas.cursor([x, y], px);
                assert!(expected.starts_with("resize-"));
                for dx in [-3.5, -1., 0., 2., 3.5] {
                    for dy in [-3.5, -1., 0., 2., 3.5] {
                        let p = [x + dx * px, y + dy * px];
                        assert_eq!(canvas.cursor(p, px), expected, "{angle} {scale} {p:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn dragging_beyond_the_bottom_resize_strip_still_starts_a_selection() {
    let mut canvas = selected_ellipse(0.);
    let m = Modifiers::default();
    canvas.down([89., 427.], m, 1, 1.);
    canvas.moved([109., 447.], m, 1.);
    assert_eq!(canvas.marks(1.).area, Some([[89., 427.], [109., 447.]]));
    assert!(!canvas.up([109., 447.], m, 1.));
    assert_eq!(canvas.ed.get("oval").unwrap().height, 110.);
}
