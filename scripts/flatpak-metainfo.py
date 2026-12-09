#!/usr/bin/env python3
"""The Flatpak's metainfo, from the Linux package's.

    scripts/flatpak-metainfo.py <linux metainfo> <out>

The Flatpak's manifest runs this to install its copy. The ID is already
the Flatpak's (`com._2ksbox._2ksbox`, the Linux package's too since
2026-12-09); the app's description gets one more paragraph, the Flatpak's alone: the devices it does not ask for and how
to allow them (KVM, the CD/DVD drive, controllers; user, 2026-12-06).
Everything else, the release notes included, is the Linux file's.
"""
import re
import sys

NOTE = (
    "    <p>\n"
    "      To use hardware virtualization, your CD or DVD drive and your\n"
    "      controllers, allow 2ksbox all devices: in Flatseal, or with\n"
    "      <code>flatpak override --user --device=all com._2ksbox._2ksbox</code>.\n"
    "      Until then, hardware virtualization won't be available.\n"
    "    </p>\n"
)

src, out = sys.argv[1:]
text = open(src).read()
# the app's own description: the first, before the releases' own
head, sep, rest = text.partition("  </description>\n")
if not sep:
    sys.exit(f"{src}: no top-level </description>")
open(out, "w").write(head + NOTE + sep + rest)
