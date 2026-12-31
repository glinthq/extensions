# Dim Sum

Muted colors on near-black or warm paper, plus two gray variants. By Dawid Sokół.

Choose it with **Preferences: Color Theme...** in Glint:

- Dim Sum
- Dim Sum Darker
- Dim Sum Mono
- Dim Sum Mono Light
- Dim Sum Paper
- Dim Sum Sunset
- Dim Sum Wave

## Authors

These themes were made for the Orca editor by [Dawid Sokół (dawidsok)](https://github.com/dawidsok/dim-sum-orca). Glint's version is adapted from [version 0.1.0 of that package](https://github.com/stablyai/orca-community-mirror/tree/637384fc7fc1bd75519cbc5dba9d32cbc4dff3e8).

The colors go back to:

- [dim-sum-theme](https://github.com/dawidsok/dim-sum-theme) by dawidsok
- [Flexoki](https://github.com/kepano/flexoki) by Steph Ango (the inspiration)

Glint's team made this version. The authors named here did not make it and do not endorse it.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- The Orca package has no colors for errors, warnings, passed tests, the backgrounds of changed lines and the states of files in Git. Glint's team chose them, from the theme's own palette where it has ones that fit.
- Dim Sum Mono and Dim Sum Mono Light are gray in the terminal too, as the author made them. Errors, warnings and Git colors use Glint's default colors there, so that they can be told apart. Only conflicts in Dim Sum Mono Light are violet, because Glint's orange looks like its color for modified files.
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

MIT. See [LICENSE](LICENSE).
