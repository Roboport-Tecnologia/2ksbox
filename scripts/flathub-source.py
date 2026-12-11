#!/usr/bin/env python3
"""Turn a Flatpak manifest's source of this repository into Flathub's.

    scripts/flathub-source.py <manifest> <url> <tag> <commit>

packaging/flatpak's manifests build this repository from the local
checkout (`path: ../..` with a `# @2KSBOX-COMMIT@` marker that
package-flatpak.sh fills in). Flathub builds it from the public
repository at a release tag, so the one source becomes a git `url`,
`tag` and `commit`, and the file gets a header saying where it comes
from. package-flatpak.sh --flathub runs this on each manifest it writes.
"""
import re
import sys

path, url, tag, commit = sys.argv[1:]
text = open(path).read()
# comment lines between the keys (a note on disable-submodules) are kept
text, n = re.subn(
    r"^( *)- type: git\n\1  path: \.\./\.\.\n((?:\1  #.*\n)*)\1  disable-submodules: true\n\1  # @2KSBOX-COMMIT@\n",
    lambda m: (f"{m[1]}- type: git\n{m[1]}  url: {url}\n{m[1]}  tag: {tag}\n"
               f"{m[1]}  commit: {commit}\n{m[2]}{m[1]}  disable-submodules: true\n"),
    text, flags=re.M)
if n != 1:
    sys.exit(f"{path}: {n} sources of this repository, not 1")
head = (f"# Written by scripts/package-flatpak.sh --flathub {tag} from packaging/flatpak/\n"
        f"# in {url.removesuffix('.git')}: change it there, not here.\n")
open(path, "w").write(head + text)
