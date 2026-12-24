#!/usr/bin/env python3
"""The performance overlay (player-core/src/perf.rs, doc 03) on a guest
whose load is known: a boot sector that redraws a 320x200 screen
(640x400 to the player, double scanned) flat out for eight seconds, then
halts for good.

  drawing   the overlay counts screen updates at the refresh tick's rate
            and the virtual CPU's thread is busy
  halted    no updates, and the CPU idle
  picture   a window shot with the overlay in it (PLAYER_PERF_SHOT): its
            text, and the guest's flat colour beside it

usage: tools/perf-overlay-test.py <player> <qemu/pc-bios> <out-dir>
"""

import os
import re
import struct
import subprocess
import sys
import time
import zlib

BOOT = bytes.fromhex(
    "31c0 8ed8"        # ds = 0
    "b81300 cd10"      # mode 13h
    "b800a0 8ec0"      # es = a000
    "fc fb"            # cld; sti
    "bb9200 031e6c04"  # bx = the BIOS tick eight seconds from now
    # loop:
    "45 89e8 88c4"     # the next colour
    "31ff b9007d f3ab" # the whole screen
    "3b1e6c04 7fee"    # until then
    "f4 ebfd"          # hlt, for good
)


def png_rgb(path):
    """Width, height and rows of an 8-bit RGB PNG."""
    data = open(path, "rb").read()
    at, idat = 8, b""
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + n]
        if kind == b"IHDR":
            w, h, depth, colour = struct.unpack(">IIBB", body[:10])
            assert (depth, colour) == (8, 2), "not an RGB PNG"
        elif kind == b"IDAT":
            idat += body
        at += n + 12
    raw, rows, prev = zlib.decompress(idat), [], bytearray(w * 3)
    for y in range(h):
        f = raw[y * (w * 3 + 1)]
        row = bytearray(raw[y * (w * 3 + 1) + 1:(y + 1) * (w * 3 + 1)])
        for i in range(w * 3):
            a = row[i - 3] if i >= 3 else 0
            b, c = prev[i], prev[i - 3] if i >= 3 else 0
            if f == 1:
                row[i] = (row[i] + a) & 255
            elif f == 2:
                row[i] = (row[i] + b) & 255
            elif f == 3:
                row[i] = (row[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                near = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))
                row[i] = (row[i] + near[2]) & 255
        rows.append(row)
        prev = row
    return w, h, rows


def main():
    player, bios, out = sys.argv[1:4]
    os.makedirs(out, exist_ok=True)
    for f in os.listdir(out):
        if f.endswith(".png"):
            os.remove(os.path.join(out, f))
    floppy = os.path.join(out, "boot.img")
    with open(floppy, "wb") as f:
        f.write((BOOT.ljust(510, b"\0") + b"\x55\xaa").ljust(1474560, b"\0"))
    env = dict(os.environ, PLAYER_PERF="1", PLAYER_PERF_SHOT="1", PLAYER_SHOT_WINDOW="1",
               PLAYER_SHOT_EVERY="150", PLAYER_SHOT_DIR=out)
    log_path = os.path.join(out, "player.log")
    with open(log_path, "wb") as log:
        run = subprocess.Popen(
            [player, "--", "-L", bios, "-M", "pc", "-accel", "tcg", "-cpu", "pentium3", "-m", "32",
             "-rtc", "base=2001-01-01T00:10:00", "-net", "none",
             "-drive", f"file={floppy},if=floppy,format=raw,snapshot=on", "-boot", "a"],
            env=env, stdout=log, stderr=subprocess.STDOUT)
        try:
            time.sleep(18)
            early = run.poll()
        finally:
            run.kill()
            run.wait()
    text = open(log_path, encoding="utf-8", errors="replace").read()
    lines = [dict(re.findall(r"(\w+)=(\S+)", l)) for l in text.splitlines() if l.startswith("[perf]")]
    for l in lines:
        print(" ", " ".join(f"{k}={v}" for k, v in l.items()))
    if early is not None:
        print(f"the player exited by itself ({early})")
        return 1
    bad = []
    drawing = [l for l in lines if l["size"] == "640x400" and int(l["fps"]) >= 25]
    if len(drawing) < 5:
        bad.append(f"{len(drawing)} seconds at 25 updates or more, of the 8 the guest drew")
    # (the BIOS's own first screen may come as one pushed whole)
    if any(l["source"] != "Screen" for l in lines if l["size"] == "640x400"):
        bad.append("a refresh tick's changes were called frames")
    last = lines[-1] if lines else {}
    if not lines or last["fps"] != "0":
        bad.append("the halted guest still counts updates")
    if sys.platform != "darwin":  # no thread of a virtual CPU's to ask for there
        busy = sorted(float(l["cpu"]) for l in drawing if l["cpu"] != "-")
        if not busy or busy[len(busy) // 2] < 70:
            bad.append(f"the CPU of a guest that never waits reads {busy}")
        if last.get("cpu", "-") == "-" or float(last["cpu"]) > 25:
            bad.append(f"the halted guest's CPU reads {last.get('cpu')}")
    shots = sorted(f for f in os.listdir(out) if f.endswith(".png"))
    if not shots:
        bad.append("no window shot")
    else:
        w, h, rows = png_rgb(os.path.join(out, shots[-1]))
        text_px = sum(rows[y][x * 3:x * 3 + 3] == b"\xff\xff\xff" for y in range(h // 3) for x in range(w // 2))
        right = {bytes(rows[y][x * 3:x * 3 + 3]) for y in range(h // 2, h, 7) for x in range(w * 3 // 4, w, 7)}
        print(f"  {shots[-1]}: {w}x{h}, {text_px} text pixels, {len(right)} colour(s) beside the overlay")
        if text_px < 300:
            bad.append("no overlay in the shot")
        if len(right) != 1:
            bad.append("the picture beside the overlay is not the guest's flat colour")
    for b in bad:
        print("FAIL", b)
    return 1 if bad else 0


sys.exit(main())
