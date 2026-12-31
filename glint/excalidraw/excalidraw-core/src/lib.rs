//! The drawing model, vector geometry and window-independent interactions.
//! See GLINT.md for the upstream revision and changes.
#![forbid(unsafe_code)]

pub mod color;
pub mod editor;
pub mod elbow;
pub mod fill;
pub mod fonts;
pub mod freehand;
pub mod geom;
pub mod gestures;
mod lang;
pub mod model;
pub mod note;
pub mod rough;
pub mod shape;
pub mod snapping;
pub mod text;
