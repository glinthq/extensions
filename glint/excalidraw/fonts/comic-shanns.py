"""Makes ComicShanns-Regular.ttf from the four parts that Excalidraw 0.18.1 has it in.

The whole file is not published: the older one in Excalidraw's packages has other widths and lacks
letters. Its licence (MIT) allows the joining and the name.

    pip install fonttools==4.69.1 brotli
    python3 comic-shanns.py <folder with ComicShanns-Regular-*.woff2> ComicShanns-Regular.ttf

The parts are in the npm package @excalidraw/excalidraw 0.18.1, dist/prod/fonts/ComicShanns.
"""

import pathlib
import sys
import tempfile

from fontTools.merge import Merger, Options
from fontTools.ttLib import TTFont

parts, out = pathlib.Path(sys.argv[1]), sys.argv[2]
with tempfile.TemporaryDirectory() as folder:
    files = []
    for part in parts.glob("ComicShanns-Regular-*.woff2"):
        font = TTFont(part, recalcTimestamp=False)
        # The part with the Latin letters first: the joined font takes its measures.
        first = 0 if 0x41 in font.getBestCmap() else 1
        font.flavor = None
        file = pathlib.Path(folder, f"{first}-{part.stem}.ttf")
        font.save(file)
        files.append(str(file))
    font = Merger(options=Options(drop_tables=["GDEF", "gasp"])).merge(sorted(files))
    font.recalcTimestamp = False
    font["head"].created = font["head"].modified = TTFont(files[0])["head"].modified
    for record in font["name"].names:
        # The parts say "Comic Shanns Regular", and a drawing asks for "Comic Shanns".
        if record.nameID == 1:
            record.string = "Comic Shanns"
    font.save(out)
