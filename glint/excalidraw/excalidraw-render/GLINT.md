# What Glint changed in excalidraw-render

This is the crate `excalidraw-render` 0.1.0 from crates.io (MIT or Apache-2.0, `LICENSE-BUNDLE.txt`),
and beside it `excalidraw-render-fonts` 0.1.0. Each changed place in the code is marked `Glint:`.

The crate makes an SVG that carries its fonts, cut to the letters the drawing has. Glint draws an SVG
with the font files that lie in the extension's folder, and does not read fonts inside an SVG. And Glint
runs an extension's program in an interpreter, which is tens of times slower than the crate alone, and
stops a drawing after ten seconds.

## Text

- **No fonts in the SVG** (`svg_fonts.rs`, `font_demand.rs`). Cutting and packing them took most of the
  time of a drawing. The SVG names the fonts as their files are named.
- **A line of text is written as a line** (`svg/write.rs`), as Excalidraw's own export does, and the
  font places its letters. The crate gave each letter a place, for a browser that has other fonts.
- **A letter the text's font lacks stays that letter** (`text.rs`, `svg.rs`). The crate wrote `?`. Now
  such letters are in a `<tspan>` of their own that asks for the system's font, as a browser would take
  it. How wide they are is told by Liberation Sans, whose widths are those of Arial and Helvetica, or,
  among monospace fonts, by their usual width. The system's font may be wider, so the `<tspan>` says how
  long it is (`textLength`), and the letters are fitted into it. For letters that Liberation Sans lacks
  too the width is a guess, rather too wide: they keep their shape, and what follows them mostly stands
  further off than in a browser. An emoji of several characters stays in one piece.
- **A mark without a glyph stops nothing** (`text.rs`): a lone U+200F in Nunito, or U+FFFF in a frame's
  name, failed the whole drawing.
- **No Xiaolai** (`text.rs`): the hand-drawn font for Chinese, Japanese and Korean is 12 MB. Without
  this change a drawing with such letters failed when the feature `cjk` is off.
- **A character that XML forbids becomes a space** (`svg/write.rs`), as the line break that comes from
  slides. With one of them in it the whole SVG was unreadable.

## Pictures

- **A picture that is missing or cannot be read leaves a sign** (`image.rs`, `svg.rs`, `svg/write.rs`), a grey
  rectangle with an icon, as on Excalidraw's screen. The crate's SVG had an empty place, or its own box
  with words. This is also for BMP and ICO (`asset.rs`), which Glint does not draw in an SVG: the crate
  passed them on, and nothing was seen.

## The canvas

- **The ordinary white canvas is not drawn** (`svg.rs`), in the dark colors neither: Glint shows the
  drawing on its own surface, and Excalidraw's `#121212` was a darker rectangle on it. A canvas of
  another color is drawn. Hollow arrowheads are still filled with the canvas's color, which hides the
  line under them.

## Speed

- **Unpacked fonts are kept** from one drawing to the next (`fonts.rs`), and their checksums are looked
  at only in a debug build. The two took more than half the time of a drawing with many texts.
- **A picture's data** is gone through fewer times: its base64 is checked and written in large pieces
  (`asset/payload.rs`, `svg/sink.rs`), the start is enough to tell an SVG (`asset/svg.rs`), and what
  tells two pictures apart in one drawing is a fast hash and not SHA-256 (`asset.rs`).
- **A PNG or WebP is not unpacked to see that it can be** (`asset/png.rs`, `asset/webp.rs`). Its size, its
  chunks and, in a PNG, their checksums are still looked at, so a file that was cut off or a PNG that was
  damaged leaves the sign. Damage that these do not show, inside a chunk of a WebP or in a PNG that was
  written wrong, leaves an empty place, without a line in the log. With these two a drawing with a photo of
  3.5 MB, which took 6.5 s, takes 0.9 s.
- **The place in the JSON** that an error names is put together only for an error (`scene/json.rs`).

## Files

- **Any `version`, or none, and no `elements`** are read (`scene.rs`), as Excalidraw itself does, and
  `null` in the place of `elements`, `appState` or `files`.
- **`Cargo.toml`**: `excalidraw-render-fonts` is taken from the folder beside this one.

## Known differences from a browser

- In a line with letters written from right to left, a word in another font is drawn in the system's
  font too: the line is not cut into parts, because the parts would lose their order.

The crate's own tests are here as published, but Glint does not run them: many compare the SVG with fonts
in it, letters with places, or limits that were changed above. What Glint needs is in `../tests`.

Not here: the crate's `Cargo.lock` and `Cargo.toml.orig`.
