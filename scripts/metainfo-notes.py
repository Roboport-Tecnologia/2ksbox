#!/usr/bin/env python3
"""The Linux metainfo's release notes, from the manual's.

    scripts/metainfo-notes.py write    put them into the metainfo
    scripts/metainfo-notes.py check    exit 1 if the metainfo's differ

The manual's release notes (manual/src/content/docs/release-notes.mdx) are
the one copy written by hand. Each `## A.B.C` section becomes the
<description> of the metainfo's <release version="A.B.C">, which GNOME
Software, KDE Discover and Flathub show. AppStream takes paragraphs and
lists with <em> and <code> inside, so `**bold**` loses its marks, a
`[link](url)` keeps its text alone, `*text*` is <em>, a `### Heading` is a paragraph of its own. A release the manual
has no section for keeps no description. scripts/release.sh runs `check`.
"""
import html
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
NOTES = ROOT / "manual/src/content/docs/release-notes.mdx"
METAINFO = ROOT / "packaging/linux/com._2ksbox._2ksbox.metainfo.xml"


def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"\[([^\]]+)\]\([^)\s]+\)", r"\1", text)
    text = re.sub(r"\*\*(.+?)\*\*", r"\1", text)
    text = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", text)
    text = re.sub(r"`(.+?)`", r"<code>\1</code>", text)
    return text


def sections():
    """{version: [block, ...]}, each block ("p", text) or ("ul", [items])."""
    out, blocks, version = {}, None, None
    for raw in NOTES.read_text(encoding="utf-8").split("\n"):
        line = raw.rstrip()
        m = re.match(r"^## (\d+\.\d+\.\d+)$", line)
        if m:
            version = m.group(1)
            blocks = out.setdefault(version, [])
            continue
        if blocks is None or not line or line.startswith("---"):
            continue
        if line.startswith("### "):
            blocks.append(("p", line[4:]))
        elif line.startswith("- "):
            if not blocks or blocks[-1][0] != "ul":
                blocks.append(("ul", []))
            blocks[-1][1].append(line[2:])
        elif raw.startswith("  ") and blocks and blocks[-1][0] == "ul":
            blocks[-1][1][-1] += " " + line.strip()
        elif blocks and blocks[-1][0] == "p" and not blocks[-1][1].endswith(":") and raw.startswith(" "):
            blocks[-1] = ("p", blocks[-1][1] + " " + line.strip())
        else:
            blocks.append(("p", line.strip()))
    return out


def description(blocks, indent="      "):
    lines = [f"{indent}<description>"]
    for kind, body in blocks:
        if kind == "p":
            lines.append(f"{indent}  <p>{inline(body)}</p>")
        else:
            lines.append(f"{indent}  <ul>")
            lines += [f"{indent}    <li>{inline(item)}</li>" for item in body]
            lines.append(f"{indent}  </ul>")
    lines.append(f"{indent}</description>")
    return "\n".join(lines)


def rewritten():
    notes = sections()
    text = METAINFO.read_text(encoding="utf-8")

    def release(m):
        version, attrs = m.group(1), m.group(0)[: m.group(0).index(">")].rstrip("/").rstrip()
        if version not in notes:
            return attrs + "/>"
        return f"{attrs}>\n{description(notes[version])}\n    </release>"

    # a <release .../> or a <release ...>...</release>, newest first
    return re.sub(
        r'<release version="([^"]+)"[^>]*?(?:/>|>.*?</release>)',
        release,
        text,
        flags=re.S,
    )


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    new = rewritten()
    if mode == "write":
        # UTF-8 and LF on every host: Windows' defaults are cp1252 and CRLF,
        # which once rewrote every line of the metainfo (1.3.1)
        with open(METAINFO, "w", encoding="utf-8", newline="\n") as f:
            f.write(new)
    elif mode == "check":
        if new != METAINFO.read_text(encoding="utf-8"):
            print(f"{METAINFO.relative_to(ROOT)}: release notes differ from the manual's "
                  "(scripts/metainfo-notes.py write)", file=sys.stderr)
            sys.exit(1)
    else:
        print(__doc__, file=sys.stderr)
        sys.exit(2)


if __name__ == "__main__":
    main()
