# Ayu

Orange, green and blue code on near-white, slate or near-black. A port of Ayu by Ike Kurghinyan.

Choose it with **Preferences: Color Theme...** in Glint:

- Ayu Light (Glint)
- Ayu Mirage (Glint)
- Ayu Dark (Glint)

## Authors

These themes were made for the Orca editor by [Stably AI](https://github.com/stablyai/orca-plugins/tree/main/plugins/ayu-theme). Glint's version is adapted from [version 1.0.0 of that package](https://github.com/stablyai/orca-plugins/tree/3ad7e2c36acf9fabb4148b99359dca95d345ba4c/plugins/ayu-theme).

The colors go back to:

- [Ayu (VS Code color theme)](https://github.com/ayu-theme/vscode-ayu) by Ike Kurghinyan (MIT)

Glint's team made this version. The authors named here did not make it and do not endorse it.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- The Orca package has no colors for errors, warnings, passed tests, the backgrounds of changed lines and the states of files in Git. Glint's team chose them, from the theme's own palette where it has ones that fit.
- The outline of text fields, which also marks the active tab in Glint, is stronger in Ayu Dark (Glint).
- Selected text in the editor has the color that the author gives it in the terminal. The Orca package has none for the editor.
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE).
