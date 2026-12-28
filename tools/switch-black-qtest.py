#!/usr/bin/env python3
"""d3dpt-vga's mode switch shown black (doc 15 "Mode switches do not
flash"), with no guest.

  tools/switch-black-qtest.py [qemu-system-i386]

QEMU runs under qtest (`-accel qtest`): this script is the display driver.
It fills a 1024x768 desktop and what lies behind it with one colour, sets
800x600 as the XP miniport does (ENABLE 0, the first page zeroed, ENABLE
1), and looks at screendumps:

  1. the new mode is black at first whatever is drawn on it, then shows it
  2. a flip to the page behind, never drawn, is black, not the old
     desktop's bytes at the new pitch
  3. a second switch inside the black never shows the VGA core
  4. the same mode set again (a DOS box closed) is shown at once and
     loses nothing in VRAM
  5. switch-black=0 (the A/B) shows the stale page: the tool can see one
  6. irq=on (the WDDM driver, whose surfaces outlive a mode set) is left
     alone

and, with a Voodoo 2 beside the adapter (doc 21 "Black when it lets go"),
its VGA_PASS bit written as Glide does:

  7. the monitor given back is black, then the desktop
  8. taken again inside the black (a game closing and opening Glide for its
     next screen), it stays black past the first hold's end
  9. a reset gives it back at once
 10. release-black=0 (the A/B) shows the desktop at once

Environment: OUT (default build/test/switch-black), QEMU (or the argument).
Exit 0 when every check passes.
"""
import base64, os, shutil, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import qmpc  # noqa: E402
import qemuhost  # noqa: E402  (Unix sockets, or loopback TCP on Windows)

QEMU = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.environ.get(
    "QEMU", os.path.join(ROOT, "build/qemu/qemu-system-i386")))
OUT = os.path.abspath(os.environ.get("OUT", os.path.join(ROOT, "build/test/switch-black")))

VRAM, REGS, DEVFN = 0xE0000000, 0xF0000000, 2 << 3
ENABLE, WIDTH, HEIGHT, BPP, PITCH, OFFSET, HZ = 0x40, 0x44, 0x48, 0x4C, 0x50, 0x54, 0x58
OLD, NEW = 0x3366CC, 0x22AA44           # the old desktop, the new mode's picture
BLACK_S = 0.75                          # the property's default
VBAR, VDEVFN, FBIINIT0 = 0xD0000000, 5 << 3, 0x210      # the Voodoo 2
RELEASE_S = 1.5                         # its release-black default

failures = []


def check(ok, what):
    print("%s  %s" % ("PASS" if ok else "FAIL", what), flush=True)
    if not ok:
        failures.append(what)


class Box:
    def __init__(self, name, props, voodoo=None):
        d = os.path.join(OUT, name)
        os.makedirs(d)
        self.ppm = os.path.join(d, "shot.ppm")
        qt, qmp = qemuhost.addr(d, "t"), qemuhost.addr(d, "q")
        self.log = open(os.path.join(d, "qemu.log"), "w")
        self.p = subprocess.Popen(
            [QEMU, "-accel", "qtest", "-machine", "pc", "-m", "32", "-nodefaults", "-vga", "none",
             "-L", os.path.join(ROOT, "qemu/pc-bios"),
             "-device", "d3dpt-vga,addr=0x02,vgamem_mb=128" + props, "-display", "none",
             *(["-device", "voodoo2,addr=0x05" + voodoo] if voodoo is not None else []),
             "-qtest", qemuhost.qemu_opt(qt), "-qtest-log", os.devnull,
             "-qmp", qemuhost.qemu_opt(qmp)],
            stdout=self.log, stderr=subprocess.STDOUT)
        for _ in range(200):
            try:
                self.s = qemuhost.connect(qt)
                break
            except OSError:
                time.sleep(0.05)
        self.f = self.s.makefile("rwb", buffering=0)
        self.q = qmpc.connect(qmp)
        qmpc.cmd(self.q, "qmp_capabilities")
        for reg, val in ((0x10, VRAM), (0x14, REGS), (0x04, 0x03)):
            self.cmd("outl 0xcf8 0x%x" % (0x80000000 | DEVFN << 8 | reg))
            self.cmd("outl 0xcfc 0x%x" % val)
        if voodoo is not None:
            self.voodoo_pci()

    def voodoo_pci(self):
        """the card's BAR, and initEnable's register-write bit"""
        for reg, val in ((0x10, VBAR), (0x04, 0x02), (0x40, 0x5001)):
            self.cmd("outl 0xcf8 0x%x" % (0x80000000 | VDEVFN << 8 | reg))
            self.cmd("outl 0xcfc 0x%x" % val)

    def voodoo(self, on):
        self.cmd("writel 0x%x 0x%x" % (VBAR + FBIINIT0, on))

    def cmd(self, line):
        self.f.write((line + "\n").encode())
        while True:
            r = self.f.readline().decode()
            if not r:
                raise RuntimeError("QEMU is gone (%s)" % self.log.name)
            if r.startswith("IRQ"):
                continue
            assert r.startswith("OK"), (line, r)
            return r[2:].strip()

    def reg(self, off, val):
        self.cmd("writel 0x%x 0x%x" % (REGS + off, val))

    def fill(self, off, size, colour):
        row = base64.b64encode(colour.to_bytes(4, "little") * (65536 // 4)).decode()
        for at in range(off, off + size, 65536):
            n = min(65536, off + size - at)
            if n < 65536:
                row = base64.b64encode(colour.to_bytes(4, "little") * (n // 4)).decode()
            self.cmd("b64write 0x%x 0x%x %s" % (VRAM + at, n, row))

    def pixel(self, off):
        return int(self.cmd("readl 0x%x" % (VRAM + off)), 16) & 0xFFFFFF

    def mode(self, w, h, zero=True):
        """the XP miniport's set_mode"""
        self.reg(ENABLE, 0)
        if zero:
            self.cmd("memset 0x%x 0x%x 0x0" % (VRAM, w * h * 4))
        for r, v in ((WIDTH, w), (HEIGHT, h), (BPP, 32), (PITCH, w * 4), (OFFSET, 0), (HZ, 60)):
            self.reg(r, v)
        self.reg(ENABLE, 1)

    def shot(self):
        """(width, height, the set of colours on the screen)"""
        r = qmpc.cmd(self.q, "screendump", {"filename": self.ppm})
        assert "error" not in r, r
        _, dim, _, px = open(self.ppm, "rb").read().split(b"\n", 3)
        w, h = map(int, dim.split())
        return w, h, {int.from_bytes(px[i:i + 3], "big") for i in range(0, len(px) - 2, 3 * 97)}

    def desktop(self):
        """a 1024x768 desktop, and the same bytes in the pages behind it"""
        self.mode(1024, 768)
        self.fill(0, 1024 * 768 * 4 * 2, OLD)
        time.sleep(BLACK_S + 0.15)

    def close(self):
        qmpc.cmd(self.q, "quit")
        self.p.wait(20)
        self.log.close()


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(OUT)
    page = 800 * 600 * 4

    b = Box("xp", "")
    b.desktop()
    check(b.shot() == (1024, 768, {OLD}), "the desktop shows once its mode has settled")
    b.mode(800, 600)
    b.fill(0, page, NEW)
    check(b.shot() == (800, 600, {0}), "a new mode is black at first, whatever is drawn on it")
    time.sleep(BLACK_S + 0.15)
    check(b.shot() == (800, 600, {NEW}), "and then shows its picture")
    b.reg(OFFSET, page)
    check(b.shot() == (800, 600, {0}), "a flip to a page never drawn is black")
    b.reg(OFFSET, 0)

    b.mode(800, 600, zero=False)
    check(b.shot() == (800, 600, {NEW}) and b.pixel(0) == NEW, "the same mode set again shows at once")
    b.fill(page, 4096, OLD)
    b.mode(800, 600, zero=False)
    check(b.pixel(page) == OLD, "and loses nothing in VRAM")

    b.mode(1024, 768)
    b.shot()
    b.reg(ENABLE, 0)
    check(b.shot() == (1024, 768, {0}), "a switch inside the black does not show the VGA core")
    b.close()

    b = Box("ab", ",switch-black=0")
    b.desktop()
    b.mode(800, 600)
    b.reg(OFFSET, page)
    check(b.shot() == (800, 600, {OLD}), "switch-black=0 shows the stale page (the A/B)")
    b.close()

    b = Box("wddm", ",irq=on")
    b.desktop()
    b.mode(800, 600)
    b.fill(0, page, NEW)
    check(b.shot() == (800, 600, {NEW}) and b.pixel(page) == OLD, "irq=on: shown at once, VRAM kept")
    b.close()

    desk = (1024, 768, {OLD})
    b = Box("voodoo", "", "")
    b.desktop()
    b.shot()
    b.voodoo(1)
    b.voodoo(0)
    check(b.shot() == (1024, 768, {0}), "the Voodoo 2 lets the monitor go: black at first")
    time.sleep(RELEASE_S + 0.3)
    check(b.shot() == desk, "and then the desktop")
    b.voodoo(1)
    b.voodoo(0)
    time.sleep(RELEASE_S / 2)
    b.voodoo(1)
    time.sleep(RELEASE_S / 2 + 0.3)
    check(b.shot() == (1024, 768, {0}), "taken again inside the black, the desktop never shows")
    b.voodoo(0)
    time.sleep(RELEASE_S + 0.3)
    check(b.shot() == desk, "and it comes back once the card lets go for good")
    b.voodoo(1)
    b.voodoo(0)
    b.shot()
    qmpc.cmd(b.q, "system_reset")
    time.sleep(0.4)
    # what the adapter shows then is its own (with no CPU, still the old
    # picture, as with no Voodoo 2): only not the hold's black
    check(b.shot()[2] != {0}, "a reset gives the monitor back at once")
    b.close()

    b = Box("voodoo-ab", "", ",release-black=0")
    b.desktop()
    b.shot()
    b.voodoo(1)
    b.voodoo(0)
    check(b.shot() == desk, "release-black=0 shows the desktop at once (the A/B)")
    b.close()

    print("%d failed" % len(failures) if failures else "all passed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
