# JB Style (unofficial)

Neutral dark grays or white, blue accent, orange or blue keywords. By cd3vane. Unofficial, not made by JetBrains.

Choose it with **Preferences: Color Theme...** in Glint:

- Islands Dark (JetBrains-style)
- Dark (JetBrains-style)
- Islands Light (JetBrains-style)

## Authors

These themes were made for the Orca editor by [cd3vane](https://github.com/cd3vane/jetbrains-orca). Glint's version is adapted from [version 1.0.1 of that package](https://github.com/stablyai/orca-community-mirror/tree/4f62572024f614ae2731d685a44db5c43abfa1e7).

The colors go back to:

- [IntelliJ Platform 2025.3 bundled themes (Islands Dark, Islands Light, Dark and Light)](https://github.com/JetBrains/intellij-community) by JetBrains s.r.o. and contributors (Apache-2.0)

Glint's team made this version. The authors named here did not make it and do not endorse it. It is not affiliated with JetBrains, and the names belong to their owners.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- The Orca package has no colors for errors, warnings, conflicts, passed tests and the backgrounds of changed words. Glint's team chose them, from the theme's own palette where it has ones that fit.
- Deleted files and removed lines are red. The Orca package has them gray, and Glint uses the same color for failures. The background of added lines is a light tint of green in place of the Orca package's color.
- These terminal colors could hardly be read on the background and were made to stand out more: bright yellow in Islands Light (JetBrains-style).
- Selected text in the editor has the color that the author gives it in the terminal in Islands Dark (JetBrains-style) and Dark (JetBrains-style). The Orca package has none for the editor.
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
