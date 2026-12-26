#!/usr/bin/env python3
"""The player's Floppy menu as a guest sees it (doc 07).

FreeDOS boots from one floppy and waits in a batch file while
`launcherx --floppy-menu <bundle> insert` puts others in its drive, as
the menu does. What it proves:

  1. the guest reads the floppy put in, with no reset: the drive's
     disk-change line told DOS to forget the one it had;
  2. what the guest writes lands in that image and not the one before;
  3. a write-protected image goes in, and the one after it is writable
     again (QEMU on its own keeps the last floppy's mode);
  4. a machine starts with a write-protected floppy in its drive.

The four floppies are one FreeDOS disk with a marker file apiece, so the
batch file runs on across the swaps. Under a minute; outputs in
build/floppy-guest/.

  tools/floppy-guest-test.py
"""
import os
import shutil
import stat
import subprocess
import sys
import time

import qemuhost

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
QEMU = qemuhost.qemu(ROOT)   # this checkout's build, or $QEMU_BIN
LAUNCHERX = qemuhost.rust_bin(ROOT, "launcherx")
FLOPPY = os.path.join(ROOT, "build/images/144m/x86BOOT.img")
OUT = os.path.join(ROOT, "build/floppy-guest")
BOOT_BUDGET, SWAP_BUDGET = 60, 20

CONFIG = ("!LASTDRIVE=Z\r\n!BUFFERS=20\r\n!FILES=40\r\n"
          "SHELL=\\FREEDOS\\BIN\\COMMAND.COM \\FREEDOS\\BIN /E:2048 /P=\\FDAUTO.BAT\r\n")
BATCH = ("@echo off\r\n"
         "echo SEEN1>COM1\r\n"
         ":w2\r\nif not exist A:\\DISK2.TXT goto w2\r\n"
         "echo two>A:\\WROTE2.TXT\r\necho SEEN2>COM1\r\n"
         ":w3\r\nif not exist A:\\DISK3.TXT goto w3\r\n"
         "echo SEEN3>COM1\r\n"
         ":w4\r\nif not exist A:\\DISK4.TXT goto w4\r\n"
         "echo four>A:\\WROTE4.TXT\r\necho SEEN4>COM1\r\n")


def sh(*cmd):
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)


def launcherx(env, *args):
    r = subprocess.run([LAUNCHERX, *args], capture_output=True, text=True, encoding="utf-8", env=env)
    if r.returncode != 0:
        raise SystemExit("launcherx %s: %s" % (" ".join(args), r.stderr.strip()))
    return r.stdout.strip()


def build_floppies():
    texts = {"FDCONFIG.SYS": CONFIG, "FDAUTO.BAT": BATCH}
    texts.update({"DISK%d.TXT" % n: "disk %d\r\n" % n for n in range(1, 5)})
    for name, text in texts.items():
        with open(os.path.join(OUT, name), "w", newline="") as f:
            f.write(text)
    images = []
    for n in range(1, 5):
        img = os.path.join(OUT, "disk%d.img" % n)
        shutil.copyfile(FLOPPY, img)
        for name in ("FDCONFIG.SYS", "FDAUTO.BAT", "DISK%d.TXT" % n):
            sh("mcopy", "-o", "-i", img, os.path.join(OUT, name), "::" + name)
        images.append(img)
    os.chmod(images[2], stat.S_IREAD)
    return images


def holds(img, name):
    return subprocess.run(["mdir", "-b", "-i", img, "::" + name], stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL).returncode == 0


def main():
    missing = [t for t in ("mcopy", "mdir") if shutil.which(t) is None]
    if missing:
        raise SystemExit("missing %s (mtools)" % ", ".join(missing))
    for f, hint in ((QEMU, "build QEMU"), (LAUNCHERX, "build launcherx"),
                    (FLOPPY, "run tools/x87-guest-test.py once (fetches the FreeDOS floppy)")):
        if not os.path.exists(f):
            raise SystemExit("%s missing: %s" % (f, hint))
    if os.path.isdir(OUT):
        for f in os.listdir(OUT):      # Windows deletes no read-only file
            if f.endswith(".img"):
                os.chmod(os.path.join(OUT, f), stat.S_IREAD | stat.S_IWRITE)
        shutil.rmtree(OUT)
    os.makedirs(os.path.join(OUT, "library"))
    disks = build_floppies()
    env = dict(os.environ, LAUNCHER_LIBRARY_DIR=os.path.join(OUT, "library"))
    hd = os.path.join(OUT, "disk.qcow2")
    open(hd, "w").close()
    bundle = launcherx(env, "--new", "dos", "Floppy", hd)
    launcherx(env, "--floppy-menu", bundle, "insert", disks[0])
    sock = launcherx(env, "--qmp-socket", bundle)
    os.makedirs(os.path.dirname(sock), exist_ok=True)
    if os.path.exists(sock):
        os.unlink(sock)

    # a machine still starts with the write-protected one in its drive
    for img, want in ((disks[2], True), (disks[0], False)):
        launcherx(env, "--floppy-menu", bundle, "insert", img)
        drive = [a for a in launcherx(env, "--print-args", bundle).split() if "if=floppy" in a]
        if len(drive) != 1 or drive[0].endswith(",readonly=on") != want:
            raise SystemExit("the start arguments for %s: %s" % (img, drive))
    p = subprocess.Popen([QEMU, "-machine", "pc", "-S", "-display", "none", "-monitor", "none",
                          "-L", os.path.join(ROOT, "qemu/pc-bios"),
                          "-drive", "file=%s,if=floppy,index=0,format=raw,readonly=on" % disks[2]],
                         stderr=subprocess.PIPE, text=True)
    try:
        p.wait(timeout=3)              # a drive it cannot open ends it at once
        raise SystemExit("QEMU does not start with a write-protected floppy: " + p.stderr.read().strip())
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()
    print("  PASS a machine starts with a write-protected floppy")

    log = os.path.join(OUT, "serial.log")
    p = subprocess.Popen([
        QEMU, "-machine", "pc", "-cpu", "pentium3", "-m", "64", "-L", os.path.join(ROOT, "qemu/pc-bios"),
        "-display", "none", "-net", "none", "-monitor", "none", "-serial", "file:" + log, "-boot", "a",
        "-drive", "file=%s,if=floppy,index=0,format=raw" % disks[0],
        "-qmp", "unix:%s,server=on,wait=off" % sock,
    ], stderr=open(os.path.join(OUT, "qemu.log"), "w"))

    def seen(marker, budget):
        end = time.time() + budget
        while time.time() < end and p.poll() is None:
            if os.path.exists(log):
                with open(log, "rb") as f:
                    if marker in f.read():
                        return True
            time.sleep(0.1)
        return False

    ok = True
    try:
        for n, img in enumerate(disks, 1):
            if n > 1:
                print("  menu: " + launcherx(env, "--floppy-menu", bundle, "insert", img))
            if not seen(b"SEEN%d" % n, BOOT_BUDGET if n == 1 else SWAP_BUDGET):
                print("  FAIL the guest never saw floppy %d" % n)
                ok = False
                break
            print("  PASS the guest reads floppy %d%s" % (n, " (write-protected)" if n == 3 else ""))
    finally:
        if p.poll() is None:
            p.terminate()
        p.wait()
    if ok:
        for n in (2, 4):
            where = [i for i, img in enumerate(disks, 1) if holds(img, "WROTE%d.TXT" % n)]
            good = where == [n]
            ok &= good
            print("  %s what it wrote on floppy %d is on %s" % ("PASS" if good else "FAIL", n, where))
    print("floppy guest test: " + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
