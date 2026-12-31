# Gradianto

Four dark palettes: green, purple, navy blue and violet-gray. A port of Gradianto by thvardhan.

Choose it with **Preferences: Color Theme...** in Glint:

- Gradianto Nature Green
- Gradianto Dark Fuchsia
- Gradianto Deep Ocean
- Gradianto Midnight Blue

## Authors

These themes were made for the Orca editor by [Azmandios](https://github.com/Azmandios/orca-gradianto). Glint's version is adapted from [version 0.1.0 of that package](https://github.com/stablyai/orca-community-mirror/tree/d2d9d8b5a8c52cd237a31c3ce8df1dd5cb9fd283).

The colors go back to:

- [Gradianto for JetBrains IDEs](https://github.com/thvardhan/Gradianto) by thvardhan

Glint's team made this version. The authors named here did not make it and do not endorse it.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- The Orca package has no colors for errors, warnings, conflicts and passed tests. Glint's team chose them, from the theme's own palette where it has ones that fit.
- Deleted files are red and files that Git does not track are green. The Orca package has them gray and pink. Glint uses the same red for failures.
- The backgrounds of added and removed lines are a light tint of green and red in Gradianto Dark Fuchsia and Gradianto Midnight Blue, in place of the Orca package's colors. In Gradianto Deep Ocean only those of removed lines are.
- The outline of text fields, which also marks the active tab in Glint, is stronger.
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE).
