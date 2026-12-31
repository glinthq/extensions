# Dev Toolbox

Select text in Glint and open the command palette with Cmd+Shift+P on macOS or
Ctrl+Shift+P on Windows and Linux. Search for **Dev Toolbox**. Commands run in a
trusted folder with Smart Mode on.

- **Format JSON** uses two spaces per level. **Minify JSON** removes whitespace
  between tokens. Both keep the original order, number spellings and string escapes.
- **Convert** works in all six directions between JSON, YAML and TOML. Select one
  complete document per range. The result contains the data without comments or
  the source layout. TOML dates and times become strings. Fractional numbers use
  double precision. Mapping keys must be strings. TOML needs a top-level object,
  signed 64-bit integers and no null values. Expand YAML aliases before converting.
  Custom tags, non-finite numbers and integers outside the supported 64-bit
  range cause an error. YAML output puts quotes around strings that older readers
  take for something else, such as `no`, `12:30:45` and `2026-12-31`.
- **Encode as Base64** and **Decode Base64** use standard Base64 with padding.
  The decoder ignores ASCII whitespace and requires UTF-8 text.
- **Encode URL Component** escapes UTF-8 bytes, including slashes and plus signs.
  **Decode URL Component** reads percent escapes as UTF-8. A literal plus stays a
  plus. A space encodes as `%20`.
- **Strip ANSI Escape Sequences** removes terminal controls such as colors,
  cursor movements and hyperlink wrappers. It keeps link labels, tabs and line breaks.
  A sequence cut short by the end of a line goes too. What is not certainly a
  control stays in the text, such as a window title without its end.

Each command transforms all nonempty selections together. One Undo restores
the original text. If a conversion fails, Glint shows the reason with the line and
column in the document, when one place is to blame, and leaves the whole document
alone. A caret by itself never selects the entire file: Glint asks for a selection.

Selecting whole lines is safe for the lines around them. The result ends with a
line break when the selection did. The two encoders are exact instead: they
encode every selected byte, and that includes the line break.

The component runs locally in Glint's sandbox. It reads the active document
through API 0.1 and requests no file, program or download permissions.
Glint normalizes decoded CR and CRLF line endings to LF in its text buffer.

A command accepts up to 8 MiB of selected text and 16 MiB of replacements.
Conversions between JSON, YAML and TOML accept up to 1 MiB per selection.
Very complex YAML documents and conversions that would repeat long table
paths or indentation can reach the memory safeguards earlier.

## Build and test

From this directory in the extensions repository, with Rust 1.100.0 and
the wasm32-wasip2 target available, run

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo nextest run --locked
cargo build --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/dev_toolbox.wasm extension.wasm
```

To try a local build, choose **Extensions: Install Extension from Location…**
in Glint and select this folder. The store builds the component from source.
Keep the lockfile in version control and leave the compiled component out.
