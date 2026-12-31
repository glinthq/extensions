# IntelliJ New UI (unofficial)

Orange and green on dark gray, or blue and green on white. By xiaocLoveMoney. Unofficial, not made by JetBrains.

Choose it with **Preferences: Color Theme...** in Glint:

- IntelliJ New UI Dark
- IntelliJ New UI Light
- IntelliJ Islands Dark
- IntelliJ Islands Light

## Authors

These themes were made for the Orca editor by [xiaocLoveMoney](https://github.com/xiaocLoveMoney/idea-new-ui-themes). Glint's version is adapted from [version 1.1.5 of that package](https://github.com/stablyai/orca-community-mirror/tree/cdf816393fc588f262ef4829c922571f477c92c3).

The colors go back to:

- [IntelliJ Community](https://github.com/JetBrains/intellij-community) by JetBrains s.r.o. and contributors (Apache-2.0)

Glint's team made this version. The authors named here did not make it and do not endorse it. It is not affiliated with JetBrains, and the names belong to their owners.

## What was changed

Changed by Glint's team on 2026-12-31:

- The Orca package's interface, code and terminal colors became the keys of a VS Code color theme, which Glint reads.
- Glint's version has the colors only. The Orca package also has file icons and fonts.
- The Orca package has no colors for errors, warnings, conflicts and passed tests. Glint's team chose them, from the theme's own palette where it has ones that fit.
- Deleted files and removed lines are red. The Orca package has them gray, and Glint uses the same color for failures. The background of added lines is a light tint of green in place of the Orca package's color.
- Files that Git does not track are green in the two light themes. The Orca package has them red, next to its gray for deleted files.
- These terminal colors could hardly be read on the background and were made to stand out more: bright yellow in IntelliJ New UI Light and IntelliJ Islands Light.
- Colors that would be hard to read on the background are lighter or darker than the Orca package's.

## License

The port is under the MIT License ([LICENSE](LICENSE)). The colors come from IntelliJ Community, under the Apache License 2.0 ([NOTICE](NOTICE)).
