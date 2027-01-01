# VS Code Defaults (unofficial)

Neutral dark gray or white, with blue keywords and green comments. A port of VS Code's own themes. Unofficial, not made by Microsoft.

Choose it with **Preferences: Color Theme...** in Glint:

- VS Code Dark+
- VS Code Dark Modern
- VS Code Light+
- VS Code Light Modern

## Authors

These themes were made for the Orca editor by [Stably AI](https://github.com/stablyai/orca-plugins/tree/main/plugins/vscode-default-themes). Glint's version is adapted from [version 1.0.2 of that package](https://github.com/stablyai/orca-plugins/tree/8bfa13ca05f17c1247015e029d06c99b3c6cc3d8/plugins/vscode-default-themes).

The colors go back to:

- [VS Code Default Themes](https://github.com/microsoft/vscode/tree/main/extensions/theme-defaults) by Microsoft Corporation (MIT)

Glint's team made this version. The authors named here did not make it and do not endorse it. It is not affiliated with Microsoft, and the names belong to their owners.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- Dark Modern, Light+ and Light Modern have no terminal palette in the Orca package. Theirs is the default one of VS Code's terminal.
- The Orca package has no colors for errors, warnings, passed tests, the backgrounds of changed lines and the states of files in Git. Glint's team chose them, from the theme's own palette where it has ones that fit.
- The Orca package has only five interface colors for Light+. Buttons, badges, the focus outline and the side bar have VS Code's own colors there. The selected row in lists is a paler blue than VS Code's.
- Selected text has VS Code's own color behind it, in the editor and in the terminal.
- Added, changed and deleted files and lines have VS Code's own colors.
- The selected row in lists stands out more in VS Code Light Modern.
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE).
