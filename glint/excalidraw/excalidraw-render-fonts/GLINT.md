# What Glint changed in excalidraw-render-fonts

This is the crate `excalidraw-render-fonts` 0.1.0 from crates.io (its licences are in
`LICENSE-BUNDLE.txt`). `excalidraw-render` measures text with these fonts; they are not in the SVG.

One font was replaced. The crate has Liberation Sans 1.05, which is from before Liberation Fonts 2 took
the SIL Open Font License, while the crate names that licence for it. Here it is Liberation Sans 2.1.5, which
has it: `fonts/Liberation/LiberationSans-Regular.woff2` is Ubuntu's `fonts-liberation` 2.1.5 packed with
`woff2_compress`, and its sizes and checksums in `src/generated/revision_1.rs` are the new file's. The
letters have the same widths, but for `·` and `‒`, and the new one has no U+2011 and none of three letters
for private use. The crate's `catalog/`, the record of how it was made,
still describes the old file.

The checksum of a font is looked at only in a debug build (`src/lib.rs`): in Glint this took half the time
of a drawing with many texts, and the fonts are part of the program. The crate's own tests are not run
here.
