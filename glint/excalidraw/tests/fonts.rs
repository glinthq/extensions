//! The fonts of the manifest against the names in the SVG.

use std::collections::BTreeSet;
use std::path::Path;

use excalidraw::drawing::draw;
use fontdb::Database;

/// The families `svg` asks for, without the system's.
fn asked(svg: &str) -> BTreeSet<String> {
    svg.split("font-family=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .flat_map(|list| list.split(", "))
        .filter(|family| !["sans-serif", "monospace"].contains(family))
        .map(str::to_owned)
        .collect()
}

#[test]
fn names_match() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest =
        std::fs::read_to_string(folder.join("glint-extension.json")).expect("the manifest");
    let mut named = BTreeSet::new();
    let mut listed = BTreeSet::new();
    for file in manifest.split('"').filter(|text| text.ends_with(".ttf")) {
        let mut font = Database::new();
        font.load_font_file(folder.join(file)).expect("a font");
        let face = font.faces().next().expect("a face");
        named.insert(face.families[0].0.clone());
        listed.insert(file.trim_start_matches("fonts/").to_owned());
    }
    let there: BTreeSet<String> = std::fs::read_dir(folder.join("fonts"))
        .expect("fonts")
        .map(|file| {
            file.expect("a file")
                .file_name()
                .into_string()
                .expect("a name")
        })
        .filter(|name| name.ends_with(".ttf"))
        .collect();
    assert_eq!(listed, there, "the manifest names each font of the folder");

    // The drawing has a text in each of Excalidraw's fonts.
    let svg = draw(include_str!("every-kind.excalidraw"), false)
        .expect("a drawing")
        .svg;
    assert_eq!(asked(&svg), named);
}
