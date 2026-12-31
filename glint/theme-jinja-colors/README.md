# Jinja Colors

Six classic palettes, four dark and two light, with vivid code colors. By Álvaro Vega.

Choose it with **Preferences: Color Theme...** in Glint:

- One Dark (Jinja)
- Dracula (Jinja)
- Monokai (Jinja)
- Nord (Jinja)
- GitHub Light (Jinja)
- Solarized Light (Jinja)

## Authors

These themes were made for the Orca editor by [Álvaro Vega](https://github.com/alvarovegaromero/orca-jinja-palettes). Glint's version is adapted from [version 1.0.1 of that package](https://github.com/stablyai/orca-community-mirror/tree/eaac6c186160aae6702f9f657cdf041cab379efd).

The colors go back to:

- [Atom One Dark](https://github.com/atom/atom/tree/master/packages/one-dark-syntax) (MIT)
- [Dracula](https://draculatheme.com) by Zeno Rocha (MIT)
- Monokai by Wimer Hazenberg
- [Nord](https://www.nordtheme.com) by Arctic Ice Studio (MIT)
- [GitHub VS Code theme](https://github.com/primer/github-vscode-theme) (MIT)
- [Solarized](https://ethanschoonover.com/solarized/) by Ethan Schoonover (MIT)

Glint's team made this version. The authors named here did not make it and do not endorse it. It is not affiliated with the projects whose palettes it uses, and the names belong to their owners.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface and code colors became the keys of a VS Code color theme, which Glint reads.
- The Orca package has no terminal palettes. In One Dark, red, green, yellow, blue, magenta and cyan are its code colors, the bright ones are lighter forms of them, and black and white were added. The others use the terminal palettes of Dracula, Monokai, Nord, GitHub Light and Solarized.
- The Orca package has no colors for errors, warnings, passed tests, the backgrounds of changed lines and the states of files in Git. Glint's team chose them, from the theme's own palette where it has ones that fit.
- Modified files and warnings have GitHub's own color in GitHub Light (Jinja).
- These terminal colors could hardly be read on the background and were made to stand out more: bright black in Nord (Jinja).
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
