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
- `editor.rs` has no history. The extension returns edits to Glint, which
  owns the document and its undo steps. Preview operations leave revision
  metadata alone. Older files can lack one side of a binding. The editor
  reconciles the two sides in memory on open. That repaired scene is the
  starting point for comparisons, so opening a drawing is not a rewrite.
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
  Notes, the bucket and snapping have no tool or command in this view.

## Gesture comparisons

`tests/scenarios.json` and `tests/original.json` are unchanged copies from
the same commit. Run `cargo nextest run --manifest-path excalidraw-core/Cargo.toml`
from the extension's directory. The test in `tests/like_original.rs` replays
295 of the 550 scenarios. Its creation gestures set up drawings for the tests
and stay in the test binary. They cover shape, line and arrow setup, text,
labels, point edits and bindings, selection, groups, locks, transforms,
frames and deletion. The recorded lock key holds a tool. Separate tests in
`tests/integrity.rs` check locked elements in a file.

The rest use standalone tool shortcuts, unsupported tools or modes, copies,
erasers, snapping, panning or the original application's own undo history.
The comparison checks element properties, bindings by index, selection and
editing state. As in the original test, positions and points are compared
within 1.5 drawing units and other numbers within 0.021. Popup, scroll,
notifications, errors and alignment guides remain absent or at rest in
these scenarios.

Only these recorded differences from the original are allowed, each by
scenario and property in `DIFFERENCES`.

- **move esc**. Escape restores the starting position and selection. In the
  reference the rectangle stays where the drag ended and is deselected.
- **text small drag**. The test setup treats a displacement below the click
  threshold as a click. The reference starts the text lower.
- **filled double click off**. The text has a transparent background. The
  reference copies the shape's color into this unpainted property.
