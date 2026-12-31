//! Excalidraw: shows an `.excalidraw` file as the drawing it describes. Glint asks for the picture
//! of the file's text ([`drawing::draw`]) and draws the SVG with the fonts in `fonts/`.

pub mod drawing;

use glint_extension_api::{Extension, Level, Picture, ViewFile, host};

struct Excalidraw;

impl Extension for Excalidraw {
    fn draw(view: String, file: ViewFile) -> Result<Picture, String> {
        if view != "excalidraw.drawing" {
            return Err(format!("Excalidraw has no view {view}"));
        }
        let drawing = drawing::draw(&file.text, file.dark)?;
        for line in &drawing.differences {
            host::log(Level::Warning, &format!("{}: {line}", file.name));
        }
        Ok(Picture { svg: drawing.svg })
    }
}

glint_extension_api::register!(Excalidraw);
