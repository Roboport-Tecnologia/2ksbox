#!/usr/bin/env bash
# XP's clock under a 1 kHz multimedia timer, against its performance
# counter and DirectSound's play cursor (QEMU patch 102), headless.
#
#   tools/xp-clock-test.sh <image.qcow2> <guest-tools.iso>
#
# Boots a qcow2 overlay of the image (never the image itself) with an AC'97
# on QEMU's `none` audio backend, the guest-tools ISO and a FAT scratch
# disk carrying RUN.BAT, through tools/xp-driver-test.sh's `cmd` mode.
# RUN.BAT runs TESTS\DSCLOCK.EXE for 20 s with timeBeginPeriod(1), what
# every game calls, and its log comes back on the scratch disk. The batch
# and the disc are found by searching the drive letters: an image with
# more drives than the reference one has them elsewhere.
#
# PASS: timeGetTime ran at 97 % of QueryPerformanceCounter or more, and
# the play cursor within 97-103 % of it. Before patch 102, on a Windows
# host, XP's halaacpi (an APIC HAL, so patch 65 does not apply) counted
# 69 % under TCG and 73 % under WHPX: two PIT ticks falling due in one
# millisecond-rounded main-loop wakeup reached the local APIC as one
# interrupt. That is a game's picture falling behind its music (3DMark
# 2001's demo) and its animation stuttering. A Mac host did the same
# (75.7 % on the Air under TCG) until patch 103.
#
# Env: OUT=dir (default build/xp-clock), SECS=20, ACCEL_ARGS="-accel whpx"
# (xp-driver-test.sh's accelerator otherwise: KVM where /dev/kvm is, else
# TCG), QEMU_HIRES_WAIT=0 (the A/B: patch 102 off on Windows, 103 on a Mac). Needs
# mtools and python3; exit 77 (a skip) without them.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"; cd "$ROOT"
. "$ROOT/tools/guestwait.sh"
IMG="${1:?image.qcow2}"; ISO="${2:?guest-tools.iso}"
for t in mcopy mformat python3; do command -v $t >/dev/null || { echo "needs $t"; exit 77; }; done
OUT="${OUT:-$ROOT/build/xp-clock}"; rm -rf "$OUT"; mkdir -p "$OUT"
QIMG="$GW_QDIR/qemu-img"; [ -x "$QIMG" ] || QIMG="$GW_QDIR/qemu-img.exe"
"$QIMG" create -q -f qcow2 -b "$(gw_path "$IMG")" -F qcow2 "$(gw_path "$OUT/overlay.qcow2")"

# the scratch disk, made here (xp-driver-test.sh keeps one it finds in OUT):
# one FAT32 partition at 1 MiB, by hand so no sfdisk or mkfs.fat is needed
SCRATCH="$OUT/scratch.img"
dd if=/dev/null of="$SCRATCH" bs=1 seek=$((64 * 1048576)) 2>/dev/null
python3 - "$(gw_path "$SCRATCH")" <<'MBR'
import struct, sys
start, total = 2048, 64 * 2048
mbr = bytearray(512)
mbr[0x1be:0x1be + 16] = struct.pack('<B3sB3sII', 0x00, b'\xfe\xff\xff', 0x0c, b'\xfe\xff\xff', start, total - start)
mbr[510:512] = b'\x55\xaa'
with open(sys.argv[1], 'r+b') as f:
    f.write(bytes(mbr))
MBR
mformat -i "$SCRATCH@@1048576" -F -H 2048 -T $((64 * 2048 - 2048)) ::
# the log to the batch's own drive; DSCLOCK from whichever drive is the disc
printf '%s\r\n' 'set BOXLOG=%~d0\' \
  "for %%d in (D E F G H I J K L) do if exist %%d:\\TESTS\\DSCLOCK.EXE start /w %%d:\\TESTS\\DSCLOCK.EXE ${SECS:-20} 44100 1" \
  'echo DSDONE > COM1' > "$OUT/RUN.BAT"
mcopy -o -i "$SCRATCH@@1048576" "$OUT/RUN.BAT" ::/RUN.BAT

OUT="$OUT" DRIVER_ISO="$ISO" UNTIL=DSDONE CMD_WAIT=$(( ${SECS:-20} + 120 )) \
  QEMU_EXTRA="-audiodev none,id=snd0 -device AC97,audiodev=snd0 ${ACCEL_ARGS:-}" \
  bash tools/xp-driver-test.sh "$OUT/overlay.qcow2" cmd \
  'for %d in (D E F G H I J K L) do @if exist %d:\RUN.BAT %d:\RUN.BAT' > "$OUT/run.log" 2>&1 || true

rm -f "$OUT/DSCLOCK.LOG"
mcopy -n -i "$SCRATCH@@1048576" ::/DSCLOCK.LOG "$OUT/DSCLOCK.LOG" 2>/dev/null || {
  echo "no DSCLOCK.LOG on the scratch disk: see $OUT/run.log and $OUT/cmd-end.png"; exit 1; }
tr -d '\r' < "$OUT/DSCLOCK.LOG"
python3 - "$(gw_path "$OUT/DSCLOCK.LOG")" <<'PY'
import re, sys
t = open(sys.argv[1], encoding='latin-1').read()
tg = re.search(r'timeGetTime ([\d.]+) %', t)
rate = re.search(r'RESULT .* rate ([\d.]+) %', t)
if not tg or not rate:
    print("FAIL: DSCLOCK gave no result")
    sys.exit(1)
tg, rate = float(tg.group(1)), float(rate.group(1))
ok = tg >= 97.0 and 97.0 <= rate <= 103.0
print("%s: timeGetTime at %.1f %% of the performance counter (97 or more), "
      "the play cursor at %.1f %% (97-103)" % ("PASS" if ok else "FAIL", tg, rate))
sys.exit(0 if ok else 1)
PY
