//! The same property commands describe the selection and set defaults for
//! the next stroke. A mixed selection has no active choice for that property.
use excalidraw_core::{
    color::{BACKGROUND_PICKS, STROKE_PICKS},
    editor::{Editor, Order, Style, stroke_width},
    gestures::Canvas,
    model::{Element, Kind},
};
use glint_extension_api::ActionState;

pub(crate) const TOOLS: [&str; 9] = [
    "selection",
    "rectangle",
    "diamond",
    "ellipse",
    "arrow",
    "line",
    "pencil",
    "text",
    "eraser",
];

pub(crate) const ORDER: [(&str, Order); 4] = [
    ("front", Order::Front),
    ("forward", Order::Forward),
    ("backward", Order::Backward),
    ("back", Order::Back),
];

#[derive(Clone, Copy)]
pub(crate) enum Choice {
    Stroke(usize),
    Background(usize),
    Fill(&'static str),
    Width(usize),
    Line(&'static str),
    Roughness(f64),
    Size(f64),
}

use Choice::*;

pub(crate) const CHOICES: &[(&str, Choice)] = &[
    ("stroke.black", Stroke(0)),
    ("stroke.red", Stroke(1)),
    ("stroke.green", Stroke(2)),
    ("stroke.blue", Stroke(3)),
    ("stroke.orange", Stroke(4)),
    ("background.transparent", Background(0)),
    ("background.pink", Background(1)),
    ("background.green", Background(2)),
    ("background.blue", Background(3)),
    ("background.yellow", Background(4)),
    ("fill.solid", Fill("solid")),
    ("fill.hachure", Fill("hachure")),
    ("fill.cross", Fill("cross-hatch")),
    ("fill.zigzag", Fill("zigzag")),
    ("width.thin", Width(0)),
    ("width.medium", Width(1)),
    ("width.bold", Width(2)),
    ("line.solid", Line("solid")),
    ("line.dashed", Line("dashed")),
    ("line.dotted", Line("dotted")),
    ("roughness.0", Roughness(0.)),
    ("roughness.1", Roughness(1.)),
    ("roughness.2", Roughness(2.)),
    ("size.16", Size(16.)),
    ("size.20", Size(20.)),
    ("size.28", Size(28.)),
    ("size.36", Size(36.)),
];

impl Choice {
    fn applies(self, e: &Element) -> bool {
        match self {
            Size(_) => e.is_text(),
            _ if matches!(e.kind, Kind::Frame | Kind::Image) => false,
            Stroke(_) => true,
            Line(_) | Roughness(_) if e.kind == Kind::Freedraw => false,
            Background(_) | Fill(_) => matches!(
                e.kind,
                Kind::Rectangle | Kind::Ellipse | Kind::Diamond | Kind::Line | Kind::Freedraw
            ),
            _ => !e.is_text(),
        }
    }

    fn matches(self, e: &Element) -> bool {
        match self {
            Stroke(i) => e.stroke_color == STROKE_PICKS[i],
            Background(i) => e.background_color == BACKGROUND_PICKS[i],
            Fill(s) => e.fill_style == s,
            Width(i) => e.stroke_width == stroke_width(&e.kind, i),
            Line(s) => e.stroke_style == s,
            Roughness(n) => e.roughness == n,
            Size(n) => e.size() == n,
        }
    }

    fn current(self, style: &Style) -> bool {
        match self {
            Stroke(i) => style.stroke == STROKE_PICKS[i],
            Background(i) => style.background == BACKGROUND_PICKS[i],
            Fill(s) => style.fill_style == s,
            Width(i) => style.width == i,
            Line(s) => style.stroke_style == s,
            Roughness(n) => style.roughness == n,
            Size(n) => style.font_size == n,
        }
    }

    pub(crate) fn apply(self, ed: &mut Editor) -> bool {
        let style = &mut ed.style;
        match self {
            Stroke(i) => style.stroke = STROKE_PICKS[i].into(),
            Background(i) => style.background = BACKGROUND_PICKS[i].into(),
            Fill(s) => style.fill_style = s.into(),
            Width(i) => style.width = i,
            Line(s) => style.stroke_style = s.into(),
            Roughness(n) => style.roughness = n,
            Size(n) => style.font_size = n,
        }
        let ids = ed.with_labels(&ed.selected);
        let mut changed = std::collections::HashSet::new();
        for id in ids {
            if !ed
                .get(&id)
                .is_some_and(|e| !e.locked && self.applies(e) && !self.matches(e))
            {
                continue;
            }
            ed.edit(&id, |e| match self {
                Stroke(i) => e.stroke_color = STROKE_PICKS[i].into(),
                Background(i) => e.background_color = BACKGROUND_PICKS[i].into(),
                Fill(s) => e.fill_style = s.into(),
                Width(i) => e.stroke_width = stroke_width(&e.kind, i),
                Line(s) => e.stroke_style = s.into(),
                Roughness(n) => e.roughness = n,
                Size(n) => e.set_font_size(n),
            });
            if matches!(self, Size(_)) {
                ed.remeasure(&id);
            }
            changed.insert(id);
        }
        if !changed.is_empty() {
            match self {
                Size(_) => ed.refresh(&changed),
                Width(_) => ed.refresh_arrows(&changed),
                _ => {}
            }
        }
        !changed.is_empty()
    }
}

pub(crate) fn states(canvas: &Canvas, idle: bool, out: &mut Vec<ActionState>) {
    let ed = &canvas.ed;
    let selected = !ed.selected.is_empty();
    let state = |id, enabled, on| ActionState {
        id,
        enabled: idle && enabled,
        on,
    };
    for name in TOOLS {
        out.push(state(
            format!("excalidraw.tool.{name}"),
            true,
            canvas.tool() == name,
        ));
    }
    for name in ORDER.iter().map(|x| x.0).chain(["duplicate"]) {
        out.push(state(format!("excalidraw.{name}"), selected, false));
    }
    for name in ["edit.copy", "edit.cut", "edit.paste"] {
        // The host queues these commands after a pending selection.
        // Copy with no selection falls back to the rendered picture.
        out.push(state(name.into(), true, false));
    }
    let elements = if selected {
        ed.elements_of(&ed.with_labels(&ed.selected))
    } else {
        Vec::new()
    };
    for &(name, choice) in CHOICES {
        let mut targets = elements.iter().filter(|e| choice.applies(e)).peekable();
        let on = if targets.peek().is_some() {
            targets.all(|e| choice.matches(e))
        } else {
            choice.current(&ed.style)
        };
        out.push(state(format!("excalidraw.{name}"), true, on));
    }
}
