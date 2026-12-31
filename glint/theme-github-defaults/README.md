# GitHub Defaults (unofficial)

White, near-black or slate with red, blue and purple code colors. A port of GitHub's theme by Primer. Unofficial, not made by GitHub.

Choose it with **Preferences: Color Theme...** in Glint:

- GitHub Light Default (unofficial)
- GitHub Light High Contrast (unofficial)
- GitHub Dark Default (unofficial)
- GitHub Dark High Contrast (unofficial)
- GitHub Dark Dimmed (unofficial)

## Authors

These themes were made for the Orca editor by [Stably AI](https://github.com/stablyai/orca-plugins/tree/main/plugins/github-vscode-theme). Glint's version is adapted from [version 1.0.0 of that package](https://github.com/stablyai/orca-plugins/tree/3ad7e2c36acf9fabb4148b99359dca95d345ba4c/plugins/github-vscode-theme).

The colors go back to:

- [GitHub Theme (VS Code color theme)](https://github.com/primer/github-vscode-theme) by Primer (MIT)

Glint's team made this version. The authors named here did not make it and do not endorse it. It is not affiliated with GitHub, and the names belong to their owners.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- The Orca package has no colors for errors, warnings, passed tests, the backgrounds of changed lines and the states of files in Git. Glint's team chose them, from the theme's own palette where it has ones that fit.
- Selected text in the terminal has a tint behind it in the two High Contrast themes, because Glint does not change the color of selected text.
- Modified files and warnings have GitHub's own colors in the two light themes.
- The selected row in lists stands out more in GitHub Light Default (unofficial).
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE).
