# Third-party notices

`syntaxes/stata.tmLanguage.json` is adapted from [kylebarron/language-stata](https://github.com/kylebarron/language-stata/tree/vscode), `grammars/stata.json` at commit [`a25b526d271ab747e373d05fade84cd11820188b`](https://github.com/kylebarron/language-stata/tree/a25b526d271ab747e373d05fade84cd11820188b).

Copyright (c) 2017 Kyle Barron. Distributed under the MIT License, reproduced in [licenses/Kyle-Barron-MIT.txt](licenses/Kyle-Barron-MIT.txt).

Changes: reformatted as JSON; removed the external `source.sql` include; converted one string capture to a TextMate capture object (`{ "name": ... }`) required by Orca. Orca does not resolve grammars outside a plugin. SQL query bodies inside `odbc` statements therefore receive no embedded SQL highlighting. All remaining grammar includes resolve within this plugin.
