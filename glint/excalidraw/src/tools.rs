//! The same property commands describe the selection and set defaults for
//! the next stroke. A mixed selection has no active choice for that property.
//! The other commands here change the selection as a whole.
use excalidraw_core::{
    color::{BACKGROUND_PICKS, STROKE_PICKS},
    editor::{Align, Editor, Ids, Order, stroke_width},
    gestures::Canvas,
    model::{Element, Kind},
};
use glint_extension_api::ActionState;
use std::{cell::RefCell, collections::HashSet, sync::Arc};

pub(crate) const TOOLS: [&str; 13] = [
    "selection",
    "hand",
    "rectangle",
    "diamond",
    "ellipse",
    "arrow",
    "line",
    "pencil",
    "text",
    "frame",
    "note",
    "bucket",
    "eraser",
];

pub(crate) const ORDER: [(&str, Order); 4] = [
    ("front", Order::Front),
    ("forward", Order::Forward),
    ("backward", Order::Backward),
    ("back", Order::Back),
];

/// A command on the selection that is not a choice of its looks.
#[derive(Clone, Copy)]
pub(crate) enum Change {
    Group,
    Ungroup,
    Flip { horizontal: bool },
    Align(Align),
    Distribute { horizontal: bool },
    Lock,
    UnlockAll,
    CopyStyles,
    PasteStyles,
    Scale(f64),
    Wrap,
    AutoSize,
    Clear,
}

/// How much larger or smaller one press makes a text, as in Excalidraw.
const STEP: f64 = 1.1;

pub(crate) const CHANGES: [(&str, Change); 19] = [
    ("group", Change::Group),
    ("ungroup", Change::Ungroup),
    ("flipHorizontal", Change::Flip { horizontal: true }),
    ("flipVertical", Change::Flip { horizontal: false }),
    ("alignLeft", Change::Align(Align::Left)),
    ("alignRight", Change::Align(Align::Right)),
    ("alignTop", Change::Align(Align::Top)),
    ("alignBottom", Change::Align(Align::Bottom)),
    (
        "distributeHorizontal",
        Change::Distribute { horizontal: true },
    ),
    (
        "distributeVertical",
        Change::Distribute { horizontal: false },
    ),
    ("lock", Change::Lock),
    ("unlockAll", Change::UnlockAll),
    ("copyStyles", Change::CopyStyles),
    ("pasteStyles", Change::PasteStyles),
    ("textSmaller", Change::Scale(1. / STEP)),
    ("textLarger", Change::Scale(STEP)),
    ("wrap", Change::Wrap),
    ("autoSize", Change::AutoSize),
    ("clear", Change::Clear),
];

thread_local! {
    /// The element whose looks were copied, with its label. They can be
    /// given to an element in another drawing.
    static LOOKS: RefCell<Option<(Element, Option<Element>)>> = const { RefCell::new(None) };
}

impl Change {
    /// Whether it also moves elements in the stack.
    pub(crate) fn orders(self) -> bool {
        matches!(self, Self::Group | Self::Wrap)
    }

    fn enabled(self, ed: &Editor) -> bool {
        match self {
            Self::Group => ed.can_group(),
            Self::Ungroup => ed.can_ungroup(),
            Self::Align(_) => ed.can_align(),
            Self::Distribute { .. } => ed.can_distribute(),
            Self::UnlockAll => ed.elements().iter().any(|e| e.locked),
            Self::Scale(_) => ed
                .elements_of(&ed.with_labels(&ed.selected))
                .iter()
                .any(|e| e.is_text()),
            Self::AutoSize => ed
                .selection()
                .iter()
                .any(|e| e.is_text() && e.container_id.is_none()),
            Self::Clear => !ed.elements().is_empty(),
            Self::Flip { .. } | Self::Lock | Self::CopyStyles | Self::PasteStyles | Self::Wrap => {
                !ed.selected.is_empty()
            }
        }
    }

    pub(crate) fn apply(self, ed: &mut Editor) {
        if !self.enabled(ed) {
            return;
        }
        match self {
            Self::Group => ed.group_selected(),
            Self::Ungroup => ed.ungroup(),
            Self::Flip { horizontal } => ed.flip(horizontal),
            Self::Align(side) => ed.align(side),
            Self::Distribute { horizontal } => ed.distribute(horizontal),
            Self::Lock => ed.set_locked(&ed.selected.clone(), true),
            Self::UnlockAll => {
                let locked = ids(ed, |e| e.locked);
                ed.set_locked(&locked, false);
                ed.open_group = None;
                ed.selected = locked
                    .iter()
                    .filter(|id| ed.get(id).is_some_and(|e| e.container_id.is_none()))
                    .flat_map(|id| ed.group_of(id))
                    .collect();
            }
            Self::CopyStyles => {
                let looks = ed.selection().first().map(|e| {
                    let label = e.bound_text_id().and_then(|id| ed.get(id));
                    ((**e).clone(), label.map(|e| (**e).clone()))
                });
                LOOKS.set(looks);
            }
            Self::PasteStyles => LOOKS.with_borrow(|looks| {
                if let Some((from, label)) = looks {
                    ed.paste_style(from, label.as_ref());
                }
            }),
            Self::Scale(by) => scale_text(ed, by),
            Self::Wrap => ed.toggle_wrap(),
            Self::AutoSize => ed.toggle_auto_size(None),
            Self::Clear => ed.delete(&ids(ed, |_| true)),
        }
    }
}

fn ids(ed: &Editor, which: impl Fn(&Element) -> bool) -> Ids {
    ed.elements()
        .iter()
        .filter(|e| which(e))
        .map(|e| e.id.clone())
        .collect()
}

/// What was not there before.
pub(crate) fn added(ed: &Editor, before: &[Arc<Element>]) -> Ids {
    let old: HashSet<_> = before.iter().map(|e| &e.id).collect();
    ids(ed, |e| !old.contains(&e.id))
}

fn scale_text(ed: &mut Editor, by: f64) {
    let mut changed = HashSet::new();
    let mut sizes = Vec::new();
    for e in ed.elements_of(&ed.with_labels(&ed.selected)) {
        if !e.is_text() || e.locked {
            continue;
        }
        let size = (e.base_size() * by).round().max(1.);
        ed.edit(&e.id, |e| e.set_font_size(size));
        ed.remeasure(&e.id);
        changed.insert(e.id.clone());
        sizes.push(size);
    }
    ed.refresh(&changed);
    // The next text is like these, when they are alike.
    if let [size, others @ ..] = &sizes[..]
        && others.iter().all(|s| s == size)
    {
        ed.style.font_size = *size;
    }
}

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

/// Whether a choice is about notes, which have their own colors: the selected
/// ones, or the next one.
fn of_notes(canvas: &Canvas) -> bool {
    let selected = canvas.ed.selection();
    if selected.is_empty() {
        canvas.tool() == "note"
    } else {
        selected.iter().all(|e| e.kind == Kind::StickyNote)
    }
}

impl Choice {
    fn applies(self, e: &Element) -> bool {
        match self {
            Size(_) => e.is_text(),
            _ if matches!(e.kind, Kind::Frame | Kind::Image) => false,
            Stroke(_) => true,
            // A note always has a color, and its looks are its own.
            _ if e.kind == Kind::StickyNote => matches!(self, Background(1..)),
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

    fn current(self, canvas: &Canvas) -> bool {
        let style = &canvas.ed.style;
        let notes = of_notes(canvas);
        match self {
            Stroke(i) if notes => style.note_ink == STROKE_PICKS[i],
            Stroke(i) => style.stroke == STROKE_PICKS[i],
            Background(i) if notes => style.note_background == BACKGROUND_PICKS[i],
            Background(i) if canvas.tool() == "bucket" => canvas.paint() == BACKGROUND_PICKS[i],
            Background(i) => style.background == BACKGROUND_PICKS[i],
            Fill(s) => style.fill_style == s,
            Width(i) => style.width == i,
            Line(s) => style.stroke_style == s,
            Roughness(n) => style.roughness == n,
            Size(n) => style.font_size == n,
        }
    }

    pub(crate) fn apply(self, canvas: &mut Canvas) -> bool {
        let notes = of_notes(canvas);
        let ed = &mut canvas.ed;
        let style = &mut ed.style;
        match self {
            Stroke(i) if notes => style.note_ink = STROKE_PICKS[i].into(),
            Background(0) if notes => {}
            Background(i) if notes => style.note_background = BACKGROUND_PICKS[i].into(),
            Stroke(i) => style.stroke = STROKE_PICKS[i].into(),
            Background(i) => style.background = BACKGROUND_PICKS[i].into(),
            Fill(s) => style.fill_style = s.into(),
            Width(i) => style.width = i,
            Line(s) => style.stroke_style = s.into(),
            Roughness(n) => style.roughness = n,
            Size(n) => style.font_size = n,
        }
        let ids = ed.with_labels(&ed.selected);
        let mut changed = HashSet::new();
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
    for (name, change) in CHANGES {
        // This looks at the whole selection, which a drag has no need for.
        let enabled = idle && change.enabled(ed);
        out.push(state(format!("excalidraw.{name}"), enabled, false));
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
            choice.current(canvas)
        };
        out.push(state(format!("excalidraw.{name}"), true, on));
    }
}
