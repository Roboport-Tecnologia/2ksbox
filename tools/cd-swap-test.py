#!/usr/bin/env python3
"""Swap the CD while the machine is reading it, as the Disc menu does.

No guest: qtest drives the secondary IDE channel's ATAPI drive (READ(10)
by bus-master DMA, as Windows reads a disc) and QMP swaps the medium
in the middle of the read with the launcher's own commands
(`launcher-core/src/control.rs`: blockdev-change-medium and eject, both
forced). For a cue sheet and a folder (libdisc's model) and a plain ISO
(QEMU's raw driver), many times over:

  1. QEMU answers the swap;
  2. the read that was running ends, with its data or with an error. One
     that never ends leaves the drive BUSY, and the guest hangs on it;
  3. the drive then reads the new disc.

Outputs in build/cd-swap/. Env: ROUNDS (60 per disc; a disc stops at its third hang).

  tools/cd-swap-test.py
"""
import json
import os
import shutil
import struct
import subprocess
import sys
import time

import qemuhost

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
QEMU = qemuhost.qemu(ROOT)   # this checkout's build, or $QEMU_BIN
DISCX = qemuhost.rust_bin(ROOT, "discx")
OUT = os.path.join(ROOT, "build", "cd-swap")
DISCS = os.path.join(ROOT, "build", "test", "disc")
ROUNDS = int(os.environ.get("ROUNDS", "60"))
CD = "ide1-cd0"

IDE = 0x170
BM = 0xC000 + 8                 # the secondary channel's bus master
PRD, BUF = 0x100000, 0x200000   # guest memory: the PRD table, the data
BSY, DRQ, ERR = 0x80, 0x08, 0x01
SECTORS = 960                   # of 2048 bytes: many chunks of the drive's buffer
BUDGET = 1                      # seconds; the whole read takes milliseconds


class Qtest:
    def __init__(self, addr):
        self.s = qemuhost.connect(addr, 20)
        self.f = self.s.makefile("rb")

    def send(self, *cmds):
        self.s.sendall("".join(c + "\n" for c in cmds).encode())

    def reply(self):
        while True:
            line = self.f.readline().decode().split()
            if not line:
                raise SystemExit("qtest: QEMU closed the connection")
            if line[0] == "IRQ":
                continue
            if line[0] != "OK":
                raise SystemExit("qtest: " + " ".join(line))
            return int(line[1], 0) if len(line) > 1 else None

    def do(self, *cmds):
        self.send(*cmds)
        return [self.reply() for _ in cmds][-1]


class Qmp:
    def __init__(self, addr):
        self.f = qemuhost.connect(addr, 20).makefile("rwb", buffering=0)
        json.loads(self.f.readline())
        self.cmd("qmp_capabilities")

    def send(self, name, **args):
        self.f.write((json.dumps({"execute": name, "arguments": args}) + "\n").encode())

    def reply(self):
        while True:
            v = json.loads(self.f.readline())
            if "event" not in v:
                return v

    def cmd(self, name, **args):
        self.send(name, **args)
        return self.reply()


def connect(kind, addr, p):
    end = time.time() + 20
    while True:
        try:
            return kind(addr)
        except OSError:
            if time.time() > end or p.poll() is not None:
                raise SystemExit("QEMU did not come up: see build/cd-swap/qemu.log")
            time.sleep(0.05)


def pci(q, reg, value, size="l"):
    q.do("outl 0xcf8 0x%x" % (0x80000900 | (reg & ~3)), "out%s 0x%x 0x%x" % (size, 0xCFC + (reg & 3), value))


def status(q):
    return q.do("inb 0x%x" % (IDE + 7))


def settled(q, budget=BUDGET):
    end = time.time() + budget
    while True:
        st = status(q)
        if not st & BSY:
            return st
        if time.time() > end:
            return None


def packet(q, cdb, dma, wait=True):
    """The PACKET command and its CDB; the DMA engine is started last."""
    q.do("outb 0x%x 0xa0" % (IDE + 6), "outb 0x%x %d" % (IDE + 1, 1 if dma else 0),
         "outb 0x%x 0xfe" % (IDE + 4), "outb 0x%x 0xff" % (IDE + 5), "outb 0x%x 0xa0" % (IDE + 7))
    cmds = ["outw 0x%x 0x%x" % (IDE, w) for w in struct.unpack("<6H", bytes(cdb).ljust(12, b"\0"))]
    if dma:
        cmds = ["outb 0x%x 0" % BM, "outb 0x%x 6" % (BM + 2), "outl 0x%x 0x%x" % (BM + 4, PRD)] + cmds
        cmds.append("outb 0x%x 9" % BM)
    q.send(*cmds)
    if wait:
        for _ in cmds:
            q.reply()
    return len(cmds)


def read10(lba, n):
    return [0x28, 0, *struct.pack(">I", lba), 0, *struct.pack(">H", n)]


def ready(q):
    """TEST UNIT READY until the medium change has been told."""
    for _ in range(6):
        packet(q, [0], dma=False)
        st = settled(q)
        if st is None:
            return False
        if not st & ERR:
            return True
        # REQUEST SENSE, which takes the unit attention with it
        packet(q, [3, 0, 0, 0, 18], dma=False)
        settled(q)
        q.do(*["inw 0x%x" % IDE] * 9)
    return False


def run(q, m, name, a, b):
    hung = failed = cut = done = 0
    # the control: the same read with nobody touching the disc
    m.cmd("blockdev-change-medium", id=CD, filename=a, force=True)
    ready(q)
    packet(q, read10(16, SECTORS), dma=True)
    st = settled(q)
    if st is None or st & ERR:
        raise SystemExit("%s: the read does not finish even with no swap (status %s)" % (name, st))
    for i in range(ROUNDS):
        if hung == 3:
            break
        done += 1
        r = m.cmd("blockdev-change-medium", id=CD, filename=a, force=True)
        if "error" in r or not ready(q):
            raise SystemExit("%s: the drive is not ready before round %d: %s" % (name, i, r))
        n = packet(q, read10(16, SECTORS), dma=True, wait=False)
        time.sleep(0.0002 * (i % 12))
        if i % 3 == 2:
            m.send("eject", id=CD, force=True)
        else:
            m.send("blockdev-change-medium", id=CD, filename=b, force=True)
        for _ in range(n):
            q.reply()
        r = m.reply()
        if "error" in r:
            failed += 1
            print("    %s round %d: %s" % (name, i, r["error"]["desc"]), flush=True)
        st = settled(q)
        if st is None:
            hung += 1
            # a soft reset is what frees the drive for the next round
            q.do("outb 0x%x 0" % BM, "outb 0x%x 8" % (IDE + 7))
        elif st & ERR:
            cut += 1
        if i % 3 == 2:
            continue
        if not ready(q):
            failed += 1
            continue
        packet(q, read10(16, 1), dma=True)
        st = settled(q)
        if st is None or st & ERR:
            failed += 1
            print("    %s round %d: the new disc does not read" % (name, i), flush=True)
    ok = not hung and not failed
    print("  %s %s: %d swaps in a read; %d ended it with an error, %d left the drive busy, %d failed"
          % ("PASS" if ok else "FAIL", name, done, cut, hung, failed), flush=True)
    return ok


def main():
    if not os.path.exists(QEMU):
        raise SystemExit("%s missing: build QEMU" % QEMU)
    if not os.path.exists(os.path.join(DISCS, "mixed.cue")):
        subprocess.run([DISCX, "selftest", DISCS], check=True, stdout=subprocess.DEVNULL)
    shutil.rmtree(OUT, ignore_errors=True)
    folder = os.path.join(OUT, "folder")
    os.makedirs(folder)
    with open(os.path.join(folder, "BIG.BIN"), "wb") as f:
        f.write(os.urandom(4 << 20))
    iso, iso2 = os.path.join(OUT, "one.iso"), os.path.join(OUT, "two.iso")
    for path in (iso, iso2):
        with open(path, "wb") as f:
            f.write(os.urandom(4 << 20))
    cue = os.path.join(DISCS, "mixed.cue")

    qt, qm = qemuhost.addr(OUT, "qtest"), qemuhost.addr(OUT, "qmp")
    p = subprocess.Popen([
        QEMU, "-machine", "pc,accel=qtest", "-m", "64", "-display", "none", "-net", "none", "-monitor", "none",
        "-L", os.path.join(ROOT, "qemu", "pc-bios"), "-audiodev", "none,id=snd",
        "-drive", "if=none,id=cd,media=cdrom",
        "-device", "ide-cd,bus=ide.1,drive=cd,id=%s,audiodev=snd" % CD,
        "-qtest", qemuhost.qemu_opt(qt), "-qtest-log", "none", "-qmp", qemuhost.qemu_opt(qm),
    ], stderr=open(os.path.join(OUT, "qemu.log"), "w"))
    ok = True
    try:
        q, m = connect(Qtest, qt, p), connect(Qmp, qm, p)
        # PIIX3's IDE function (00:01.1): the bus master's ports, I/O and DMA on
        pci(q, 0x20, 0xC001)
        pci(q, 0x04, 0x0005, "w")
        # both channels decoded (firmware does it): IDETIM's enable bits
        pci(q, 0x40, 0x80008000)
        prds = b""
        for i in range(SECTORS // 32):
            last = 0x80000000 if i == SECTORS // 32 - 1 else 0
            prds += struct.pack("<II", BUF + i * 65536, last)     # a count of 0 is 64 KB
        q.do("write 0x%x 0x%x 0x%s" % (PRD, len(prds), prds.hex()))
        for name, a, b in (("cue", cue, iso), ("folder", "isodir:" + folder, iso2), ("iso", iso, cue)):
            ok = run(q, m, name, a, b) and ok
    except (OSError, ValueError) as e:
        print("  FAIL QEMU stopped answering: %r" % e)
        ok = False
    finally:
        if p.poll() is not None:
            print("  FAIL QEMU ended on its own (%s)" % p.returncode)
            ok = False
        p.kill()
        p.wait()
    with open(os.path.join(OUT, "qemu.log"), errors="replace") as f:
        text = f.read().strip()
    if text:
        print("  qemu.log: " + text[-600:])
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
