# The fonts of an Excalidraw drawing

The SVG names these families, and Glint draws its text with these files. They are the fonts of
Excalidraw 0.18.1. Excalidraw has each of them cut into parts by letter, and the parts have names that
clash; these are whole.

| File | Licence | Copyright | Where the file is from | What was done to it |
|---|---|---|---|---|
| `Excalifont-Regular.ttf` | OFL 1.1 | (c) 2024 by Excalidraw; derived from Virgil by Your Own Font Foundry, with modifications by Jan Filipek / DizajnDesign | npm `@excalidraw/excalidraw` 0.17.1-3cfcc7b | Unpacked from WOFF2 |
| `Virgil-Regular.ttf` | OFL 1.1 | (c) 2011 by Your Own Font Foundry, with Reserved Font Name Virgil | npm `@excalidraw/excalidraw` 0.17.1-62228e0 | Unpacked from WOFF2 |
| `CascadiaCode-Regular.ttf` | OFL 1.1 | (c) 2019 - Present, Microsoft Corporation, with Reserved Font Name Cascadia Code | npm `@excalidraw/excalidraw` 0.17.1-62228e0 | Unpacked from WOFF2 |
| `Nunito-Medium.ttf` | OFL 1.1 | 2014 The Nunito Project Authors (https://github.com/googlefonts/nunito) | npm `@expo-google-fonts/nunito` 0.4.2 | Nothing |
| `LilitaOne-Regular.ttf` | OFL 1.1 | (c) 2011 Juan Montoreano (juan@remolacha.biz), with Reserved Font Name Lilita | npm `@expo-google-fonts/lilita-one` 0.4.1 | Nothing |
| `LiberationSans-Regular.ttf` | OFL 1.1 | Digitized data (c) 2010 Google Corporation, with Reserved Font Arimo, Tinos and Cousine; (c) 2012 Red Hat, Inc., with Reserved Font Name Liberation | Ubuntu `fonts-liberation` 2.1.5 | Nothing |
| `ComicShanns-Regular.ttf` | MIT | (c) 2018 Shannon Miwa and others, see `ComicShanns-MIT.txt` | npm `@excalidraw/excalidraw` 0.18.1 | Its four parts joined by `comic-shanns.py` |

The licences are in `OFL-1.1.txt` and `ComicShanns-MIT.txt`. The OFL lets a font be bundled with a
program and passed on, as long as it is not sold by itself and its copyright and licence go with it. It
keeps a reserved name from a modified font. Unpacking WOFF2 gives back the font that was packed: the
letters, widths and names of the two were compared and are the same, so these fonts keep their names.
Only Comic Shanns, which reserves no name and has the MIT licence, was put together anew.
