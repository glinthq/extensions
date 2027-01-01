//! Comparing two snapshots is cheap because the core copies an element only on
//! write. Motion without a geometry change keeps Glint's existing pixels.

use excalidraw_core::{
    geom::Bounds,
    model::{Element, Kind, Scene},
    shape,
};
use excalidraw_svg::{Renderer, layer_bounds};
use glint_extension_api::{Answer, Layer, Rect};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const PAPER: &str = "paper";

pub(crate) fn rect(b: Bounds) -> Rect {
    Rect {
        x: b.x1,
        y: b.y1,
        width: b.width(),
        height: b.height(),
    }
}

fn name(e: &Element) -> String {
    format!("e:{}", e.id)
}

fn only_moved(before: &Element, after: &Element) -> bool {
    let mut at_new_place = before.clone();
    at_new_place.x = after.x;
    at_new_place.y = after.y;
    &at_new_place == after
}

#[derive(Default)]
pub(crate) struct Layers {
    visible: Vec<Arc<Element>>,
    paper: Option<(f64, f64, f64, f64)>,
}

impl Layers {
    pub(crate) fn update(
        &mut self,
        scene: &Scene,
        hidden: Option<&str>,
        dark: bool,
        redraw: bool,
        out: &mut Answer,
    ) {
        let renderer = Renderer::new(scene, dark);
        out.bounds = rect(renderer.bounds());
        let paper = renderer.background();
        let mut order_changed = self.paper.is_some() != paper.is_some();
        match paper {
            Some(paper) => {
                let geometry = (paper.x, paper.y, paper.width, paper.height);
                if redraw || self.paper != Some(geometry) {
                    let resize = redraw
                        || self
                            .paper
                            .is_none_or(|(_, _, w, h)| w != paper.width || h != paper.height);
                    out.changed.push(Layer {
                        id: PAPER.into(),
                        x: paper.x,
                        y: paper.y,
                        svg: resize.then_some(paper.svg),
                    });
                }
                self.paper = Some(geometry);
            }
            None if self.paper.take().is_some() => out.removed.push(PAPER.into()),
            None => {}
        }
        // While writing, the upright native field replaces the SVG text.
        let visible = || {
            scene
                .elements
                .iter()
                .filter(|e| Some(e.id.as_str()) != hidden)
        };
        let same_order = self
            .visible
            .iter()
            .map(|e| &e.id)
            .eq(visible().map(|e| &e.id));
        order_changed |= !same_order;
        let mut by_id = HashMap::new();
        if !same_order {
            by_id.extend(self.visible.iter().map(|e| (e.id.as_str(), e)));
            let current: HashSet<_> = visible().map(|e| e.id.as_str()).collect();
            out.removed.extend(
                self.visible
                    .iter()
                    .filter(|e| !current.contains(e.id.as_str()))
                    .map(|e| name(e)),
            );
        }
        let previous = |i: usize, e: &Element| {
            if same_order {
                self.visible.get(i)
            } else {
                by_id.get(e.id.as_str()).copied()
            }
        };
        let mut related = HashMap::new();
        // A clip or the gap in an arrow follows its owner. When both
        // layers move together their relative geometry stays unchanged.
        for (i, e) in visible().enumerate() {
            if !matches!(e.kind, Kind::Frame | Kind::Text) {
                continue;
            }
            let old = previous(i, e);
            if old.is_some_and(|o| Arc::ptr_eq(o, e)) {
                continue;
            }
            let movement = old
                .filter(|o| only_moved(o, e))
                .map(|o| [e.x - o.x, e.y - o.y]);
            related.insert(e.id.as_str(), movement);
        }
        if let Some(id) = hidden {
            related.insert(id, None);
        }
        for (i, e) in visible().enumerate() {
            if !redraw && let Some(old) = previous(i, e) {
                let delta = [e.x - old.x, e.y - old.y];
                let changed = |id: &str| {
                    related
                        .get(id)
                        .is_some_and(|movement| *movement != Some(delta))
                };
                let inside = |id: &str| {
                    if e.kind != Kind::Image {
                        return false;
                    }
                    let Some(frame) = scene
                        .elements
                        .iter()
                        .find(|f| f.kind == Kind::Frame && f.id == id)
                    else {
                        return false;
                    };
                    let Some(was) = self.visible.iter().find(|f| f.id == id) else {
                        return false;
                    };
                    shape::unrotated_bounds(frame).contains_bounds(&shape::scene_bounds(e))
                        && shape::unrotated_bounds(was).contains_bounds(&shape::scene_bounds(old))
                };
                let independent = !e
                    .frame_id
                    .as_deref()
                    .is_some_and(|id| changed(id) && !inside(id))
                    && (e.kind != Kind::Arrow || !e.bound_text_id().is_some_and(changed));
                if independent && (Arc::ptr_eq(e, old) || old == e) {
                    continue;
                }
                // Moving a clipped element relative to its frame changes
                // which part is visible even if the frame did not change.
                let follows = |id: &str| related.get(id) == Some(&Some(delta));
                if only_moved(old, e)
                    && e.frame_id
                        .as_deref()
                        .is_none_or(|id| follows(id) || inside(id))
                    && (e.kind != Kind::Arrow || e.bound_text_id().is_none_or(follows))
                {
                    let b = layer_bounds(e);
                    out.changed.push(Layer {
                        id: name(e),
                        x: b.x1,
                        y: b.y1,
                        svg: None,
                    });
                    continue;
                }
            }
            let layer = renderer.layer(e);
            out.changed.push(Layer {
                id: name(e),
                x: layer.x,
                y: layer.y,
                svg: Some(layer.svg),
            });
        }
        if order_changed || (redraw && self.visible.is_empty()) {
            let ids = self
                .paper
                .iter()
                .map(|_| PAPER.to_owned())
                .chain(visible().map(|e| name(e)));
            out.order = Some(ids.collect());
        }
        self.visible.clear();
        self.visible.extend(visible().cloned());
    }
}
