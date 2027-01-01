//! Glint's Excalidraw extension. The host owns the open file and its history.
//! This component keeps one preview and selection per open drawing.

#![forbid(unsafe_code)]

mod clipboard;
mod document;
mod layers;
mod session;
mod tools;

/// SVG rendering shared by the read-only view and the editor.
pub mod drawing {
    pub use excalidraw_svg::{Drawing, draw};
}

use glint_extension_api::{Answer, Event, Extension, Level, Picture, ViewFile, host};
use session::Session;
use std::{cell::RefCell, collections::HashMap};

const VIEW: &str = "excalidraw.drawing";

thread_local! {
    static TABS: RefCell<HashMap<u64,Session>>=RefCell::default();
}

/// The entry points exported to the Glint sandbox.
pub struct Excalidraw;

impl Extension for Excalidraw {
    fn draw(view: String, file: ViewFile) -> Result<Picture, String> {
        if view != VIEW {
            return Err(format!("Excalidraw has no view {view}"));
        }
        let drawing = drawing::draw(&file.text, file.dark)?;
        for line in &drawing.differences {
            host::log(Level::Warning, &format!("{}: {line}", file.name));
        }
        Ok(Picture { svg: drawing.svg })
    }

    fn edit(view: String, session: u64, event: Event) -> Result<Answer, String> {
        if view != VIEW {
            return Err(format!("Excalidraw has no view {view}"));
        }
        TABS.with_borrow_mut(|tabs| {
            if matches!(event, Event::Closed) {
                tabs.remove(&session);
                return Ok(session::empty());
            }
            if let Event::Opened(file) = event {
                tabs.remove(&session);
                let mut tab = Session::open(&file.text, file.dark)?;
                let answer = tab.picture(true);
                tabs.insert(session, tab);
                return Ok(answer);
            }
            if let Event::TextChanged(text) = event {
                // A file is often incomplete while another editor types it.
                // Keep the last frame until the next valid snapshot arrives.
                return tabs.entry(session).or_default().replace(&text);
            }
            tabs.get_mut(&session)
                .ok_or_else(|| "Reopen the drawing to edit it.".to_string())?
                .event(event)
        })
    }
}

glint_extension_api::register!(Excalidraw);
