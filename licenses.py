#!/usr/bin/env python3
"""Writes the license of the app and those of everything other people made that is built into it, for dist.sh to put beside it:
    python3 licenses.py <target> [<target> …] > Licenses.txt
Only what ends up in the program counts, not what merely helped to build it."""
import collections, json, os, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
# the app's own license lies beside the README. Where the public repository is put together, it waits among the files for it
OWN = next(p for p in (os.path.join(HERE, "LICENSE"), os.path.join(HERE, "..", "LICENSE"), os.path.join(HERE, "github", "public", "LICENSE")) if os.path.exists(p))
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def built_in(target):
    """The packages that are linked into the app on one kind of computer."""
    run = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    m = json.loads(subprocess.run(run, cwd=HERE, check=True, stdout=subprocess.PIPE).stdout)
    needs = {n["id"]: [d["pkg"] for d in n["deps"] if any(k["kind"] is None for k in d["dep_kinds"])] for n in m["resolve"]["nodes"]}
    root, seen, todo = m["resolve"]["root"], set(), [m["resolve"]["root"]]
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += needs[i]
    return [p for p in m["packages"] if p["id"] in seen and p["id"] != root]


def texts(package):
    """The license files a package brings along."""
    top = os.path.dirname(package["manifest_path"])
    for folder, inside, files in os.walk(top):
        inside[:] = sorted(d for d in inside if d not in ("target", "tests", "examples", ".git"))
        for f in sorted(files):
            if f.lower().startswith(("licen", "copying", "copyright", "notice", "unlicense", "ofl")) and not f.endswith((".rs", ".py", ".tmpl")):
                with open(os.path.join(folder, f), encoding="utf-8", errors="replace") as t:
                    yield t.read().strip()


def main(targets):
    packages = sorted({p["id"]: p for t in targets for p in built_in(t)}.values(), key=lambda p: (p["name"], p["version"]))
    with open(OWN, encoding="utf-8") as f:
        own = f.read().rstrip()
    out = [
        "Vamp Live is free software. You may use it, change it and pass it on under the GNU General Public License, version 3 or",
        "any later version. It comes without any warranty. The license follows the list below, and the source is at",
        "https://github.com/armm29393/vamp-live",
        "",
        "It is built with the work of many people. These are the parts, and the licenses they come under.",
        "",
    ]
    said, names = {}, collections.defaultdict(list)
    for p in packages:
        name = f"{p['name']} {p['version']}"
        out.append(f"{name}  ({p['license'] or 'see below'})  {p['repository'] or 'https://crates.io/crates/' + p['name']}")
        found = list(texts(p))
        if not found and "MIT" in (p["license"] or ""):
            who = ", ".join(a.split(" <")[0] for a in p["authors"]) or f"the authors of {p['name']}"
            found = [f"Copyright (c) {who}\n\n{MIT}"]
        for t in found:
            # the same words with other line breaks are the same license
            key = " ".join(t.split())
            said.setdefault(key, t)
            if name not in names[key]:
                names[key].append(name)
    if any("MPL-2.0" in (p["license"] or "") for p in packages):
        out += ["", "The parts under MPL-2.0 are used unchanged. Their source is at the addresses above, and the license at https://mozilla.org/MPL/2.0/."]
    for whose, t in [("Vamp Live", own)] + [(", ".join(names[key]), t) for key, t in said.items()]:
        out += ["", "=" * 100, whose, "=" * 100, "", t]
    print("\n".join(out))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]) if len(sys.argv) > 1 else __doc__)
