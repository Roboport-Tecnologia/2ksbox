#!/usr/bin/env python3
"""ovl-check.py: OVLTEST's screendumps against the colours it showed
(tools/xp-driver-test.sh overlay, d3dpt/d3dpt_ovl.h).

  ovl-check.py <dir> [-key]

<dir> holds overlay-1.png.ppm .. overlay-4.png.ppm, the dumps taken while
OVLTEST showed its 320x240 overlay of four bars (red, green, blue, white)
at (64,64) 1:1, the same stretched 2x, a flip chain's front (the bars) and
the chain after its Flip (grey). The overlay is mixed at scan-out, so a
screendump of the console is the only place its pixels exist. Each bar's
centre must hold the bar's colour (BT.601, limited range, within 40 per
channel). With -key (OVLTEST -key) the first two were shown through a
destination colour key painted over the left half of the 1:1 rectangle
(x 64..223, y 64..303): there the bars must show and to its right they
must not. Prints a line per dump and PASS or FAIL last.
"""
import os
import sys

TOL = 40
BARS = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)]
GREY = (128, 128, 128)


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    fields, pos = [], 0
    while len(fields) < 4:
        while data[pos:pos + 1].isspace():
            pos += 1
        if data[pos:pos + 1] == b"#":
            while data[pos:pos + 1] not in (b"\n", b""):
                pos += 1
            continue
        start = pos
        while not data[pos:pos + 1].isspace():
            pos += 1
        fields.append(data[start:pos])
    if fields[0] != b"P6":
        raise ValueError("%s: not a binary PPM" % path)
    w, h = int(fields[1]), int(fields[2])
    return w, h, data[pos + 1:]


def pixel(img, x, y):
    w, h, px = img
    i = (y * w + x) * 3
    return tuple(px[i:i + 3])


def near(a, b):
    return all(abs(p - q) <= TOL for p, q in zip(a, b))


def check(path, scale, want, label):
    if not os.path.exists(path):
        print("%s: no dump (%s)" % (label, path))
        return False
    img = read_ppm(path)
    ok = True
    got = []
    for i in range(4):
        x = 64 + (40 + 80 * i) * scale
        y = 64 + 120 * scale
        if x >= img[0] or y >= img[1]:
            print("%s: the screen (%dx%d) is too small" % (label, img[0], img[1]))
            return False
        p = pixel(img, x, y)
        w = want[i] if isinstance(want, list) else want
        got.append("%02x%02x%02x" % p)
        ok &= near(p, w)
    print("%s: %s  %s" % (label, " ".join(got), "ok" if ok else "WRONG"))
    return ok


def keyed(path, points, label):
    """points: (x, y, colour, inside): inside the key the colour, outside not"""
    if not os.path.exists(path):
        print("%s: no dump (%s)" % (label, path))
        return False
    img = read_ppm(path)
    ok = True
    got = []
    for x, y, c, inside in points:
        p = pixel(img, x, y)
        got.append("%02x%02x%02x" % p)
        ok &= near(p, c) == inside
    print("%s: %s  %s" % (label, " ".join(got), "ok" if ok else "WRONG"))
    return ok


def main():
    d = sys.argv[1]
    ok = True
    if "-key" in sys.argv[2:]:
        # 1:1: bars 0 and 1 in the key, 2 and 3 outside it; 2x: x 104 and
        # 184 both sample bar 0 (source x 20, 60), x 264 is outside the key
        ok &= keyed(os.path.join(d, "overlay-1.png.ppm"),
                    [(104, 184, BARS[0], True), (184, 184, BARS[1], True),
                     (264, 184, BARS[2], False), (344, 184, BARS[3], False)], "1:1 through the key")
        ok &= keyed(os.path.join(d, "overlay-2.png.ppm"),
                    [(104, 200, BARS[0], True), (184, 200, BARS[0], True),
                     (264, 200, BARS[0], False), (264, 200, BARS[1], False)], "2x through the key")
    else:
        ok &= check(os.path.join(d, "overlay-1.png.ppm"), 1, BARS, "1:1 bars")
        ok &= check(os.path.join(d, "overlay-2.png.ppm"), 2, BARS, "stretched 2x")
    ok &= check(os.path.join(d, "overlay-3.png.ppm"), 1, BARS, "flip chain front")
    ok &= check(os.path.join(d, "overlay-4.png.ppm"), 1, GREY, "after Flip (grey)")
    print("overlay: PASS" if ok else "overlay: FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
