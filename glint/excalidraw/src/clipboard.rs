//! Only an explicit paste carries clipboard contents into a session.
//! Copying a part of the canvas must not include the rest of its images.
use excalidraw_core::{
    editor::Editor,
    model::{Files, Kind, Scene, new_id},
};
use serde_json::Value;
use std::{collections::HashSet, sync::Arc};

fn referenced(scene: &mut Scene) {
    let used: HashSet<_> = scene
        .elements
        .iter()
        .filter(|e| e.kind == Kind::Image)
        .filter_map(|e| e.file_id.as_deref())
        .collect();
    scene.files.retain(|id, _| used.contains(id.as_str()));
}

pub(crate) fn copy(ed: &Editor) -> Result<Option<String>, String> {
    if ed.selected.is_empty() {
        return Ok(None);
    }
    let mut selection = ed.selection_scene();
    referenced(&mut selection);
    let mut data = serde_json::json!({"type":"excalidraw/clipboard","elements":selection.elements.iter().map(|e|e.to_json()).collect::<Vec<_>>()});
    let mut files = serde_json::Map::new();
    for (id, file) in &selection.files {
        files.insert(
            id.clone(),
            serde_json::to_value(&**file).map_err(|e| e.to_string())?,
        );
    }
    data["files"] = Value::Object(files);
    serde_json::to_string(&data)
        .map(Some)
        .map_err(|e| e.to_string())
}

pub(crate) fn paste(
    ed: &mut Editor,
    text: &str,
    at: [f64; 2],
    reserved: &HashSet<String>,
) -> Files {
    let Ok(mut other) = Scene::parse(text) else {
        return Files::new();
    };
    if other.elements.is_empty() {
        return Files::new();
    }
    let mut ids = HashSet::new();
    if other.elements.iter().any(|e| !ids.insert(e.id.clone())) {
        return Files::new();
    }
    referenced(&mut other);
    // An id collision must never replace a picture that is already on the canvas.
    for (id, mut file) in std::mem::take(&mut other.files) {
        if reserved.contains(&id) {
            if ed
                .scene
                .files
                .get(&id)
                .is_some_and(|existing| existing.data_url == file.data_url)
            {
                continue;
            }
            let fresh = new_id();
            for e in &mut other.elements {
                if e.file_id.as_ref() == Some(&id) {
                    Arc::make_mut(e).file_id = Some(fresh.clone());
                }
            }
            Arc::make_mut(&mut file).id = fresh.clone();
            other.files.insert(fresh, file);
        } else {
            other.files.insert(id, file);
        }
    }
    // A frame outside the copied set is not a parent of the pasted
    // shapes. A copied frame and its children keep their relationship.
    for e in &mut other.elements {
        if e.frame_id.as_ref().is_some_and(|f| !ids.contains(f)) {
            Arc::make_mut(e).frame_id = None;
        }
    }
    ed.paste(&other, at);
    ed.update_frames(&ed.selected.clone(), at);
    other.files
}
