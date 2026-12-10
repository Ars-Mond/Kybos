#!/usr/bin/env python3
"""Writes the third-party notices of the Kybos programs as Markdown.

The crates are the normal dependencies that `cargo tree` reports for the package on each target: build-script dependencies and crates behind features that are not enabled are left out, while procedural macros and their dependencies stay, as they generate code in the programs.
For every crate the notices give the licence, copying and notice files of its package at any depth, and the text files next to the fonts it bundles.
A package without a licence file at its root gets the standard MIT text with the authors from its manifest if its licence expression allows MIT; any other package without one stops the script, so that no crate is left without a licence text.
Identical texts are printed once, with the crates and files they come from.

Usage: notices.py --package NAME --output FILE [--fonts FILE] TARGET...
"""

import argparse
import json
import os
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

LICENCE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)", re.IGNORECASE)
FONT_SUFFIXES = {".otf", ".ttc", ".ttf", ".woff", ".woff2"}

# The standard text from the SPDX licence list.
MIT_TEXT = """MIT License

Copyright (c) {holders}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def cargo(*args):
    """Runs cargo and returns its standard output; its messages go to the standard error of the script."""
    return subprocess.run(["cargo", *args], check=True, stdout=subprocess.PIPE, text=True, encoding="utf-8").stdout


def tree(package, target):
    """Returns the (name, version) pairs that cargo builds for `package` on `target`, the package itself included."""
    out = cargo("tree", "--locked", "--package", package, "--target", target, "--edges", "normal", "--prefix", "none", "--format", "{p}")
    crates = set()
    for line in out.splitlines():
        fields = line.split()
        if len(fields) >= 2 and fields[1].startswith("v"):
            crates.add((fields[0], fields[1][1:]))
    return crates


def crate_key(crate):
    """Orders crates by name, then by version with numeric parts compared as numbers."""
    name, version = crate
    return name, [(0, int(part), "") if part.isdigit() else (1, 0, part) for part in re.split(r"[.+-]", version)]


def platform(target):
    """Names the system and the architecture of a target triple."""
    system = "Windows" if "windows" in target else "macOS" if "apple" in target else "Linux" if "linux" in target else target
    arch = target.split("-")[0]
    return system, {"x86_64": "x86-64", "aarch64": "ARM64"}.get(arch, arch)


def platforms(targets, all_targets):
    """Describes the subset `targets` of `all_targets`: "all", or the systems, with the architectures where only some are covered."""
    if targets == all_targets:
        return "all"
    parts = []
    for system in ("Windows", "macOS", "Linux"):
        have = sorted(arch for s, arch in map(platform, targets) if s == system)
        every = sorted(arch for s, arch in map(platform, all_targets) if s == system)
        if have and have == every:
            parts.append(system)
        elif have:
            parts.append(f"{system} {', '.join(have)}")
    return ", ".join(parts)


def licence_ids(expression):
    """Returns the licence identifiers of an SPDX expression, including the old `/` separator."""
    return set(re.findall(r"[A-Za-z0-9.+-]+", expression or "")) - {"AND", "OR", "WITH"}


def read(path):
    """Reads a text file with Unix line ends, no trailing spaces and no blank lines at either end."""
    data = path.read_bytes()
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        text = data.decode("latin-1")
    lines = [line.rstrip() for line in text.replace("\r\n", "\n").replace("\r", "\n").split("\n")]
    while lines and not lines[0]:
        lines.pop(0)
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines)


def licence_files(root, licence_file):
    """Returns the licence, copying and notice files of the package at `root`, and the text files next to its fonts."""
    found = []
    for directory, dirs, files in os.walk(root):
        dirs.sort()
        has_fonts = any(Path(name).suffix.lower() in FONT_SUFFIXES for name in files)
        for name in sorted(files):
            suffix = Path(name).suffix.lower()
            if (LICENCE_FILE.match(name) and suffix != ".rs") or (has_fonts and suffix == ".txt"):
                found.append(Path(directory, name))
    if licence_file:
        path = Path(root, licence_file)
        if path.is_file() and path not in found:
            found.insert(0, path)
    return found


def fence(text):
    """Returns a code fence longer than any run of backticks in `text`."""
    longest = max((len(run) for run in re.findall(r"`+", text)), default=0)
    return "`" * max(3, longest + 1)


def demote(markdown, levels):
    """Moves every heading of `markdown` outside code blocks `levels` levels down."""
    out, block = [], None
    for line in markdown.split("\n"):
        match = re.match(r"(`{3,}|~{3,})", line.lstrip())
        if match and (block is None or match.group(1).startswith(block)):
            block = None if block else match.group(1)
        elif block is None and re.match(r"#{1,6} ", line):
            line = "#" * levels + line
        out.append(line)
    return "\n".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--package", required=True, help="the package whose dependencies are listed")
    parser.add_argument("--output", required=True, type=Path, help="the Markdown file to write")
    parser.add_argument("--fonts", type=Path, help="a Markdown file with the notices of the fonts in the workspace")
    parser.add_argument("targets", nargs="+", help="target triples the programs are built for")
    args = parser.parse_args()

    metadata = json.loads(cargo("metadata", "--format-version", "1", "--locked"))
    packages = {(p["name"], p["version"]): p for p in metadata["packages"]}
    root_package = next(p for p in metadata["packages"] if p["name"] == args.package and p["source"] is None)

    crates = defaultdict(set)
    for target in args.targets:
        for crate in tree(args.package, target):
            crates[crate].add(target)
    unknown = sorted(crate for crate in crates if crate not in packages)
    if unknown:
        sys.exit(f"cargo tree lists crates that cargo metadata does not know: {unknown}")
    crates = {crate: targets for crate, targets in crates.items() if packages[crate]["source"] is not None}
    order = sorted(crates, key=crate_key)

    texts = {}  # licence text -> its number
    files_of = defaultdict(dict)  # text number -> crate label -> the files of that crate with this text
    standard_for = defaultdict(list)  # text number -> crates that get it as the standard MIT text
    crate_texts = {}
    font_crates = []
    missing = []
    for crate in order:
        package = packages[crate]
        root = Path(package["manifest_path"]).parent
        label = f"{crate[0]} {crate[1]}"
        numbers = []

        def add(text):
            number = texts.setdefault(text, len(texts) + 1)
            if number not in numbers:
                numbers.append(number)
            return number

        files = licence_files(root, package.get("license_file"))
        if not any(path.parent == root for path in files):
            if "MIT" not in licence_ids(package.get("license")):
                missing.append(f"{label} ({package.get('license')})")
                continue
            holders = ", ".join(package.get("authors") or []) or f"the {crate[0]} authors"
            standard_for[add(MIT_TEXT.format(holders=holders))].append(label)
        for path in files:
            files_of[add(read(path))].setdefault(label, []).append(path.relative_to(root).as_posix())
        crate_texts[crate] = numbers
        fonts = sorted(path.relative_to(root).as_posix() for path in root.rglob("*") if path.suffix.lower() in FONT_SUFFIXES)
        if fonts:
            font_crates.append((label, fonts, numbers))
    if missing:
        sys.exit("No licence file and no MIT licence in these packages; add their texts to the notices script:\n  " + "\n  ".join(missing))

    all_targets = set(args.targets)
    # Plain numbers rather than Markdown links, as the file is mostly read as text: in an editor and in the About section of the programs.
    ref = str
    out = [
        "# Third-party notices",
        "",
        f"Kybos {root_package['version']} is licensed under {root_package['license']}. "
        "Its programs contain fonts and Rust crates by other authors, which are distributed under their own licences. "
        "This file gives their copyright notices and licence texts; the numbers in the tables point to the texts at the end.",
        "",
        "## Fonts",
        "",
    ]
    if args.fonts:
        out += [
            "### Kybos typefaces",
            "",
            f"The typefaces of the Kybos interface, with the notice from `{args.fonts.as_posix()}` in the Kybos sources:",
            "",
            demote(read(args.fonts), 3),
            "",
        ]
    if font_crates:
        out += ["### Typefaces in crates", ""]
        for label, fonts, numbers in font_crates:
            out += [f"The crate {label} bundles {', '.join(f'`{name}`' for name in fonts)}. Licence texts: {', '.join(map(ref, numbers))}.", ""]
    out += [
        "## Rust crates",
        "",
        f"The {len(crates)} crates that Cargo compiles for the programs on {', '.join(args.targets)}, "
        "procedural macros and their dependencies included, as they generate parts of the code. "
        "The licence is the SPDX expression from the crate's manifest, and the texts are those its package contains.",
        "",
        "| Crate | Version | Licence | Platforms | Texts |",
        "| --- | --- | --- | --- | --- |",
    ]
    for crate in order:
        licence = (packages[crate].get("license") or "see the texts").replace("|", "\\|")
        out.append(f"| {crate[0]} | {crate[1]} | {licence} | {platforms(crates[crate], all_targets)} | {', '.join(map(ref, crate_texts[crate]))} |")
    out += ["", "## Licence texts", ""]
    for text, number in sorted(texts.items(), key=lambda item: item[1]):
        out += [f"### Text {number}", ""]
        if files_of[number]:
            out += ["From " + "; ".join(f"{label} ({', '.join(paths)})" for label, paths in files_of[number].items()) + ".", ""]
        if len(standard_for[number]) == 1:
            out += [f"The standard MIT text with the authors from the manifest of {standard_for[number][0]}, whose package contains no licence file.", ""]
        elif standard_for[number]:
            out += [f"The standard MIT text with the authors from the manifests of {', '.join(standard_for[number])}, whose packages contain no licence file.", ""]
        out += [fence(text) + "text", text, fence(text), ""]
    with open(args.output, "w", encoding="utf-8", newline="\n") as file:
        file.write("\n".join(out))
    print(f"{args.output}: {len(crates)} crates, {len(texts)} distinct texts")


if __name__ == "__main__":
    main()
