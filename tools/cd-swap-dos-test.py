#!/usr/bin/env python3
"""Swap the CD while a DOS guest reads it (FreeDOS, UDVD2, SHSUCDX).

A batch file waits for a key, copies a big file off the CD and names the
disc on COM1, for ever. The launcher's swap (blockdev-change-medium,
forced) lands in the middle of a copy, then the guest sits idle as at an
"insert disc 2" prompt, and at the next key it must read and name the new
disc. The idle time matters: SHSUCDX asks the driver for a media change
only after 7 seconds without an access, and serves its cache before. The
driver reads by PIO here. DOS's "Abort, Retry, Fail?" is answered Fail by
the shell (/F), so a stop here is the drive's. Over a cue sheet, a folder
and an ISO. FreeDOS comes from tools/x87-guest-test.py; the CD driver is
fetched once. Outputs in build/cd-swap-dos/. Env: SWAPS (2 per disc,
about 10 s each).

  tools/cd-swap-dos-test.py [cue|folder|iso ...]
"""
import importlib
import os
import random
import shutil
import subprocess
import sys
import time

import qemuhost
import qmpc

duke = importlib.import_module("duke-guest-test")   # fetches the CD driver

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
QEMU = qemuhost.qemu(ROOT)   # this checkout's build, or $QEMU_BIN
DISCX = qemuhost.rust_bin(ROOT, "discx")
IMAGES = os.path.join(ROOT, "build", "images")
FLOPPY = os.path.join(IMAGES, "144m", "x86BOOT.img")
OUT = os.path.join(ROOT, "build", "cd-swap-dos")
SWAPS = int(os.environ.get("SWAPS", "2"))
IDLE = 7.6                      # SHSUCDX looks for a media change after 7 s
CD = "ide1-cd0"
CONFIG = ("!LASTDRIVE=Z\r\n!BUFFERS=20\r\n!FILES=40\r\nDEVICE=\\HIMEMX.EXE\r\nDEVICE=\\UDVD2.SYS /D:CDROM1\r\n"
          "SHELL=\\FREEDOS\\BIN\\COMMAND.COM \\FREEDOS\\BIN /E:2048 /F /P=\\FDAUTO.BAT\r\n")
BATCH = ("@echo off\r\nSHSUCDX.COM /D:CDROM1,D\r\n:again\r\npause>NUL\r\n"
         "copy /b D:\\BIG.BIN NUL\r\ntype D:\\ID.TXT>COM1\r\necho TICK>COM1\r\ngoto again\r\n")


def sh(*cmd):
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)


def discs():
    """The same two discs as a folder, an ISO and a cue sheet each."""
    made = {"cue": [], "folder": [], "iso": []}
    for name in ("one", "two"):
        d = os.path.join(OUT, name)
        os.makedirs(d)
        with open(os.path.join(d, "ID.TXT"), "w", newline="") as f:
            f.write("DISC-%s\r\n" % name.upper())
        with open(os.path.join(d, "BIG.BIN"), "wb") as f:
            f.write(os.urandom(12 << 20))
        sh(DISCX, "export", d, d + ".iso")
        sh(DISCX, "convert", d + ".iso", d + ".cue")
        made["folder"].append("isodir:" + d)
        made["iso"].append(d + ".iso")
        made["cue"].append(d + ".cue")
    return made


def floppy():
    img = os.path.join(OUT, "boot.img")
    shutil.copyfile(FLOPPY, img)
    for f, text in (("FDCONFIG.SYS", CONFIG), ("FDAUTO.BAT", BATCH)):
        path = os.path.join(OUT, f)
        with open(path, "w", newline="") as h:
            h.write(text)
        sh("mcopy", "-o", "-i", img, path, "::" + f)
    for f in ("HIMEMX.EXE", "UDVD2.SYS", "SHSUCDX.COM"):
        sh("mcopy", "-o", "-i", img, duke.ensure_dos_tool(f), "::" + f)
    return img


def run(name, img, pair):
    log = os.path.join(OUT, name + ".serial")
    addr = qemuhost.addr(OUT, "qmp")
    p = subprocess.Popen([
        QEMU, "-machine", "pc", "-cpu", "pentium3", "-m", "64", "-L", os.path.join(ROOT, "qemu", "pc-bios"),
        "-display", "none", "-net", "none", "-monitor", "none", "-serial", "file:" + log, "-boot", "a",
        "-audiodev", "none,id=snd", "-drive", "file=%s,if=floppy,index=0,format=raw" % img,
        "-drive", "file=%s,if=none,id=cd,media=cdrom" % pair[0],
        "-device", "ide-cd,bus=ide.1,drive=cd,id=%s,audiodev=snd" % CD,
        "-qmp", qemuhost.qemu_opt(addr),
    ], stderr=open(os.path.join(OUT, name + ".log"), "w"))

    def tail(start):
        with open(log, "rb") as f:
            f.seek(start)
            return f.read()

    def wait(marker, start, budget):
        end = time.time() + budget
        while time.time() < end and p.poll() is None:
            if os.path.exists(log) and marker in tail(start):
                return True
            time.sleep(0.05)
        return False

    ok, rng = True, random.Random(1)
    try:
        end = time.time() + 20
        while True:
            try:
                m = qmpc.connect(addr)
                break
            except OSError:         # not listening yet (or the last run's socket file)
                if p.poll() is not None or time.time() > end:
                    raise
                time.sleep(0.05)
        qmpc.cmd(m, "qmp_capabilities")

        def key():
            start = os.path.getsize(log)
            qmpc.cmd(m, "send-key", {"keys": [{"type": "qcode", "data": "spc"}]})
            return start

        end = time.time() + 60
        while b"DISC-ONE" not in tail(0) and time.time() < end:     # booting: knock until it answers
            wait(b"DISC-ONE", key(), 2)
        if b"DISC-ONE" not in tail(0):
            print("  FAIL %s: the guest never read the first disc" % name, flush=True)
            ok = False
        for i in range(1, SWAPS + 1):
            if not ok:
                break
            wait(b"TICK", 0, 5)
            time.sleep(1)                                   # any knock left over is spent
            start = key()
            time.sleep(rng.uniform(0.1, 0.3))
            r = qmpc.cmd(m, "blockdev-change-medium", {"id": CD, "filename": pair[i % 2], "force": True})
            if "error" in r or not wait(b"TICK", start, 10):
                print("  FAIL %s: swap %d: %s; the guest is stuck in the read" % (name, i, r), flush=True)
                ok = False
                break
            time.sleep(IDLE)
            start = key()
            want = (b"DISC-ONE", b"DISC-TWO")[i % 2]
            if not wait(want, start, 5):
                print("  FAIL %s: swap %d: the guest does not read the new disc, it says %r"
                      % (name, i, tail(start)[-80:]), flush=True)
                qmpc.cmd(m, "screendump", {"filename": os.path.join(OUT, name + ".ppm")})
                qmpc.ppm_to_png(os.path.join(OUT, name + ".ppm"), os.path.join(OUT, name + ".png"))
                ok = False
        if ok:
            print("  PASS %s: %d swaps in a read, each new disc read" % (name, SWAPS), flush=True)
    finally:
        if p.poll() is not None:
            print("  FAIL %s: QEMU ended on its own (%s)" % (name, p.returncode), flush=True)
            ok = False
        p.kill()
        p.wait()
    return ok


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(OUT)
    made = discs()
    img, ok = floppy(), True
    for kind in sys.argv[1:] or ("cue", "folder", "iso"):
        ok = run(kind, img, made[kind]) and ok
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
