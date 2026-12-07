# Track M5h: the host's own optical drive (`hostcd:`)

`hostcd:/dev/sr0` puts the disc in a real drive on the host into a
second CD drive in the guest, beside the one the shelf fills, so a game runs from its original CD or DVD. The disc can
be swapped in the real drive at any time and the guest sees a disc
change. Opened 2026-11-23 (user: a real USB CD/DVD drive, "I need the
feature of being able to swap cds at any time"). The design is doc 17
§9; this doc keeps scope, test loop, traps and open items.

## Scope and files

- `libdisc/src/drive.rs`: the drive as a disc. TOC to model, READ CD /
  READ(10) through `SG_IO`, the read-ahead window, the pregap search,
  `ready` and `eject`.
- `libdisc/src/lib.rs`: `Source::Drive`, `Disc::drive`, the dispatch in
  `open`, `read_raw`, `classify_into` and `read_sub`.
- `libdisc/src/capi.rs`, `libdisc.h`: `libdisc_drive_ready`,
  `libdisc_drive_eject`; `LIBDISC_API_VERSION` 2.
- `libdisc/qemu/cdimage.c`: the `hostcd` driver and its watch thread.
- `launcher-core/src/host_drive.rs`: the host's drives (Linux:
  `/sys/class/block/sr*`; macOS: IOKit, by model), none in the sandboxed
  App Store build (`available`).
- `bundle::Machine::host_drive` and `host_drive_args`: **a second
  CD-ROM**, apart from the drive the shelf fills (user: "the real drive
  should be a separate drive, apart from the virtual one"). The
  secondary IDE slave (`bus=ide.1,unit=1`) on the era's families, AHCI
  port `ide.3` on Windows 11 (after the drivers disc on `ide.2`); qdev id
  `hostcd` (`control::HOST_CDROM_ID`). No shelf property: only the real
  drive changes its disc.
- `wizard::Form`: the "Real CD/DVD drive" picker on the Storage page
  (None, each drive by model, a drive the machine names that is not
  plugged in now), the machine details' row, `--wizard-edit`'s last
  argument (`/dev/srN|none`).
- `launcher-mitsuami/src/wizard.rs`: the picker.

The first cut put the drive on the shelf like an image; the user wanted
it as its own drive, so the shelf, CDSHELF and the player's Disc menu
never see it.

## Test loop

```sh
scripts/build.sh                                  # libdisc, QEMU, the players
target/release/discx info hostcd:/dev/sr0         # the model from the drive's TOC
target/release/discx scan hostcd:/dev/sr0 0 20000 # read speed and L-EC
```

The Moto Racer CD (`oldstuff/Moto.Racer.1997.DSI.CD`, 1 data and 12
audio tracks) is the reference disc: its `.mds` dump is the oracle.
`discx info` gives the same layout from the drive and the dump (track 2's
index 0 at 86510 included), and data sectors are byte-identical raw and
cooked. Audio differs by the drive's read offset, as it would between
two drives.

## State

- Step 1, libdisc reads a drive: done (Linux).
- Step 2, the QEMU driver with the swap: the disc is seen at boot on XP
  and plays (user, 2026-11-24). The music froze the machine for seconds
  at a time: fixed for CD audio (a read-ahead worker and
  `libdisc_read_raw_nowait`, doc 17 §9), user's retest pending. Win98's
  CD Player lists no audio tracks until a swap (user, 2026-11-24; parked
  by the user, the cause not found: not a late disc, not the model, not
  the audio status).
- Step 2b, data reads off the main loop: done (patch 104, 2026-11-26),
  checked on XP (a whole-disc copy, the main loop never held more than
  3 ms, 2.0 s on the old path); the user's retest with the game
  pending.
- Step 3, the machine setting: done headless (`--wizard-edit`, the QEMU
  arguments of a 98 and a Windows 11 machine, both drives in one QEMU);
  a click test of the picker pending.

- Step 4, from PR #4 (2026-11-26): the drive speed (read-write open,
  SET CD SPEED, the machine's Drive speed), the raw-read probe, the MCN,
  the simulated drive and the `hostcd-sim` check (swaps end to end with
  no drive). Windows' transport is next, ported from that PR's.
- Moto Racer's race music from the drive (2026-11-27): reproduced headless
  on a raw copy of the user's base98-br (`HOSTCD=/dev/sr0 MOTO=none
  MOTO_DIR='\ARQUIV~1\MOTORA~1' CDIMAGE_TRACE=1 tools/w98-moto.sh <name>`,
  `RAW=` a converted copy); fixed by the split audio cache and patch 54's
  data seek. The race PLAY is sent once and track 2 plays to its end
  through 73 SEEKs and 810 data reads.
- Step 5, Windows (2026-11-26): libdisc's `sys` for Windows (SPTI, or
  the CD-ROM IOCTLs without an administrator) and the launcher's drive
  list, ported from PR #4; checked on the PC with a real drive (user,
  2026-12-03).
- Step 6, macOS (2026-12-03, user: "implement it for the community
  build and leave the store version out"): libdisc's `sys` for macOS
  over the CD driver's `DKIOCCDREAD` family on the disc's raw node (no
  root, no SCSITask exclusive access, no unmount; doc 17 §9), drives
  found and named by model through IOKit (`iokit::drives`), `discx
  drives`. On the Air with the GT50N and an HFS data disc: `discx info`
  opens it raw (`Drive { raw: true }`), `discx scan` 0..20000 with no
  L-EC failure and no bad Q CRC. The user's run on the Air works, the
  disc ejecting from the real drive while 2ksbox runs included (user,
  2026-12-03, after the per-command open). In an ad hoc sandboxed app
  with the App Store entitlements it plays a data disc and an audio CD
  (user, 2026-12-03), so the App Store build offers the drive too (user:
  "turn it on in the app store build"); the guest's eject is the
  driver's alone (no `diskutil`, user).

- Age of Mythology Gold disc 1 (SafeDisc 2: `00000001.TMP`,
  `00000000.016` / `.256`) from the live drive (user, 2026-11-30): on XP the
  game ran past SafeDisc to its EULA, the first SafeDisc 2 check seen to
  pass in 2ksbox, then refused "unsupported graphics card" (its own card
  list, no file for our `1234:3d00`; fixed by the guest tools' new
  `GAMEFIX`, which adds one). On Win98 it crashed at start (an illegal
  operation, a jump to 1001.0f): not the disc but QEMU's x87 shadow, where
  a page fault inside a slow block resumed the guest at the TB's last
  instruction (patch 105, the `x87-slow-unwind` check); `x87-fast=off`
  was the A/B that found it. With the patch The Titans reaches its EULA
  headless on `base98-br` (2026-11-30). Its band near the start mixes weak sectors, which read alone
  but fail a 32-sector run after 7 s of retries, and truly bad ones, 7 s
  each on the first drive whatever the retry setting (MODE SELECT page 01
  ignored) or a C2 request: `Drive::read_adaptive` reads one at a time for
  a while after a failed run.
- The Titans (`aomx.exe`, disc 2) on XP passed SafeDisc from the live drive
  and then blue-screened (STOP 0x8E in `win32k.sys`) as its colour pointer
  was set at 1024×768×16. That was the XP display driver: it converted a
  colour pointer with `EngCopyBits` into a 32 bpp bitmap, and on a 16 bpp
  screen win32k's identity translation has no palette (doc 15, "The
  hardware cursor"). With the driver converting the pointer itself, the
  game reaches its main menu headless (2026-11-30).
- The rip tool (2026-11-29, user): `libdisc::rip` (CloneCD, unreadable
  sectors zeroed to fail again, a second pass re-reading sectors whose
  EDC/ECC failed in a run, no retries inside a band), `discx rip`, the drive
  list moved into libdisc (`drive::list`, `capi` a default feature so
  launcher-core links libdisc without its C API), and the desktop app
  `ripper-mitsuami/` (`2ksbox-rip`, published on GitHub, not in the stores,
  an exception to ADR-028). Parked by the user on 2026-11-30: the Moto
  Racer copy rips in 6 min matching its dump, Age of Mythology's band made
  it too slow. Open: the band's cost, the app's checks, publishing.

## Traps

- The first drive returns the *next* frame's Q, and some Q frames with
  bits flipped under a non-matching CRC. Search by the address in the
  frame, never by the LBA asked for; serve synthesized Q.
- A READ CD that crosses from a data track into an audio pregap fails
  whole after ~10 s of retries. Never let the read-ahead leave a track.
- One command moves at most `max_sectors` (120 KiB over USB); more fails
  with EIO and looks like a bad sector. `read_window` splits runs.
- Drive I/O on QEMU's main loop freezes the guest for the whole seek.
  `LIBDISC_DRIVE_SYNC=1` brings the old synchronous reads back as the A/B;
  a probe that asks QMP every 100 ms during the run measures the freeze.
- A CD voice that writes nothing holds back the sound card's own voices
  (QEMU's mixer goes as far as its slowest voice): write silence when the
  drive has not delivered yet.
- The first Q read after a spin-up can fail its CRC; the pregap search
  tries a few frames. A cold open can take more than 10 s; the `hostcd`
  check's SeaBIOS probe waits 30.
- The host's own probes (blkid / udisks reading UDF anchors near the end
  of a mixed-mode disc) show in dmesg as READ(10) "Illegal mode for this
  track" on audio sectors. They are not ours, and harmless.
- Testing seeks makes the drive loud (spin-speed changes); the user
  asked if it was defective. Keep drive-hammering runs short.
- `/dev/sr0` must be readable by the user: logind's `uaccess` ACL gives
  it to the seat's user, otherwise the `optical` group.
- A machine whose saved drive is not connected (an unplugged USB drive)
  failed to start: QEMU cannot open it. A start now leaves it out
  (`player::as_started`, `host_drive::connected`), and with Real drive
  first puts an empty drive in its place, so the shelf's drive keeps its
  letter (user, 2026-12-06); the setting stays for the next start.
  `launcherx --start-args` and the `drive-order` check show it.
- macOS: a drive's node (`/dev/rdiskN`) exists only with a disc in, and
  its number changes with each disc; never store it, name the drive by
  model. Never hold the node open between commands: macOS will not eject
  a disc any process has open, so a held handle made the disc stuck while
  a machine ran (user, 2026-12-03). Check the media's registry entry ID
  per command instead: the next disc can get the same number. On the GT50N raw P-W and the MCN answer EIO, SET CD SPEED is
  accepted and changes nothing measurable, and reads run at half
  Linux's rate (`dd` on the node the same).
- macOS: the driver's eject (`DKIOCEJECT`) answers EBUSY while a volume
  of the disc is mounted, which macOS does with nearly every disc; the
  drive's own button did nothing in the user's run (2026-12-03, cause
  not found).

- Master of Olympus: Zeus (2026-12-02): SecuROM 4 (`.cms_t` / `.cms_d` in
  `Zeus.exe`, nothing on the disc) passes from the live drive on XP. On
  Windows 98 it froze before any window, never touching a drive: SecuROM
  writes to address 0 and single-steps its decryption from the access
  violation's handler, and Windows 9x makes that write fault with a
  segment limit (Win32 DS/ES/SS are expand-down, limit 0xffff), which TCG
  did not check (QEMU patch 106). After that its 9x path checks only the
  first CD drive: with the shelf's drive first it said "No disc
  inserted"; with the real drive the only one it ran the SEEK / READ
  SUB-CHANNEL check XP runs and reached the start screen (headless). Its
  probe of a second drive also sent MODE SELECT(6) and a 2352-byte READ(10),
  which the drive refused before patch 107. Diablo II's freeze on 98 was
  the same SecuROM start. Both play from their original CDs in the real
  drive on Windows 98 (user, 2026-12-02).

## Open

- Why SecuROM's Windows 98 check misses the real drive as the second CD
  drive while XP's finds it there (the user's XP machine runs Zeus with
  the shelf's drive first): perhaps how Windows 98 registered that drive.
  Real drive first (`host_drive_first`, 2026-12-02, the user's choice)
  is the way around it meanwhile.

- macOS: the App Store build's own signature on TestFlight and App Review
  (`docs/build-macos.md` "The real drive in the sandbox"); the guest's
  eject while macOS has the disc mounted (DiskArbitration the
  candidate); the drive's button, which did nothing in the user's run.
- The Flatpak reaches `/dev/sr*` only with `--device=all`, which it does
  not ask for (user, 2026-12-04, after a day of granting it): the user
  grants it (`flatpak override --user --device=all`, Flatseal), and
  `host_drive::list` leaves out a drive with no `/dev` node, so the
  form's note says how (`host_drive::closed_by_sandbox`,
  `Form::host_drive_note`). Not yet tried on a host with a drive.
- A copy-protected original (SafeDisc 1: Crimson Skies) through the
  drive.
- The guest's tray lock is not passed to the real drive.
