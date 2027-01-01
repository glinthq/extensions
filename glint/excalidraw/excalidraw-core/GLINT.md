# What Glint takes from excalidraw-rs

This crate contains parts of [excalidraw-rs 1.8.0](https://github.com/Venom-a/excalidraw-rs/tree/e523854482ce194644bed618f214ee82a2483775),
commit `e523854482ce194644bed618f214ee82a2483775`. The MIT license in
[LICENSE](LICENSE) covers the original work and its port.

## Code

The source modules are `color`, `editor`, `elbow`, `fill`, `freehand`, `geom`,
`model`, `note`, `rough`, `shape`, `snapping` and `text`. The crate has its own
manifest, no window, and no build script from the desktop application.

- `gestures.rs` is a new, window-independent implementation of the interaction
  rules in the original canvas. Positions are in the drawing's coordinates.
  One snapshot at press or text entry is enough to preview, cancel and finish
  an edit. The eight resize handles and the rotation handle stay the same
  size on screen. Locked elements are excluded even inside a group.
- `gestures/creation.rs` implements rectangle, diamond, ellipse, arrow,
  line, pencil, text, sticky note, frame, bucket, eraser and the hand, which
  moves the camera in the host. A shape selects itself on release. The
  pencil, bucket and eraser stay active, and so does every tool after the
  `keepTool` command. The hand and the eraser give the tool before them
  back. A note and its first text are one edit. Polyline previews
  never add a vertex to the saved line. Enter finishes it at its last
  fixed point. The core distinguishes the finish command from cancellation,
  which discards the whole preview. The host decides which event to send.
  The mouse uses constant pressure for the default pencil. Dragging with
  Alt creates a copy with stable ids for the duration of the gesture.
  Duplicate moves a copy by ten units on both axes and leaves point editing.
  Only unlocked copies enter the selection.
- `editor.rs` has no history. The extension returns edits to Glint, which
  owns the document and its undo steps. Preview operations leave revision
  metadata alone. Older files can lack one side of a binding. The editor
  reconciles the two sides in memory on open. That repaired scene is the
  starting point for comparisons, so opening a drawing is not a rewrite.
  Layer ordering keeps labels with their shapes. Children move within a
  frame, and an outside shape crosses the entire frame in one step.
  Stroke width changes update attached arrows without measuring labels.
  A group made inside an open group is a part of it, and ungrouping leaves
  the groups around the selection alone.
- A simple translation keeps the label's stored dimensions. A label that fits
  its container does not move attached arrows. A route change, including a
  newly inserted point, repositions the arrow's label. Replacing a draft
  restores the initial geometry before laying out its new text.
- `model.rs` omits whole-file and clipboard serialization. Incomplete lines,
  coordinates outside the host's range and invalid references cannot be used
  as editable geometry. The extension preserves the source bytes it skipped.
  The core avoids unchecked assumptions about missing links and points.
- `fonts.rs` uses built-in font numbers. `text.rs` measures and wraps with
  the extension's own seven font files in `../fonts` using Rustybuzz. The
  desktop system-font loader, its tests and font fragments are omitted.
  The SVG renderer names the fonts and Glint supplies system fallback.
  The old font measurement tests for wrapping are retained. The extension's
  own drawing tests check the resulting text, glyphs and fallback fonts.
- `lang.rs` uses the supplied English fallback. The desktop calendar footer
  in `note.rs` is omitted to avoid a dependency on the local time zone.
  Snapping has no command in this view.

## Gesture comparisons

`tests/scenarios.json` and `tests/original.json` are unchanged copies from
the same commit. Run `cargo nextest run --manifest-path excalidraw-core/Cargo.toml`
from the extension's directory. The test in `tests/like_original.rs` replays
295 of the 550 scenarios. Its original fixture helpers set up drawings for
the editing tests. They cover shape, line and arrow setup, text,
labels, point edits and bindings, selection, groups, locks, transforms,
frames and deletion. The recorded lock key holds a tool. Separate tests in
`tests/integrity.rs` check locked elements in a file.

The second replay in `tests/cases/creation.rs` sends the production drawing
commands and pointer events for 340 scenarios. A duplicate has a replay of
its own in `tests/cases/commands.rs`. Both map the recorded shortcut names to
commands, the lock of a tool included. The harness supplies the recorded
binding preferences. Paint is compared by the area it covers, because its
outline may begin at another corner. Two differences are left:

- **note alt**, **note alt shift**. A note drawn from its middle stays where
  it was drawn. The reference moves it by its own size on release.
- **fill draw**. The area in a stroke with sharp corners is 5% smaller than
  in the reference, which rounds them differently.

The recorded Escape key for an unfinished line sends the finish command.
Separate tests exercise the cancellation event, the eraser on locked
elements, empty text, hover previews and Alt-dragged frames with labels.

The remaining recordings use unsupported tools or modes, host history,
snapping or panning. There are no recorded clipboard, style picker or
stacking commands. The extension tests the clipboard and
style changes directly. The core checks all four stack commands against
a model for every subset of four shapes with and without labels.
The comparison checks element properties, bindings by index, selection and
editing state. As in the original test, positions and points are compared
within 1.5 drawing units and other numbers within 0.021. Popup, scroll,
notifications, errors and alignment guides remain absent or at rest in
these scenarios.

The original editing replay allows these differences by scenario and
property in `DIFFERENCES`.

- **move esc**. Escape restores the starting position and selection. In the
  reference the rectangle stays where the drag ended and is deselected.
- **text small drag**. The test setup treats a displacement below the click
  threshold as a click. The reference starts the text lower.
- **filled double click off**. The text has a transparent background. The
  reference copies the shape's color into this unpainted property.
