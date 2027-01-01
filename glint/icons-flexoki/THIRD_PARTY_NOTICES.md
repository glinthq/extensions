# Third-party notices

This package is made from the icons of Flexoki for Orca, which combines work from the following sources. Its own part is under
the MIT license (see `LICENSE`); the icons derived from @pierre/trees are under Apache 2.0 (see `LICENSES/Apache-2.0.txt`).

## 1. Flexoki colors

- Source: https://github.com/kepano/flexoki, https://stephango.com/flexoki
- Author: Steph Ango. License: MIT. Copyright (c) 2023 Steph Ango.
- Used in: the colors of the icons, which are the Flexoki 500 accents.

## 2. Symbols icon theme

- Source: https://github.com/miguelsolorio/vscode-symbols, commit `a405d32cca082d838ad7739b6d0044dea9dbbb79`
- Author: Miguel Solorio. License: MIT. Copyright (c) 2020-22 Miguel Solorio. Full text: `notices/symbols-license.txt`.
- Files: the SVGs in `icons/` and `light/icons/` that are not listed under section 3. Some of them were drawn for Flexoki for
  Orca on the document and folder outlines of Symbols.
- Changes: comments, editor metadata, `<style>` and unsupported attributes removed; file types recolored to a single color, a
  Flexoki 500 accent or a neutral one; `csv` and `editorconfig` redrawn; viewBox normalized (square, cropped to the artwork,
  optical vertical offset); the lists of files and extensions merged and shortened.

## 3. @pierre/trees icons

- Source: https://github.com/pierrecomputer/pierre, npm package `@pierre/trees` version 1.0.0
  (tarball sha1 `ffd720bb975d7d7b95ae09362eddec0a0bff7927`)
- Author: Pierre Computer Company. License: Apache License 2.0. Copyright 2025 Pierre Computer Company.
  Full text: `LICENSES/Apache-2.0.txt`; the package's own files are `notices/pierre-license.md` and `notices/pierre-notice.md`.
- Files: the 40 SVGs in `icons/` and `light/icons/` with a comment "Derived from @pierre/trees".
- Changes (Apache-2.0 section 4(b)): each symbol of the "complete" built-in set was made a standalone SVG with the geometry
  untouched; the colors were replaced by Flexoki 500 accents, or by one color for dark themes and one for light ones; `class`
  attributes removed; the viewBox was rewritten to a square cropped to the artwork with a small optical vertical offset;
  whitespace and unused ids were minified; a change-notice comment was added to each file.
- This project is not affiliated with or endorsed by Pierre Computer Company; no Pierre trademarks are used.

### NOTICE (Apache-2.0 section 4(d)), reproduced from the package's `NOTICE.md`

This project includes some code derived from
[@headless-tree/core](https://github.com/lukasbach/headless-tree).

The initial version of this project used `headless-tree` as the underlying tree
implementation. We have since written our own core at `packages/path-store`, but
many of the best ideas from `headless-tree` made their way to `path-store` and
`trees`. It's hard to identify exactly which code this is at this point, but
definitely things like the drag and drop implementation and the general list
approach to rendering and I'm sure more. The work that `@lukasbach` has
contributed to this space is greatly appreciated. `<3`

Original license for `headless-tree/core`:

```
MIT License

Copyright (c) 2023 Lukas Bach

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```
