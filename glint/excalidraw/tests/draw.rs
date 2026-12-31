//! What a drawing becomes: its picture, its letters and what the person is told. The pictures are drawn
//! as Glint draws them (its `glint-tabs`, `items/drawing.rs`): the view's fonts first, then the system's.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use excalidraw::drawing::{Drawing, draw};
use fontdb::Database;
use resvg::tiny_skia::{Color, Pixmap, Transform};
use serde_json::{Value, json};
use usvg::{Group, Node, Options, Tree};

/// One of each kind of element, each kind of line and fill.
const EVERY_KIND: &str = include_str!("every-kind.excalidraw");
/// Russian in each of the fonts, and letters of other languages.
const LETTERS: &str = include_str!("letters.excalidraw");

/// The canvas around the drawing, as Excalidraw exports it.
const PADDING: f64 = 10.0;

fn drawn(text: &str, dark: bool) -> Drawing {
    draw(text, dark).expect("a drawing")
}

/// The view's fonts in the manifest's order. The tests need no fonts of the machine they run on, so
/// Liberation Sans stands in for the system's.
fn fonts() -> Database {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let mut fonts = Database::new();
    for name in [
        "Excalifont-Regular",
        "Virgil-Regular",
        "Nunito-Medium",
        "LilitaOne-Regular",
        "ComicShanns-Regular",
        "CascadiaCode-Regular",
        "LiberationSans-Regular",
    ] {
        fonts
            .load_font_file(folder.join(format!("{name}.ttf")))
            .expect("a font of the view");
    }
    fonts.set_sans_serif_family("Liberation Sans");
    fonts.set_monospace_family("Liberation Sans");
    fonts
}

fn tree(svg: &str) -> Tree {
    tree_with(svg, fonts())
}

fn tree_with(svg: &str, fonts: Database) -> Tree {
    let options = Options {
        fontdb: Arc::new(fonts),
        ..Options::default()
    };
    Tree::from_str(svg, &options).expect("an SVG that Glint reads")
}

/// The picture on Glint's light surface.
fn raster(svg: &str) -> Pixmap {
    raster_on(svg, Color::WHITE)
}

/// The picture as it is seen in a window whose surface is `surface`.
fn raster_on(svg: &str, surface: Color) -> Pixmap {
    let tree = tree(svg);
    let size = tree.size().to_int_size();
    let mut pixels = Pixmap::new(size.width(), size.height()).expect("a picture with a size");
    pixels.fill(surface);
    resvg::render(&tree, Transform::default(), &mut pixels.as_mut());
    pixels
}

/// How light a pixel is, 0 to 255.
fn light(pixels: &Pixmap, x: u32, y: u32) -> u8 {
    let pixel = pixels.pixel(x, y).expect("inside the picture");
    let sum = u32::from(pixel.red()) + u32::from(pixel.green()) + u32::from(pixel.blue());
    u8::try_from(sum / 3).expect("a mean of bytes")
}

/// The elements of a drawing with their boxes in its picture: left, top, right, bottom.
fn boxes(text: &str) -> Vec<(String, [f64; 4])> {
    let file: Value = serde_json::from_str(text).expect("JSON");
    let elements = file["elements"].as_array().expect("elements");
    let number = |element: &Value, key: &str| element[key].as_f64().expect("a number");
    // The rotated ones reach farther than their boxes; where the picture begins is told by others.
    let left = 0.0 - PADDING;
    let top = 0.0 - PADDING;
    elements
        .iter()
        .map(|element| {
            let (x, y) = (number(element, "x") - left, number(element, "y") - top);
            let (width, height) = (number(element, "width"), number(element, "height"));
            // A straight arrow has no height.
            let height = if height == 0.0 { 5.0 } else { height };
            let id = element["id"].as_str().expect("an id").to_owned();
            (id, [x, y, x + width, y + height])
        })
        .collect()
}

/// How many pixels in `area` are not the canvas.
fn ink(pixels: &Pixmap, area: [f64; 4]) -> usize {
    let canvas = pixels.pixel(1, 1).expect("a corner");
    let [left, top, right, bottom] = area.map(|side| side.max(0.0) as u32);
    (top..bottom.min(pixels.height()))
        .flat_map(|y| (left..right.min(pixels.width())).map(move |x| (x, y)))
        .filter(|(x, y)| pixels.pixel(*x, *y) != Some(canvas))
        .count()
}

/// Each letter of the picture with the family that draws it; `None` when no font has it.
fn letters(svg: &str) -> Vec<(char, Option<String>)> {
    fn visit(group: &Group, fonts: &Database, found: &mut Vec<(char, Option<String>)>) {
        for node in group.children() {
            match node {
                Node::Group(group) => visit(group, fonts, found),
                Node::Text(text) => {
                    for glyph in text
                        .layouted()
                        .iter()
                        .flat_map(|span| &span.positioned_glyphs)
                    {
                        let family = &fonts.face(glyph.font).expect("a font").families[0].0;
                        let family = (glyph.id.0 != 0).then(|| family.clone());
                        found.extend(glyph.text.chars().map(|letter| (letter, family.clone())));
                    }
                }
                _ => {}
            }
        }
    }
    let tree = tree(svg);
    let mut found = Vec::new();
    visit(tree.root(), tree.fontdb(), &mut found);
    found
}

/// Each letter under `node` with where it starts.
fn glyph_places(node: &Node, found: &mut Vec<(char, f32)>) {
    match node {
        Node::Group(group) => group
            .children()
            .iter()
            .for_each(|node| glyph_places(node, found)),
        Node::Text(text) => {
            for glyph in text
                .layouted()
                .iter()
                .flat_map(|span| &span.positioned_glyphs)
            {
                let letter = glyph.text.chars().next().unwrap_or(' ');
                found.push((letter, glyph.transform().tx));
            }
        }
        _ => {}
    }
}

/// A drawing with one text.
fn one_text(text: &str, family: u32, align: &str) -> String {
    json!({
        "type": "excalidraw", "version": 2, "source": "test", "files": {},
        "appState": { "viewBackgroundColor": "#ffffff" },
        "elements": [{
            "id": "text", "type": "text", "x": 0, "y": 0, "width": 400, "height": 25, "angle": 0,
            "strokeColor": "#1e1e1e", "backgroundColor": "transparent", "fillStyle": "solid",
            "strokeWidth": 2, "strokeStyle": "solid", "roughness": 1, "opacity": 100, "groupIds": [],
            "frameId": null, "roundness": null, "seed": 1, "version": 1, "versionNonce": 1,
            "isDeleted": false, "boundElements": null, "updated": 1, "link": null, "locked": false,
            "text": text, "originalText": text, "fontSize": 20, "fontFamily": family,
            "textAlign": align, "verticalAlign": "top", "containerId": null, "autoResize": true,
            "lineHeight": 1.25
        }]
    })
    .to_string()
}

/// The left and right ends of what is drawn.
fn ends(pixels: &Pixmap) -> (u32, u32) {
    let columns: Vec<u32> = (0..pixels.width())
        .filter(|x| (0..pixels.height()).any(|y| light(pixels, *x, y) < 128))
        .collect();
    (columns[0], columns[columns.len() - 1])
}

#[test]
fn every_kind() {
    let picture = drawn(EVERY_KIND, false);
    assert_eq!(picture.differences, Vec::<String>::new());
    let pixels = raster(&picture.svg);
    let boxes = boxes(EVERY_KIND);
    for (id, area) in &boxes {
        assert!(ink(&pixels, *area) > 20, "{id} is not drawn");
    }
    let of = |id: &str| {
        let area = boxes
            .iter()
            .find(|(other, _)| other == id)
            .expect("the element")
            .1;
        ink(&pixels, area)
    };
    for shape in ["rectangle", "ellipse", "diamond"] {
        let fill = |fill: &str| of(&format!("{shape}-{fill}"));
        assert!(fill("solid") > fill("cross-hatch"), "{shape}");
        assert!(fill("cross-hatch") > fill("hachure"), "{shape}");
        assert!(fill("zigzag") > fill("hachure"), "{shape}");
    }
    for width in ["1", "2"] {
        // How many pieces the upper edge of the rectangle is in.
        let pieces = |style: &str| {
            let id = format!("stroke-{style}-{width}");
            let area = boxes
                .iter()
                .find(|(other, _)| *other == id)
                .expect("the element")
                .1;
            let [left, top, right, _] = area;
            let columns: Vec<bool> = (left as u32 + 8..right as u32 - 8)
                .map(|x| {
                    ink(
                        &pixels,
                        [f64::from(x), top - 4.0, f64::from(x) + 1.0, top + 4.0],
                    ) > 0
                })
                .collect();
            columns
                .windows(2)
                .filter(|pair| !pair[0] && pair[1])
                .count()
        };
        assert_eq!(pieces("solid"), 0, "{width}");
        assert!(pieces("dashed") >= 3, "{width}");
        assert!(pieces("dotted") > pieces("dashed"), "{width}");
    }
    // A child of a frame ends at the frame's edge.
    let frame = boxes
        .iter()
        .find(|(id, _)| id == "frame")
        .expect("the frame")
        .1;
    let beyond = [frame[2] + 3.0, frame[1], frame[2] + 80.0, frame[3]];
    assert_eq!(ink(&pixels, beyond), 0);
}

#[test]
fn russian_text() {
    let svg = drawn(LETTERS, false).svg;
    let letters = letters(&svg);
    assert!(!svg.contains('?'), "a letter was replaced");
    let lost: BTreeSet<char> = letters
        .iter()
        .filter(|(_, family)| family.is_none())
        .map(|(letter, _)| *letter)
        .collect();
    // Nothing here has these; on a person's machine the system's fonts do.
    assert_eq!(lost, BTreeSet::from(['中', '文', '日', '本', '🙂']));

    let phrase = "Съешь же ещё этих мягких булок, Ёж";
    for (font, russian) in [
        (1, "Virgil"),
        (2, "Liberation Sans"),
        (3, "Cascadia Code"),
        (5, "Excalifont"),
        (6, "Nunito"),
        (7, "Liberation Sans"),
        (8, "Liberation Sans"),
        (9, "Liberation Sans"),
    ] {
        // With a letter that most of the fonts lack: it must not take the others with it.
        let svg = drawn(
            &one_text(&format!("Wave {phrase} ₽ 5"), font, "left"),
            false,
        )
        .svg;
        let found = self::letters(&svg);
        let text: String = found.iter().map(|(letter, _)| *letter).collect();
        assert_eq!(text, format!("Wave {phrase} ₽ 5"), "font {font}");
        for (letter, family) in found {
            if ('А'..='ё').contains(&letter) {
                assert_eq!(family.as_deref(), Some(russian), "{letter} in font {font}");
            }
            if letter.is_ascii_alphanumeric() {
                let own = match font {
                    7 => "Lilita One",
                    8 => "Comic Shanns",
                    _ => russian,
                };
                assert_eq!(family.as_deref(), Some(own), "{letter} in font {font}");
            }
        }
    }
}

/// A letter and its mark apart, as macOS writes names of files.
#[test]
fn marks_apart() {
    let apart = drawn(
        &one_text("Мо\u{438}\u{306} \u{435}\u{308}ж", 1, "left"),
        false,
    )
    .svg;
    let whole = drawn(&one_text("Мой ёж", 1, "left"), false).svg;
    assert_eq!(letters(&apart), letters(&whole));
    assert!(
        letters(&apart)
            .iter()
            .all(|(_, family)| family.as_deref() == Some("Virgil"))
    );
    // In the file the line break before a mark is the letter `n` after a backslash: no letter to join.
    let file = one_text("a\n\u{301}b \\n\u{303}", 1, "left");
    assert!(file.contains("a\\n\u{301}b"));
    drawn(&file, false);
}

/// Letters whose width is only guessed at keep their shape, and an emoji its own.
#[test]
fn only_known_letters_are_fitted() {
    let fitted = |text: &str| {
        let svg = drawn(&one_text(text, 1, "left"), false).svg;
        svg.matches("textLength").count()
    };
    assert_eq!(
        fitted("a\u{22c5}b"),
        0,
        "a dot is not drawn out into a dash"
    );
    assert_eq!(fitted("x हिन्दी |end"), 0);
    assert_eq!(fitted("ok 1\u{fe0f}\u{20e3} \u{1f680} \u{1f525} done"), 0);
    assert_eq!(fitted("Ωμέγα |end"), 1);
}

/// A line of two fonts stands where a line of one does.
#[test]
fn lines_of_two_fonts_are_aligned() {
    let ends =
        |text: &str, align: &str| ends(&raster(&drawn(&one_text(text, 7, align), false).svg));
    let near = |a: u32, b: u32| a.abs_diff(b) <= 2;
    let (left, _) = ends("Hi мир H", "left");
    assert!(near(left, 11), "{left}");
    let (_, right) = ends("Hi мир H", "right");
    assert!(near(right, 409), "{right}");
    let (left, right) = ends("Hi мир H", "center");
    assert!(near(left + right, 420), "{left} {right}");
    // Its parts do not run into each other: it is as wide as they are.
    let width = |text: &str| {
        let (left, right) = ends(text, "left");
        right - left
    };
    assert!(width("Hмир") > width("мир"));
    assert!(width("HмирH") > width("Hмир"));
}

/// Whatever font the system has, a line of two fonts keeps its words apart: Cascadia Code, wider than
/// the Arial the places are reckoned with, stands in for the system's.
#[test]
fn a_wide_font_of_the_system() {
    let svg = drawn(&one_text("Hi широкие буквы Hi", 7, "left"), false).svg;
    let gap = |family: &str| {
        let mut fonts = fonts();
        fonts.set_sans_serif_family(family);
        let mut places = Vec::new();
        for node in tree_with(&svg, fonts).root().children() {
            glyph_places(node, &mut places);
        }
        let place = |wanted: char| {
            let found = places.iter().rev().find(|(letter, _)| *letter == wanted);
            found.expect("the letter").1
        };
        place('H') - place('ы')
    };
    let (usual, wide) = (gap("Liberation Sans"), gap("Cascadia Code"));
    // From the start of "ы" to the start of "H": the letter and a space.
    assert!(usual > 15.0, "{usual}");
    assert!((usual - wide).abs() < 5.0, "{usual} {wide}");
}

#[test]
fn names_its_fonts() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let files: u64 = std::fs::read_dir(folder)
        .expect("fonts")
        .map(|file| file.expect("a file").metadata().expect("its size").len())
        .sum();
    for text in [EVERY_KIND, LETTERS] {
        let svg = drawn(text, false).svg;
        for carried in ["@font-face", "font/woff", "application/font", "<style"] {
            assert!(!svg.contains(carried), "{carried}");
        }
        assert!((svg.len() as u64) < files / 10);
    }
}

#[test]
fn dark() {
    let surface = Color::from_rgba8(0x1a, 0x1a, 0x1a, 0xff);
    for text in [EVERY_KIND, LETTERS] {
        let day = raster(&drawn(text, false).svg);
        let night = raster_on(&drawn(text, true).svg, surface);
        assert_eq!((day.width(), day.height()), (night.width(), night.height()));
    }
    let night = raster_on(&drawn(EVERY_KIND, true).svg, surface);
    // The black edge of a rectangle is light, and its pale yellow fill is dark.
    let edge = (0..30).map(|x| light(&night, x, 55)).max();
    assert!(edge > Some(180), "{edge:?}");
    let fill = light(&night, 10 + 360 + 75, 55);
    assert!((0x14..0x60).contains(&fill), "{fill}");
}

/// The ordinary white canvas is not drawn, so that the drawing lies on the window's own surface. A canvas
/// that someone gave a color keeps it.
#[test]
fn canvas() {
    let on = |canvas: Value| {
        json!({
            "type": "excalidraw", "version": 2, "source": "", "files": {},
            "appState": canvas,
            "elements": [{ "type": "ellipse", "x": 0, "y": 0, "width": 200, "height": 80 }]
        })
        .to_string()
    };
    let nothing_on = |canvas: &str| {
        json!({
            "type": "excalidraw", "elements": [], "appState": { "viewBackgroundColor": canvas }
        })
        .to_string()
    };
    // How opaque the picture is beside what is drawn.
    let corner = |text: &str, dark: bool| {
        let pixels = raster_on(&drawn(text, dark).svg, Color::TRANSPARENT);
        let size = (pixels.width(), pixels.height());
        (pixels.pixel(1, 1).expect("a corner").alpha(), size)
    };
    for dark in [false, true] {
        for ordinary in [
            json!({}),
            json!({ "viewBackgroundColor": "#ffffff" }),
            json!({ "viewBackgroundColor": "#FFF" }),
            json!({ "viewBackgroundColor": "white" }),
            json!({ "viewBackgroundColor": "transparent" }),
        ] {
            let text = on(ordinary);
            assert_eq!(corner(&text, dark), (0, (220, 100)), "{text}");
        }
        for color in ["#fffce8", "#f8f9fa", "#1e1e1e"] {
            let text = on(json!({ "viewBackgroundColor": color }));
            assert_eq!(corner(&text, dark), (255, (220, 100)), "{text}");
        }
        for (empty, opaque) in [
            (String::new(), 0),
            (nothing_on("#ffffff"), 0),
            (nothing_on("#fffce8"), 255),
        ] {
            assert_eq!(corner(&empty, dark), (opaque, (800, 600)), "{empty}");
        }
    }
}

#[test]
fn what_is_not_a_drawing() {
    for empty in [
        "",
        " \n",
        "\u{feff}",
        r#"{"type":"excalidraw","version":2,"elements":[]}"#,
        // Excalidraw opens these as empty too.
        r#"{"type":"excalidraw","elements":null}"#,
        r#"{"type":"excalidraw","version":3}"#,
        r#"{"type":"excalidraw","elements":[],"appState":null,"files":null}"#,
    ] {
        for dark in [false, true] {
            let picture = drawn(empty, dark);
            assert_eq!(picture.differences, Vec::<String>::new());
            let pixels = raster_on(&picture.svg, Color::TRANSPARENT);
            let drawn = pixels.pixels().iter().any(|pixel| pixel.alpha() > 0);
            assert!(!drawn, "{empty:?}");
            assert!(pixels.width() >= 400 && pixels.height() >= 300, "{empty:?}");
        }
    }
    let why = |text: &str| draw(text, false).expect_err("not a drawing");
    let broken = why("{\n  \"type\": \"excalidraw\",\n  \"elements\": [,]\n}");
    assert!(
        broken.starts_with("This is not an Excalidraw drawing: "),
        "{broken}"
    );
    assert!(broken.contains("line 3"), "{broken}");
    let half = why(&EVERY_KIND[..EVERY_KIND.len() / 2]);
    assert!(half.contains("line "), "{half}");
    for (other, reason) in [
        ("{}", r#"its "type" is not "excalidraw""#),
        (
            r#"{"name":"glint","version":"1.0.0"}"#,
            r#"its "type" is not "excalidraw""#,
        ),
        ("[]", "its JSON is not an object"),
        (
            r#"{"type":"excalidrawlib","version":2}"#,
            "it is a library of shapes",
        ),
        (
            r#"{"type":"excalidraw/clipboard","elements":["excalidrawlib"]}"#,
            "it is a copy of shapes from the clipboard",
        ),
        (
            r#"{"type":"excalidraw","elements":5}"#,
            r#"its "elements" is of another kind"#,
        ),
    ] {
        assert_eq!(
            why(other),
            format!("This is not an Excalidraw drawing: {reason}")
        );
    }
}

/// What an agent leaves out of a file, Excalidraw's own defaults fill in.
#[test]
fn a_short_file() {
    let short = r#"{ "type": "excalidraw", "elements": [
        { "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 80 },
        { "type": "text", "x": 20, "y": 20, "text": "Order service" }] }"#;
    let picture = drawn(short, false);
    let pixels = raster(&picture.svg);
    assert!(
        ink(&pixels, [10.0, 85.0, 200.0, 95.0]) > 100,
        "the rectangle"
    );
    assert!(
        letters(&picture.svg)
            .iter()
            .any(|(letter, _)| *letter == 'O'),
        "the text"
    );
}

/// A character that XML has no place for, as the line break that comes from slides.
#[test]
fn characters_xml_forbids() {
    for odd in ['\u{b}', '\u{1}', '\u{0}', '\u{fffe}', '\u{ffff}'] {
        let svg = drawn(&one_text(&format!("up{odd}down"), 5, "left"), false).svg;
        assert_eq!(letters(&svg).len(), "up down".len(), "{odd:?}");
        drawn(&one_text(&odd.to_string(), 6, "left"), false);
        drawn(
            &json!({ "type": "excalidraw", "elements": [{ "type": "frame", "id": "frame",
                "x": 0, "y": 0, "width": 200, "height": 100, "name": format!("up{odd}down") }] })
            .to_string(),
            false,
        );
    }
    drawn(&one_text("\u{200f}", 6, "left"), false);
}

/// A picture that is not in the file, or that Glint cannot read, leaves a sign and a line in the log.
#[test]
fn pictures_that_cannot_be_shown() {
    let mut file: Value = serde_json::from_str(EVERY_KIND).expect("JSON");
    let elements = file["elements"].as_array_mut().expect("elements");
    elements.retain(|element| element["id"] == "picture-png");
    let pixels = "Qk1GAAAAAAAAADYAAAAoAAAAAgAAAAIAAAABABgAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAA/////////wAA/////////wAA";
    let bmp = json!({ "png": { "mimeType": "image/bmp", "id": "png", "created": 1,
        "dataURL": format!("data:image/bmp;base64,{pixels}") } });
    for files in [json!({}), bmp] {
        file["files"] = files;
        let picture = drawn(&file.to_string(), false);
        assert_eq!(picture.differences.len(), 1, "{:?}", picture.differences);
        let pixels = raster(&picture.svg);
        assert_eq!(light(&pixels, 15, 15), 0xe7);
        assert_eq!(
            light(&pixels, 10 + 60, 10 + 70),
            0x88,
            "the sign in the middle"
        );
    }
}

#[test]
fn a_mark_at_the_start() {
    drawn(&format!("\u{feff}{EVERY_KIND}"), false);
}
