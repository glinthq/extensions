# What Glint changed in excalidraw-render

This is the crate `excalidraw-render` 0.1.0 from crates.io (MIT or Apache-2.0, `LICENSE-BUNDLE.txt`),
and beside it `excalidraw-render-fonts` 0.1.0. Each changed place in the code is marked `Glint:`.

The crate makes an SVG that carries its fonts, cut to the letters the drawing has. Glint draws an SVG
with the font files that lie in the extension's folder, and does not read fonts inside an SVG. So:

- **No fonts in the SVG** (`svg_fonts.rs`, `font_demand.rs`). Cutting and packing them took most of the
  time of a drawing. The SVG names the fonts as their files are named.
- **A line of text is written as a line** (`svg/write.rs`), as Excalidraw's own export does, and the
  font places its letters. The crate gave each letter a place, for a browser that has other fonts.
- **A letter the text's font lacks stays that letter** (`text.rs`, `svg.rs`). The crate wrote `?`. Now
  such letters are in a `<tspan>` of their own that asks for the system's font, as a browser would take
  it. The next letters of the text's font start after it: how wide it is, is told by Liberation Sans,
  whose widths are those of Arial and Helvetica, or, among monospace fonts, by their usual width.
- **No Xiaolai** (`text.rs`): the hand-drawn font for Chinese, Japanese and Korean is 12 MB. Without
  this change a drawing with such letters failed when the feature `cjk` is off.
- **Unpacked fonts are kept** from one drawing to the next (`fonts.rs`): unpacking them took a third of
  the time of a drawing with many texts.
- **`Cargo.toml`**: `excalidraw-render-fonts` is taken from the folder beside this one.

Not here: the crate's `Cargo.lock` and `Cargo.toml.orig`.
