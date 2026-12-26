#!/usr/bin/env python3
"""Prints the licences of every library that is inside the program. Usage: licences.py TARGET"""

import pathlib
import re
import shutil
import subprocess
import sys

target = sys.argv[1]
NAMES = ("LICEN", "COPYING", "NOTICE", "UNLICENSE")

tree = ["cargo", "tree", "--locked", "-p", "headwater", "-e", "normal", "--target", target]
lines = subprocess.check_output([*tree, "--prefix", "none", "-f", "{p}|{l}"], text=True)
sources = pathlib.Path.home() / ".cargo/registry/src"

libraries = []
texts = {}  # Many libraries share the same text: each is printed once, under all their names.
for line in sorted({line.replace(" (*)", "") for line in lines.splitlines()}):
    package, licence = line.split("|")
    name, version = package.split()[:2]
    if name.startswith("headwater"):
        continue
    libraries.append(f"{name} {version}: {licence}")
    [folder] = sources.glob(f"*/{name}-{version.removeprefix('v')}")
    for top in folder.iterdir():
        if top.name.upper().startswith(NAMES):
            for file in [top] if top.is_file() else sorted(top.rglob("*.*")):
                texts.setdefault(file.read_text("utf-8").strip(), []).append(name)

[sdl] = sources.glob("*/sdl3-src-*/SDL")
zig = pathlib.Path(shutil.which("zig")).resolve().parent
others = [
    ("SDL 3", "Zlib", sdl / "LICENSE.txt"),
    ("hidapi in SDL", "BSD-3-Clause", sdl / "src/hidapi/LICENSE-bsd.txt"),
    ("yuv2rgb in SDL", "BSD-3-Clause", sdl / "src/video/yuv2rgb/LICENSE"),
    ("PT Sans Caption", "OFL-1.1", pathlib.Path("assets/fonts/PTSansCaption-OFL.txt")),
]
if "windows" in target:
    others += [
        ("mingw-w64 runtime", "ZPL-2.1 and others", zig / "lib/libc/mingw/COPYING"),
        ("compiler-rt of Zig", "MIT", zig / "LICENSE"),
    ]
else:
    others += [
        (f"Wayland protocol {file.stem} in SDL", "MIT", file)
        for file in sorted((sdl / "wayland-protocols").glob("*.xml"))
        if "<copyright>" in file.read_text("utf-8")
    ]
for name, licence, file in others:
    text = file.read_text("utf-8")
    if file.suffix == ".xml":
        text = re.search(r"<copyright>(.*?)</copyright>", text, re.DOTALL)[1]
        text = re.sub(r"^[ \t]+", "", text, flags=re.MULTILINE)
    libraries.append(f"{name}: {licence}")
    texts.setdefault(text.strip(), []).append(name)

# Sources of SDL that come from elsewhere begin with a notice of their own, sometimes after that of SDL.
# All are printed, also those of systems that this program is not for.
for file in sorted((sdl / "src").rglob("*.[ch]")):
    for notice in re.findall(r"/\*(.*?)\*/", file.read_text("utf-8", "replace"), re.DOTALL):
        is_own = "Simple DirectMedia Layer" in notice
        if "Copyright" in notice and re.search("Permission|Redistribution", notice) and not is_own:
            text = re.sub(r"^[ \t]*\*? ?", "", notice, flags=re.MULTILINE).strip()
            texts.setdefault(text, []).append(f"{file.relative_to(sdl)} in SDL")

print("Inside Headwater are these libraries, parts of libraries and this font. Their licences follow.")
print("The standard library of Rust is there too: RUST-LIBRARY.html.\n")
print("\n".join(libraries))
for text, names in texts.items():
    print("\n" + "=" * 80, ", ".join(dict.fromkeys(names)), "=" * 80, text, sep="\n")
