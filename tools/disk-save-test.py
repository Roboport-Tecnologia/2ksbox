#!/usr/bin/env python3
"""What a guest wrote outlives a player that never shut QEMU down.

A boot sector writes one sector of a new qcow2 disk and never flushes, as
DOS never does. The player runs it twice:

  1. with the periodic save off, killed: the control. The image then has
     lost the sector (qcow2's tables were only in memory);
  2. as it ships, its QEMU hung on the way out (QEMU_EMBED_HANG_CLOSE):
     the player gives up after 15 s, says so, writes its threads' stacks
     with QEMU's among them, and the sector is in the image.

It shows the player's window. Outputs in build/disk-save/.

  tools/disk-save-test.py
"""
import json
import os
import shutil
import subprocess
import sys
import time

import qemuhost

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLAYER = os.path.join(ROOT, "player-mitsuami/target/release/player-mitsuami" +
                      (".exe" if qemuhost.WINDOWS else ""))
QEMU_IMG = qemuhost.qemu(ROOT, "qemu-img")
OUT = os.path.join(ROOT, "build/disk-save")
SAVE_S = 5                       # disk_save_start's period
SECTOR = b"\x5a" * 512

BOOT = """
        org 0x7c00
        xor ax, ax
        mov ds, ax
        mov es, ax
        mov ss, ax
        mov sp, 0x7c00
        mov di, 0x8000
        mov al, 0x5a
        mov cx, 512
        rep stosb
        mov ax, 0x0301          ; one sector, to the first hard disk's first
        mov cx, 0x0001
        mov dx, 0x0080
        mov bx, 0x8000
        int 0x13
        mov al, 'W'
        jnc said
        mov al, 'F'
said:   mov dx, 0x3f8
        out dx, al
idle:   sti
        hlt
        jmp idle
        times 510-($-$$) db 0
        dw 0xaa55
"""


def start(name, env):
    disk, log, err = (os.path.join(OUT, name + e) for e in (".qcow2", ".serial", ".log"))
    subprocess.run([QEMU_IMG, "create", "-q", "-f", "qcow2", disk, "64M"], check=True)
    addr = qemuhost.addr(OUT, name)
    p = subprocess.Popen([
        PLAYER, "--", "-machine", "pc", "-accel", "tcg", "-cpu", "pentium3", "-m", "16",
        "-L", os.path.join(ROOT, "qemu/pc-bios"), "-net", "none", "-boot", "a",
        "-drive", "file=%s,if=ide,index=0,media=disk,format=qcow2" % disk,
        "-drive", "file=%s,if=floppy,index=0,format=raw" % os.path.join(OUT, "boot.img"),
        "-serial", "file:" + log, "-qmp", qemuhost.qemu_opt(addr),
    ], env=dict(os.environ, **env), stdout=subprocess.DEVNULL, stderr=open(err, "w"))
    end = time.time() + 30
    said = b""
    while not said and time.time() < end and p.poll() is None:
        time.sleep(0.1)
        if os.path.exists(log):
            said = open(log, "rb").read()
    if said != b"W":
        p.kill()
        raise SystemExit("%s: the guest did not write its sector (%r), see %s" % (name, said, err))
    return p, disk, err, addr


def first_sector(disk):
    raw = disk + ".raw"
    subprocess.run([QEMU_IMG, "convert", "-O", "raw", disk, raw], check=True)
    with open(raw, "rb") as f:
        return f.read(512)


def main():
    for f in (PLAYER, QEMU_IMG):
        if not os.path.exists(f):
            raise SystemExit("%s not built" % f)
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(OUT)
    asm, boot = os.path.join(OUT, "boot.asm"), os.path.join(OUT, "boot.img")
    with open(asm, "w") as f:
        f.write(BOOT)
    subprocess.run(["nasm", "-f", "bin", "-o", boot, asm], check=True)
    with open(boot, "ab") as f:
        f.truncate(1474560)
    if qemuhost.WINDOWS:         # libqemu-embed's folder
        os.environ["PATH"] = os.path.dirname(QEMU_IMG) + os.pathsep + os.environ["PATH"]
    failures = []

    def check(ok, what):
        print("  %s %s" % ("PASS" if ok else "FAIL", what))
        if not ok:
            failures.append(what)

    p, disk, _, _ = start("control", {"QEMU_EMBED_SAVE_MS": "0"})
    time.sleep(SAVE_S + 2)
    p.kill()
    p.wait()
    check(first_sector(disk) != SECTOR, "without the save, a killed player loses the write (the control)")

    p, disk, err, addr = start("hang", {"QEMU_EMBED_HANG_CLOSE": "1"})
    time.sleep(SAVE_S + 2)
    s = qemuhost.connect(addr)
    s.sendall((json.dumps({"execute": "qmp_capabilities"}) + "\n" + json.dumps({"execute": "quit"}) + "\n").encode())
    try:
        code = p.wait(timeout=40)
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()
        code = None
    s.close()
    log = open(err, encoding="utf-8", errors="replace").read()
    check(code == 1, "a QEMU that hangs on its way out ends the player (exit %s)" % code)
    check("did not shut down" in log, "and it says so")
    stacks = log.split("[stacks] thread ")[1:]
    # by name where the build's symbols are found, else by library
    hung = [t for t in stacks if "embed_hang_for_test" in t or "qemu_embed_destroy" in t]
    hung = hung or [t for t in stacks if not qemuhost.WINDOWS and "libqemu-embed" in t]
    check(bool(hung), "with %d threads' stacks, the hung one's among them" % len(stacks))
    if hung:
        print("    " + "\n    ".join(hung[0].splitlines()[:6]))
    check(first_sector(disk) == SECTOR, "and what the guest wrote is in the image")
    print("disk save test: " + ("FAIL" if failures else "PASS"))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
