"""Writes THIRD-PARTY-LICENSES.txt: the libraries that are built into the extension, and their licences.

    python3 third-party.py            writes the file
    python3 third-party.py --check    fails if the file is not what the libraries say

It asks cargo which libraries the program is built from, and takes the licences from their packages.
Where a library lets one choose, the MIT licence is taken.
"""

import json
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).parent
OUT = HERE / "THIRD-PARTY-LICENSES.txt"
TARGET = "wasm32-wasip2"
# Two libraries whose packages have no licence file: whose it is, is told by their own page.
WITHOUT_A_FILE = {
    "alloc-stdlib": "alloc-no-stdlib",  # one repository, one licence
    "wuff": None,
}
HEAD = """\
The libraries that are built into this extension, and their licences.

The extension's own code is under the Apache License 2.0, see LICENSE. The fonts and their licences are
in the folder fonts. The editing and drawing core comes from excalidraw-rs 1.8.0, licensed under
the MIT License. See excalidraw-core/GLINT.md for the revision and changes. The renderer in
excalidraw-svg uses the extension's fonts to emit SVG text.

The rest are taken as published, without changes. The source of each is at the address beside its name.
This file is made by third-party.py.
"""
MIT = """\
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""


def cargo(*arguments):
    command = ["cargo", *arguments, "--locked", "--manifest-path", str(HERE / "Cargo.toml")]
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def libraries():
    """The published libraries in the program: name, version, licence, folder."""
    tree = cargo("tree", "--target", TARGET, "-e", "normal,no-proc-macro", "--prefix", "none",
                 "--format", "{p}")
    built = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    metadata = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", TARGET))
    for package in sorted(metadata["packages"], key=lambda it: (it["name"], it["version"])):
        if package["source"] and (package["name"], "v" + package["version"]) in built:
            yield package


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(it for it in folder.iterdir() if re.match(r"(?i)licen[sc]e", it.name))
    if any("MIT" in file.name.upper() for file in files):
        files = [it for it in files if re.search("MIT|BSD|UNICODE", it.name.upper())]
    elif len(files) > 1:
        files = [it for it in files if "APACHE" not in it.name.upper()]
    return [file.read_text(encoding="utf-8").strip("\n") for file in files]


def written():
    found = list(libraries())
    by_name = {package["name"]: package for package in found}
    # One text with the names of all the libraries that have it.
    licences = {}
    for package in found:
        its_texts = texts(package)
        if not its_texts and package["name"] in WITHOUT_A_FILE:
            other = WITHOUT_A_FILE[package["name"]]
            its_texts = texts(by_name[other]) if other else [
                f"MIT License\n\nCopyright (c) the authors of {package['name']}, {package['repository']}\n\n{MIT}"
            ]
        if not its_texts:
            sys.exit(f"{package['name']} {package['version']} has no licence file")
        for text in its_texts:
            same = " ".join(text.split())
            licences.setdefault(same, (text, []))[1].append(package)
    program = f"MIT License\n\nCopyright (c) The Rust Project Contributors\n\n{MIT}"
    c_library = (
        "MIT License\n\nCopyright (c) the wasi-libc contributors\n"
        f"Copyright (c) 2005-2020 Rich Felker, et al. (musl)\n\n{MIT}"
    )
    parts = [HEAD]
    parts.append(section(
        ["excalidraw-rs 1.8.0 (MIT), https://github.com/Venom-a/excalidraw-rs/tree/e523854482ce194644bed618f214ee82a2483775"],
        (HERE / "excalidraw-core" / "LICENSE").read_text(encoding="utf-8"),
    ))
    parts.append(section(["Rust's standard library, https://github.com/rust-lang/rust"], program))
    parts.append(section(["wasi-libc, https://github.com/WebAssembly/wasi-libc"], c_library))
    for text, packages in licences.values():
        names = [
            f"{it['name']} {it['version']} ({it['license']}), "
            f"https://crates.io/crates/{it['name']}/{it['version']}"
            for it in packages
        ]
        parts.append(section(names, text))
    return "\n".join(parts)


def section(names, text):
    lines = "\n".join(line.rstrip() for line in text.replace("\r", "").strip("\n").split("\n"))
    return f"{'=' * 100}\n" + "\n".join(names) + f"\n{'-' * 100}\n\n{lines}\n"


if __name__ == "__main__":
    text = written()
    if sys.argv[1:] == ["--check"]:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != text:
            sys.exit(f"{OUT.name} is old: run third-party.py")
    else:
        OUT.write_text(text, encoding="utf-8")
