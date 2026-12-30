# Testing

The catalogue of test tools: the policy, the regression suite
(`scripts/test.sh`), how a guest run is driven, and every tool by area
with what it proves and how to run it. The design each tool guards is in
its design doc; the build that produces what the tools run is in
`docs/development.md`.

## Policy

- **Integration and end-to-end only, no unit tests.** A test exercises a
  real boundary (decoder + executor on a real batch, a guest program
  under TCG, a frame diffed against a golden BMP), never a function in
  isolation. No `#[cfg(test)]` modules, no per-function cases.
- When something starts working, add or extend a tool here and wire it
  into `scripts/test.sh`.
- **Run `scripts/test.sh all` before every commit that touches QEMU, the
  embed library, the D3D device, the display driver or the guest tools.**
- **Local only, by decision.** The suite needs the guest images and a
  GPU. CI (`.github/workflows/ci.yml`, manual trigger) will never run
  it; don't propose wiring it in.
- A control must fail only the check under test. A control built by hand
  uses the ISO's flags (msvcrt, `-march=pentium3`); a UCRT build never
  loads on XP and fails as `guest-run`.

## The suite: `scripts/test.sh`

```sh
scripts/test.sh            # host stage (~30 s): everything without a guest
scripts/test.sh guest      # the DOS batteries, the XP guest, then Win98 on the driver
scripts/test.sh all        # both (~2 min, ~7 min with the Win98 checks)
scripts/test.sh capi mitsuami         # only these checks, from every stage
scripts/test.sh guest 'guest-G9*'     # only these, from the guest stage (shell patterns)
```

Single-check mode takes the names the summary prints. A check not asked
for runs nothing (the XP boot runs only when one of its results is
asked for), but the stage's builds before a check still run, and a check
that reads another's output uses what the last run left (the guest
frames compare against the host stage's native ones) or SKIPs saying so.
A name that matches no check in the stage is a FAIL, so a typo cannot
pass for green. It is for iterating on one failure; the rule below
(`all` before a commit) is unchanged.

It expects `build/qemu`, `build/dxvk` and `build/d3dpt/libd3dpt_exec.*`
(`scripts/build.sh`) and compiles only the small tools in `tools/`.
Output goes to `build/test/`, one log per check, with a PASS / FAIL /
SKIP verdict each; a check that cannot run on this host (no x86, no
display, no image, no FreeDOS floppy yet) is a SKIP. A failed guest run
leaves the previous run's logs in `build/test/`, so read timestamps. A
change to anything a guest sees (a drive's behaviour, a device register)
needs `all`: a patch that broke `atapi-guest` once went unnoticed for
days behind a green `host`.

Environment: `WINXP_IMG` (`~/vms/winxp.qcow2`; on Windows `WINXP_MACHINE`,
below), `GUEST_ISO` (newest `guest-tools/out/guest-tools-3dfx-*.iso`),
`D3D_GOLDEN_BUDGET` (1200), `WIN98_PAD_MACHINE` (`claude98`),
`WIN98_DX9_MACHINE` (`base98-br`, on a Mac `base98-us`: the launcher machine the Win98 checks
copy), `MACHINES_DIR` (where those two machines are looked up; the
launcher's default machines folder unset, e.g. `D:/vms` for a library
moved there), `WIN7_ISO` (the `win7-aero` check's install disc; unset, it
skips), `WIN11_FRAMES_MACHINE` (the library's `win11`) and `W11_PASSWORD`
(`win11-frames`), `HOSTCD` / `HOSTCD_REF` (`hostcd`), `GAME_INSTALLER`
(`installer`), `D3DPT_WINE` (`exec-wine`'s Wine; the suite's Wine prefix
is `build/wine-prefix` unless `D3DPT_WINEPREFIX` says otherwise).

Writing a check for a Mac: never start a program through `env(1)`.
`/usr/bin/env` is protected by System Integrity Protection, so it strips
the `DYLD_LIBRARY_PATH` the suite sets for the Vulkan loader (a DXVK
program then fails with `vkGetInstanceProcAddr not found`), and it cannot
run `timeout`, which on a Mac without coreutils is a shell function of
the suite's. Export in a subshell, or prefix the assignments, instead.
A check that reads a file its program writes deletes the old one first,
or a crash passes on the last run's file (`d3dgame9-nat` did, until
2026-10-04).

`run_check` calls a check in the suite's own shell, so a check that
exports anything is a subshell function (`name() ( ... )`): an exported
`XDG_RUNTIME_DIR` or executor library otherwise reaches every check after
it (`exec_wine_check`, `mitsuami_check`).

### On Windows

Everything Windows is done natively on Windows (user decision,
2026-10-02): the suite runs in MSYS2's MINGW64 shell on what
`scripts/build-windows.sh` built, with no Linux box involved. From
PowerShell, `scripts\win.ps1` opens that shell for each command
(`docs/build-windows.md`, "Building on Windows"):

```powershell
scripts\win.ps1 build                     # qemu-msvc rust mitsuami exec wddm edk2 virtio guest, as usual
scripts\win.ps1 test                      # scripts/test.sh all; or name checks: test d3dpt-dp2 whpx-i386
```

`win.ps1 test` runs a copy of the script (`build/test-run.sh`), so
editing `scripts/test.sh` during a run does not break it. In a MINGW64
shell, `scripts/test.sh all` is the same run.

The suite tests what the package ships (user, 2026-10-09): the QEMU
built against MSVC's runtime (`build/win/qemu-msvc`, `docs/build-windows.md`
"QEMU under MSVC") for the host checks and the guest tools
(`tools/guestwait.sh`, `tools/qemuhost.py`), and `player-mitsuami` where
a check runs the player; the mingw QEMU and winit player it could take
instead (`WIN_QEMU_CC=mingw`) were removed on 2026-10-11. On
2026-10-09 the MSVC run passed 65 checks with `sharing` failing on a
harness bug (its QMP piped into `-qmp stdio`, which Windows' QEMU reads
wrongly; it goes through `tools/qmp-pipe.py` now and passes).

Beyond `--msys2-deps`, the guest stage wants `mingw-w64-x86_64-mtools`
(the scratch disks; MSYS2 has no dosfstools, and `mformat` builds them),
the icon check `mingw-w64-x86_64-imagemagick`, and the Win98 checks the
display driver, so Open Watcom in its default place
(`~/.local/opt/open-watcom`, `docs/build-windows.md`). The XP image is a
launcher machine's disk, `%APPDATA%\2ksbox\data\machines\basexp-br` by
default (`WINXP_MACHINE` names another, `WINXP_IMG` a file); like every
user image it is only read, through an overlay. The Win98 checks run
on their own raw copy of the Win98 machine's disk (`build/test/w98.raw`);
a machine set up on Cirrus has no d3dpt driver, so the first run installs
it into that copy (`tools/win98-driver-test.sh install`, ~10 min) and
the copy keeps it (`FRESH=1` makes a new copy).

What differs from Linux, so a failure there reads right:

- **Paths.** The script's own layer at its top names this platform's
  build (`build/win/qemu-msvc`, `player-mitsuami/target/release`,
  `target/x86_64-pc-windows-msvc` for the tools, the executor
  and `dxvk_d3d9.dll` in `build/win/d3dpt`). `build/test` is spelled
  `C:/...`, which bash and the native programs both read, because MSYS2
  rewrites a `/c/...` argument for a native program but never an
  environment variable's value. On stdout `launcherx` writes paths the
  Windows way, so the checks call it through a wrapper
  (`build/test-bin/launcherx`) that turns its backslashes into `/`.
- **QMP.** Python on Windows has no AF_UNIX, so QEMU listens on a free
  loopback port (`tools/qemuhost.py`, `guestwait.sh`'s `gw_qmp_addr`).
  QEMU there also cannot take a monitor from a pipe: a `-qmp stdio` /
  `-monitor stdio` check goes through `tools/qmp-pipe.py` (`$QSYS_PIPE`),
  which forwards the lines over that port as they arrive. It starts QEMU
  by its absolute path: a shell with `NoDefaultCurrentDirectoryInExePath`
  set (PowerShell's, for one) makes CreateProcess find no relative one.
- **Inodes.** Windows' `stat` reports none, so the drive matches the disc
  in its tray to a shelf entry by spelling (patch 52), and the ATAPI
  battery passes its boot disc under the shelf's own spelling there.
- **Line endings.** A file a native program parses (the shelf file) is
  written with `\n`; Python on Windows writes `\r\n` by default.
- **mtools and drive letters.** mtools reads `C:/...` as its own DOS
  drive C: ("Drive 'C:' not supported"), so on Windows `guestwait.sh`
  defines an `mcopy` that hands it every host-side path relative to the
  working folder; the image (`-i`) and the `::/` paths are left alone.
  MSYS2's own programs (`xorriso`, `bsdtar`) take no `C:/...` either and
  get `cygpath -u` paths (`up` in test.sh).
- **No KVM.** Every guest runs under TCG (WHPX only in the diskless
  `whpx-i386` check), so the guest stage is slower,
  and the Win98 winetest run (up to an hour per test file, six in all) is
  most of it.
- **The native Direct3D oracle** is the scene's own source built as an
  x64 program with DXVK's `d3d9.dll` beside it. It opens a window for the
  length of the run. `d3dpt-dp2-system` runs the executor's host test on
  Windows' own `d3d9.dll` as well (`D3DPT_D3D9=system`), since a host
  below the Vulkan floor runs there.
- SKIPs that stay: `accel-choices` (bwrap), `embed-3d` (Linux's GL path),
  `package` (the zip is rolled and checked by `scripts/package-windows.sh`,
  not by this check), `atapi-read-error` (an LD_PRELOAD), `mode-sweep` and the
  `pad-guest` checks (they want a display test.sh does not set up here yet),
  `player-mitsuami` (sway), `exec-wine`. `tpm-qtest` runs on the MSVC
  QEMU there (`build/win/qemu-msvc/qemu-system-i386.exe`): only it has the
  TPM (patch 88).

### On a Mac

The XP checks, `win98-dx9` and `win98-winetest` run on macOS too, under
TCG. `tools/guestwait.sh` gives every tool the Vulkan loader, KosmicKrisp
and the executor, which SIP would strip from the environment on the way.
The machines are looked up in the launcher's data dir, or in the folder
`library.txt` there names when the user moved the library. The native
reference scenes are built with `-ffp-contract=off`: clang fuses
multiply-adds on Arm, and `guest-G9=native` then differed from the
guest's x86 frame by one level in 100 pixels. SKIPs that stay:
`win98-cursors` (sway) and `pad-guest-xp` / `pad-guest-98`.

### Host-stage checks

| Check | What it proves |
|---|---|
| `x87-fast` | patch 05's x87 fast path equals the real x87 (`tools/x87-fast-test.c`; x86 hosts only) |
| `libdisc` | `discx selftest`: synthetic cue/bin, CCD, ISO; reads, EDC/ECC, Q synthesis, MMC responders (doc 17) |
| `cdimage` | the `cdimage` block driver (patch 50) through QEMU's block layer |
| `hostcd-sim` | the whole host-drive path on a simulated drive (`hostcd:sim:<image>`, no drive needed): the TOC, sectors and subchannel the drive commands bring back equal the selftest image's, the pregap after the data track is found, the unreadable sector fails through the drive; SeaBIOS finds the model; and QEMU's watch: the image renamed away opens the guest's tray with no medium, renamed back closes it on the disc |
| `hostcd` | the disc in a host drive (`hostcd:`, M5h): libdisc's model from the drive's TOC, SeaBIOS's ATAPI probe finding it through the raw node; with `HOSTCD_REF=<dump>` the same layout and raw data sectors as the dump. Runs only with a disc in a drive (`HOSTCD=/dev/srN`, on macOS the drive's model; else the first of `discx drives` that has one) |
| `cueaudio` | a cue sheet's audio tracks as FLAC, OGG and MP3 files (libdisc `audio.rs`, made with ffmpeg, skipped without it or without its `libvorbis` encoder, as on the Air): each track reads the same bytes in order and in a scrambled order (`discx audio --shuffled`), exactly as long as the PCM it was made from, FLAC the very samples and a mono file on both channels; `BINARY` and `WAVE` typed `.ogg`s are read by content; GOG's own cue form (CRLF, `.ogg` typed `MP3`, only `INDEX 0` per track) opens; a FLAC cut short (its header claiming the whole length) reads silence past the cut; a 22050 Hz file is refused naming 44100 |
| `dirdisc` | a folder served as `isodir:` reads back identical through xorriso/bsdtar, qemu-img and SeaBIOS's ATAPI probe (M5g) |
| `dirshelf`, `shelforder`, `drive` | a folder on the disc shelf and on the boot drive; the shelf is one list in one order; the shelf's one drive: Insert and Eject set the boot disc, and on a running machine (a paused QEMU here) also swap the tray, which the card reads back through `query-block`, a folder disc included; the player's Disc menu (`--disc-menu`): the drive's disc checked, a boot disc off the shelf listed first, and a disc picked there on the shelf and in the running tray |
| `floppy` | the Floppy menu, the player's and the launcher's (`launcherx --floppy-menu`): none on Windows 11; on a stopped machine the bundle's floppy; on a running one (a paused QEMU started with an empty drive) a write-protected image, a swap, the same image again and Eject, each read back from the drive and written to the bundle; a 5.25-inch image in a 3.5-inch drive and a missing file refused, the floppy kept |
| `installer` | a game's installer unpacked onto the shelf (`launcherx --unpack-installer`, `installer.rs`): a file that is no installer is refused and leaves no folder or shelf entry; with `GAME_INSTALLER=<a GOG setup_*.exe>` (none can be in the repo) the game's files land in a folder on the shelf, every Galaxy file checked against GOG's MD5, and the folder opens as a disc (`discx info isodir:`); the player's Insert Game Installer… (`--disc-menu … installer`) leaves the game's disc, its CD or its folder, the one checked in a machine's drive |
| `accel-choices` | the acceleration picker offers hardware acceleration only where the host has it (`launcherx --kvm`), checked on this host and under `bwrap` with a `/dev` that has no `/dev/kvm`; a machine already set to it keeps the entry (doc 07) |
| `cpus` | the processor count (`launcherx --wizard-edit`'s last field, `--print-args`): a new XP machine has no `-smp`; on KVM it gets the count, capped at the host's, in the bundle and the details; emulated it has none and the bundle keeps the count; Windows 98 never gets one and shows no row; Windows 11 never goes below two (doc 07) |
| `nvidia-id` | `-global d3dpt-vga.nvidia-id=on` (a machine's extra QEMU arguments; doc 15): `info pci` on a stopped `qemu-system-i386` shows the adapter as `10de:3d00`, and as `1234:3d00` without it |
| `machine-details` | what the machine window shows of a chosen machine (`launcherx --machine-details`): the family and state under its name, a group per page of the form with the form's labels (System, Storage, then the form's order), a disk by its file name, no Direct3D row on a machine without our adapter (doc 07) |
| `clone` | the wizard writes its disk relative to `machine.toml`, and the bundle copied to another folder boots the disk beside it; **Clone** gives a machine with its own disk copy and snapshots, the original untouched; refused while the machine runs (doc 07); "same hard disk" boots the original's disk, copies none of it, warns, and goes ahead while the machine runs |
| `snapshot-tree` | the snapshot window's tree over a real qcow2 (doc 07): take, restore, take again gives siblings, not a line; a delete moves the branch up; a snapshot deleted or taken by hand is dropped from the record or shown at the top level; the clone carries the tree |
| `shader-defaults` | the first-run shader offer without a toolkit, and the library's default profile: the first download marks CRT Aperture, a machine on "(default)" resolves to it and follows it when moved, a named profile does not, a second run of the starters never moves it, clearing it and a deleted profile both mean no default; the player's Shader menu (`--shader-menu`): the picker's rows with the machine's checked, a row chosen saved and resolved to its preset, and Off (`shader_off`), which plays no shader and reads Off in the machine's details |
| `mitsuami` | the launcher's real window, driven through its probes (`LAUNCHER_SCREEN`, `LAUNCHER_SHOT`; on a private Broadway display on Linux, for a moment on the desktop on a Mac or Windows): the machine window draws, `create:xp:Probe box` submits a fresh form and the machine lands in the library, `invalid:xp` saves one with no name and its Name field is marked invalid, `play:` starts a machine whose disc image is missing and the launcher tells it with QEMU's reason (`stopped: Couldn't start … | Could not open …`; on Linux that player runs on a private headless sway through a `LAUNCHER_PLAYER_BIN` wrapper, since it can't draw on Broadway, and the step is skipped without sway), `firstrun:no` asks with the shared model's headline and writes the marker, `profiles:download` presses the profile list's Download presets against a local server (`LAUNCHER_SHADERS_URL`, the three starter presets as a tarball), from a scope disposed at once as the button's own is, and its row must show the download, then the three starter profiles with CRT Aperture the default, About and the Licences window draw (needs a built `launcher-mitsuami`; Linux also `gtk4-broadwayd`); a new launcher asks for the machines folder before the shader offer with one answer, Choose Folder… (on a Mac, a sandboxed start keeps the scripted pick), and a folder dialog cancelled keeps no folder and the window draws without one; on Windows, a start after one that died in WinUI draws on the Win32 controls, and `MITSUAMI_BACKEND=winui` tries WinUI again and clears the mark |
| `host-check` | `launcherx --host-check`: no Vulkan reported unavailable, software Vulkan warned not refused, loader and floor always named (ADR-013/018) |
| `optimizations` | the form's emulation switches land on `-cpu` / `-accel tcg` and our QEMU accepts all fifteen flipped (patch 106's `expand-down-limits` among them); an untouched machine emits nothing; `pinned-regs` never reaches the command line |
| `drive-order` | a machine with a real drive and `host_drive_first`: the real drive the secondary channel's master and the shelf's drive the slave, the default order without it, and the machine details saying which is first (`launcherx --print-args`, `--machine-details`; no real drive needed); and as a start runs it with the drive not connected (`--start-args`, `player::as_started`): left out as the slave, an empty drive in its place as the master so the shelf's drive keeps its letter |
| `pointer` | "Seamless mouse": Windows gets `-usb -device usb-tablet`, DOS neither; toggling removes/restores both |
| `voodoo2` | the form's Voodoo 2 switch (doc 21) |
| `extra-args` | "Extra QEMU arguments": quoting round-trips, an open quote is refused, a `-global` reaches `info qtree` |
| `pad` | the gamepad on every family; `tools/hid-descriptor-check.py` on the shipped descriptor and two mutated copies that must fail |
| `family-other` | the Other family: `-vga std`, RTL8139 at `0x03`, ES1370 at `0x04`, no tablet |
| `hpet` | Win98 is `hpet=off` (no `hpet` in `info qtree`), XP still has one; both on a versioned `pc-i440fx-` board, and a bundle with no `board` gets 9.2's |
| `display-adapter` | each family's adapter choices and default; a foreign adapter refused; our adapter replaced, not added beside; its video memory (512 MB on XP alone, no 256, gone with the adapter); Windows 11 on ours has it alone (x64 and Arm), on our EDK2 (the one firmware that draws on it) |
| `d3d9` | the Direct3D picker: a new machine writes nothing (`auto`); `dxvk`/`system` reach only `d3dpt-vga`, whose `info qtree` shows the property |
| `libsynth` | `synthx selftest`: AdLib detection, a 440 Hz FM note, the shipped bank through the MPU-401 path, running status, the PC speaker's tone, sample and data bit from a guest held up for up to 9 ms, and a host that always asks it for too much; `--roms` adds the CM-32L (doc 20 §7) |
| `sharing` | Windows 11's clipboard and shared folder (M23) through `launcherx`: a new machine has the `qemu-vdagent` channel and no share, and one screen (`virtio-vga`; no standard VGA, ramfb or `virtio-gpu-pci`); a folder is the player's `--share <dir>` only with the network on; `noclipboard none` takes both away, in the bundle too; and our QEMU of the machine's architecture takes the channel's devices on a bare board, and the shared folder's `guestfwd=tcp:10.0.2.4:445-unix:<socket>` (QEMU patch 79; on Windows libslirp's `03-windows-unix-guestfwd`) |
| `smb` | `tools/smb-host-test.sh`: libsmb's `smbserve` against the host's own SMB client (macOS `mount_smbfs`, else Samba's `smbclient`) on localhost, at 2.1 and at 3.1.1 with signing required: read, a 3 MB write and read-back, rename, delete, mkdir / rmdir, and the server's log with the login and no signature it could not verify (M23, doc 24); with macOS's client a lease granted and broken when the host changes the file, whose next read is the new contents; skipped with no client or no `target/release/smbserve` |
| `music` | the sound-card and music pickers and the PC speaker's switch into a real QEMU; the monitor writes the ports and the note must be in QEMU's own `wav` |
| `companions-env` | the bank the player names (`LIBSYNTH_SF2`, `companions.rs`) reaches QEMU's own `getenv()`: the real player, run from a folder with no `soundfonts/` and nothing in the environment, takes a General MIDI machine to the BIOS and quits. On Windows `set_var` never reached QEMU's C runtime (doc 11, "The C runtime boundary"). Needs the player and a display |
| `perf-overlay` | `tools/perf-overlay-test.py`: the performance overlay (doc 03) in the real player on a boot sector that redraws flat out for eight seconds, then halts: its updates and CPU figures while it draws and after, that a refresh tick's changes are never called frames, and the overlay in a window shot |
| `sb-mixer` | the SB16's FM, master and SB Pro FM volumes at −12 dB come out 12 dB down (patch 61) |
| `sb16-irq` | a DSP reset over auto-init DMA raises no IRQ 5 edge; each silence block exactly one (patch 25) |
| `bios-date` | F000:FFF5 as a guest reads it is ≥ 12/01/99, Win98's `ACPICheckDate` (doc 06) |
| `machine-map` | `info mtree` of a PC machine: the `mesapt` pass-through region is there, and no Glide one (the qemu-3dfx port builds no `hw/3dfx`, ADR-020) and no SysBus `d3dpt` one (M16 step 7) |
| `whpx-i386` | Windows only: a diskless `qemu-system-i386` under `-accel whpx` takes SeaBIOS (its debug port's log) to "No bootable device" (patch 84: before it, 11.1's i386 WHPX died in SeaBIOS), and again after a QMP reset (patch 87); then boots `tools/whpx-mmio-push.asm` (nasm), which pushes a word and a dword from VGA text memory and must report "MMIO PUSH OK" (patch 93: the emulator's PUSH did nothing, and Warcraft III bugchecked XP); skipped when WHPX is off |
| `win11-snapshots` | a new Windows 11 machine's offline snapshot (take, restore, delete through `launcherx --snapshots`) covers its firmware variable store and a copy of its TPM state, with a snapshot name that has a space; a clone copies the TPM and names its variable store and TPM state relative to its `machine.toml`, and `--clone --new-tpm` leaves it behind (M20) |
| `library-folder` | the machines folder (doc 07): a new launcher has none (`launcherx --library`: `(none)`) and asks until one is chosen, with one answer; a new machine with no folder is refused and lands nowhere, the working directory included; `--choose-library` picks one; in the sandbox (`APP_SANDBOX_CONTAINER_ID`; its bookmark checked on macOS only) a pick keeps its bookmark, a new machine goes there and Browse for its disk starts in its folder; a folder that went away is asked for again |
| `compressed-file` | macOS only: a file `ditto --hfsCompression` keeps compressed (as the App Store's installer leaves the app's) is all data to `qemu-img map`, not one hole, so pflash loads the firmware from it (patch 95; without it Windows 11 on Arm from TestFlight never left an all-zero flash) |
| `switch-black` | a mode switch on `d3dpt-vga` under qtest (`tools/switch-black-qtest.py`, doc 15): the new mode black and then shown, a flip to a page never drawn black, a switch inside the black never the VGA core, the same mode set again untouched, `irq=on` left alone, and `switch-black=0` showing the stale page; then a Voodoo 2 beside it (doc 21 "Black when it lets go"): the monitor given back black and then the desktop, taken again inside the black without the desktop showing, given back at once by a reset, and `release-black=0` |
| `tpm-qtest` | the libtpms TPM backend under qtest: a fresh TPM, a restart on its state file, a savevm / loadvm round trip (`tools/tpm-qtest.py`, patch 75); needs `qemu-system-x86_64`, or `-i386` on a Mac |
| `no-optionals` | no disabled library (libpng and libjpeg among them, and on an Arm Mac's aarch64 library ParavirtualizedGraphics) is linked, named in a binary, or present as a QAPI audio enumerator; on a Mac, no Homebrew path in any load command of `libqemu-embed`, `qemu-system-i386` or `qemu-img`, whose libraries are our own static builds (`build-macos.md` "The libraries") |
| `icons` | `scripts/gen-icons.sh --check` |
| `package` | `scripts/package-linux.sh --no-tar` (or `package-macos.sh --no-sign --no-dmg` on a Mac) |
| `package-x86_64` | on an Apple Silicon Mac that has made the Intel build (`scripts/build.sh --x86_64`): `package-macos.sh --x86_64 --no-sign --no-dmg`, the same staging and checks under Rosetta, every Mach-O required to be x86_64; skipped where that build does not exist |
| `capi` | `launcher-capi/examples/smoke.c`, a C front end over the shared models |
| `preview-anim` | the shader preview: a still preset is one picture at any frame, an animated one is not |
| `embed-3d` | `tools/embed-3d-test.c` (Linux) |
| `d3dpt-dp2` | `tools/d3dpt-dp2-test.cpp` |
| `d3dpt-dp2-system` | Windows only: the same test with `D3DPT_D3D9=system`, the executor on Windows' own `d3d9.dll` (a host below the Vulkan floor), ending with the lost-device path (`D3DPT_EXEC_RESET=1`, track M20): `Reset` with an issued event query alive, the scene drawn again from VRAM, the query answering under its handle |
| `d3dpt-gdi` | Windows only: `tools/d3dpt-gdi-test.cpp`, the executor's GDI records (protocol v27 / v29, every RenderKm operation) against this PC's own GDI; SKIP without Direct3D 11 |
| `exec-wine` | the same test through the Wine executor; its frame must equal the in-process one. An autogen texture's 1x1 level may be either average of its halves: Wine's d3d9 on Apple's OpenGL mixes in linear light (0xbc where DXVK gives 0x7f; D3D9 leaves the filter to the driver) |
| `exec-no-device` | the dp2 test with both Vulkan loader variables at a missing file, so DXVK's constructor throws out of `Direct3DCreate9`; it must end in the test's own exit 77, never a signal (DXVK patches 09 and 16, the executor's once-per-library rule) |
| `d3d11-lost` | Linux and macOS: `tools/d3d11-lost-test.cpp`, the executor's Direct3D 11 device lost in the middle of a readback (`DXVK_LOSE_DEVICE=1`, DXVK patch 23): the batch returns (an alarm ends a hung one), the lost device's context gets `D3DDDIERR_DEVICEREMOVED` for a query, a new context draws and reads back on the device that replaced it |
| `vk-pass-limit` | macOS, on our KosmicKrisp: `tools/vk-pass-limit-test.c`, 40,000 render passes in one Vulkan command buffer, each writing one pixel, with copies between, every pixel checked, then the command buffer reused (Mesa patch 05). About 12 s and 3 GB of memory while it runs |
| `crtcal` | `build/crtcal-render`: every calibration pattern's circle round on its tube |
| `mode-sweep` | `player-mitsuami --mode-sweep`: the display path without a guest |
| `mode-sweep-border` | from the same run: the player's log must not say `clamp-to-border sampling: off although` the adapter has it (our device descriptor dropped `ADDRESS_MODE_CLAMP_TO_BORDER`, and curved presets smear the tube's edge) |
| `player-mitsuami` | `tools/player-mitsuami-test.sh`: the mitsuami player (M22) on a private headless sway, the mode sweep through it, its test pattern read back off the compositor, a key reaching its surface; skipped unless `player-mitsuami` is built and sway, grim and wtype are there |
| `d3dgame9-nat`, `d3dfeat9-nat` | the reference scene / feature test natively on DXVK, against the rig golden; the guest stage's oracle. `d3dfeat9-nat` also needs the occlusion query resolved (`0x00000000` with pixels). A harness that does not build fails as `d3d-native` |
| `dxvk-no-loader` | macOS only: the native reference scene with no Vulkan loader (`DYLD_LIBRARY_PATH` unset) gets a null `Direct3DCreate9`, not a crash (DXVK patch 17) |

### Guest-stage checks

In the order they run:

1. Two boot images of ours, `x87-slow-unwind` and `expdown-limit` (nasm
   and our QEMU only).
2. The DOS batteries, each a FreeDOS floppy under our QEMU. They need
   nasm, mtools and the floppy (run `tools/x87-guest-test.py` once to
   fetch it) and skip without them, one SKIP per battery.
3. `win11-boot-prompt` and `win11-frames`, the Mac's: each skips itself
   elsewhere.
4. XP (KVM when `/dev/kvm` exists, else TCG; on a Mac since 2026-12-27):
   `guest-cdimage` and `guest-dirdisc`, `xp-clock` (own boot), the
   Direct3D boot below, then `pad-guest-xp` and `pad-guest-98` (own
   boots, last because they are the newest).
5. The three Win98 checks, then `win7-aero` (below the table).

The XP Direct3D boot needs the executor and the host stage's native
frames. `tools/xp-dx9-test.sh` makes a fresh overlay on `WINXP_IMG`, installs the
display driver from the newest guest-tools ISO (`xp-driver-test.sh
install`; kept in `build/test/xpdx9-cache` and installed again only when
the image, the driver files the install takes (hashed without their PE
time stamps, which every rebuild of the ISO changes) or the install
procedure changed, or with
`FRESH=1`: 4.4 minutes against 1.6 on the PC, 2026-10-22; a run from the
cache must still show the driver up on its own boot), and in a second boot runs DDVMTEST, D3DGAME9, D3DGAME8 and
D3DFEAT9 through XP's own `ddraw.dll` / `d3d9.dll` / `d3d8.dll` (M16 step
7; until then the Direct3D DLLs on Cirrus). Its log is
`build/test/xpdx9.log`, a run that did not finish is `guest-run`, and a
scene that left no frame on the scratch disk fails as `guest-G9`,
`guest-G8` or `guest-F9`:

| Check | What it proves |
|---|---|
| `x87-slow-unwind` | a fault inside an x87 slow block resumes at its own instruction (patch 105): `tools/x87-slow-unwind.asm` runs protected mode with paging, a page mapped by the #PF handler on its first touch, and an `fstp m32` whose slow block stores to it with two instructions after it in the TB. The guest must come back at the `fstp` (one fault, both instructions run, 1.0f stored, the stack empty), under `-cpu pentium3` and the control `x87-fast=off`; before patch 105 it came back at the TB's last instruction |
| `driver-version` | the Win98 and XP drivers on the built ISO tree carry the release's version (`guest-tools/version.sh`): `FileVersion` in `D3DPTDISP.DLL`, `D3DPTVID.SYS`, `D3DPT9X.DRV` and `D3DPT9HL.DLL` (what dxdiag's Display tab shows), and both INFs' `DriverVer` the root `Cargo.toml`'s version + `.0`, and the WDDM folders' (`D3DPTKMD.SYS`, `D3DPTUMD.DLL`, `D3DPT11.DLL`, `D3DPTKMD.INF`) where the ISO has them; skipped without `guest-tools/out/iso` |
| `expdown-limit` | an expand-down data segment's limit faults under TCG (patch 106): `tools/expdown-limit.asm` loads DS with Windows 9x's Win32 kind of segment (base 0, limit 0xffff) and wants #GP at 0 and 0xffff, none for a prefetch of 0 (3DMark 99's demo prefetches a null pointer) or at 0x10000; `expand-down-limits=off` is the control, which must see no fault |
| `x87-guest`, `rep-guest`, `smc-guest`, `sse-guest` | the DOS CPU batteries |
| `atapi-guest`, `atapi-read-error`, `atapi-cueaudio` | the ATAPI battery, with injected EIO, and on the selftest disc with its audio as one `.ogg` (ffmpeg with `libvorbis`, else skipped, as on the Air) |
| `spk-player`, `spk-player-dos` | the PC speaker's four parts through the player's audio driver, at full speed and throttled: noise 30 dB or more under the note |
| `midi-guest`, `pit-guest`, `vbe-palette` | music devices and the PC speaker, the PIT, VBE 4F09h from a DOS guest |
| `voodoo-guest`, `-d3dpt`, `-mmiofifo`, `-undither` | the Voodoo 2 battery and its three variants |
| `pad-guest` | the gameport under the player (needs a display) |
| `guest-ms9` | MS9TEST on XP: D3D9's `NONMASKABLE` quality levels are the sample counts they stand for, told by the shades on a slanted edge, and `D3DCAPS3` claims what games look for before they multisample |
| `guest-ddvm` | Windows' own `ddraw.dll` on the driver reports enough video memory for Vice City's launcher check (DDVMTEST) |
| `guest-alpha` | `D9CTEST -alpha`: full-screen A8R8G8B8 back buffers, plain and with 4 samples, cleared to a colour of alpha 0x40 and stretched into an A8R8G8B8 target: the copy must have that alpha (doc 15 "A back buffer's alpha"). The X8R8G8B8 ones are printed, not judged; a device, target or back buffer that cannot be made is a failure in every case |
| `guest-query` | `D9CTEST -query`: a full-screen game that counts 200 occlusion queries (the driver had room for 128) and exits with nothing released, three times over: every run gets its counts (Scarface's second run waited for one forever; doc 15 "Queries") |
| `guest-blits` | `D9CTEST -blits`: a StretchRect from a multisampled target, of a rectangle, over a target the CPU wrote and from X8R8G8B8 into A8R8G8B8; a whole and a half StretchRect over what GDI drew through `GetDC`, and GDI over a StretchRect; a managed DXT1 cube and a managed DXT1 texture at LODs down to a level smaller than a block; a managed ATI2 texture's levels under 4x4; 300 managed textures of 1 MiB drawn twice, each its own colour (more than the DirectDraw heap holds; on a 512 MB board the driver's texture pool takes them, doc 15). `UpdateSurface` into every face of a default-pool cube (the first has the cube's own handle). Every result is read back in the guest |
| `guest-G9=native`, `guest-G8=native` | D3DGAME9/8 pixel-identical to the native frame outside the HUD |
| `guest-G9~rig`, `guest-G8~rig` | the same frame within budget of the rig golden |
| `guest-F9=native`, `guest-F9-log=native` | D3DFEAT9 byte-identical to native, same query/getter lines |
| `guest-cdimage`, `guest-dirdisc` | `tools/xp-cdimage-test.sh` on a converted cue and on the same tree as a folder |
| `xp-clock` | `tools/xp-clock-test.sh` (own boot, no display driver needed): XP's `timeGetTime` under `timeBeginPeriod(1)` at 97 % of its performance counter or more, DirectSound's play cursor at 97-103 % (QEMU patches 102 / 103; 69 % under TCG on a Windows host and 63-76 % on the Air before them) |
| `pad-guest-xp`, `pad-guest-98` | `tools/pad-guest-test.py xp` / `win98` (own boots) |
| `win11-boot-prompt` | `tools/win11-boot-prompt-test.sh` (own machine; skips without the Arm64 ISO or off Apple Silicon) |
| `win11-frames` | `tools/win11-frames-test.py` (a copy of an installed Windows 11 on Arm machine; skips without one, without `W11_PASSWORD` or off Apple Silicon) |
| `win98-dx9` | Win98 on the display driver through Microsoft's runtimes (M16 step 5), one boot under TCG of `tools/win98-dx9-test.sh`: D3DGAME9/8 pixel-identical to the native frame outside the HUD, D3DFEAT9 byte-identical with its lines (the A16B16G16R16F readback expected to fail, finding 35), the DX8 probes, MS9TEST, SHTEST, CKTEST, EBTEST, DDTEST's sysmem blits; one line each in the log |
| `win98-winetest` | Wine's suites on Win98 (`tools/win98-winetest.sh`) against `reference/winetest/w98-driver.txt`, without `test_fog` and `test_texture_transform_flags` (`WT_SKIP`, as the rig's Win98 batch); on a Mac also `w98-driver-mac.txt`, what Apple's GPU rounds differently |
| `win98-cursors` | Win98's standard cursors recognised by their pixels, so the player shows the host's own (`tools/win98-cursor-test.sh`, in the player in a private headless sway, about 5 minutes) |
| `win7-aero` | Windows 7 from its install disc to Aero (M18 finding 14), `tools/win7-aero-test.sh $WIN7_ISO`: a machine of the launcher's Windows 7 family, Windows setup unattended once (the base, kept in `build/win7-aero-test`), then on an overlay SETUP, one restart, and five verdicts: SETUP chose the WDDM driver, the kernel driver started, `dwm.exe` has `d3dptumd.dll` (through d3d10level9) or `d3dpt11.dll` (Direct3D 10.1, M25) loaded, saying which (`d3dptumd.dll` while Windows 7 rates the kernel driver WDDM 1.0), the pointer was never hidden by a page flip (DWM's flips, finding 16), D3DGAME9's frame under composition within budget of the native one. Skipped without `WIN7_ISO` (a 32-bit Windows 7 disc of the user's) or without `WDDM\` on the guest-tools ISO. The `dwm` verdict is flaky: on 2026-10-09 it failed 2 runs of 9 (the first runs after a rebuild, DWM dropping its device after a display re-initialisation a minute into the session, before the check's `tasklist`), with the kernel driver of before and after that day's changes alike; a rerun passes |

The three Win98 checks run after the XP stage, on a raw copy of
`WIN98_DX9_MACHINE` kept in `build/test/w98.raw` (never the machine's
disk; delete the copy, or `FRESH=1`, after a run was killed), and skip
where that machine does not exist; `win98-winetest` also where Wine's
tests are not built (`guest-tools/build-winetests.sh`), which
`win98-dx9` does not need.
About 5 minutes for those two, 5 more for `win98-cursors`.
`win98-winetest` leaves out the two tests that use an A32B32G32R32F
target unchecked. Win98's DirectDraw cannot read a float target back
(doc 19 §45), so they read through a null pointer. TCG let that read
through until QEMU patch 106 gave Win98 its null-page fault; since then
they crash, as on the rig.
`win7-aero` runs last.

## Driving a guest

What every guest tool below shares, and what to know before writing
another.

- **User images are read-only.** Boot a qcow2 overlay (`qemu-img create
  -f qcow2 -b <image> -F qcow2 <scratch>`), a raw copy or `snapshot=on`,
  never the image. While an overlay's QEMU runs, the backing image is
  locked ("Failed to get write lock"), so sequence those runs.
- **Waiting: `tools/guestwait.sh`**, sourced by every guest tool; no tool
  has a fixed boot wait. `gw_poke_until` knocks on the Run dialog until
  the guest says on COM1 that it ran something (the only proof a shell is
  there). `gw_wait_log` / `gw_wait_count` watch for a line our device
  wrote (two `d3dpt-vga: linear mode on` prove a restart).
  `gw_wait_quiet` watches QMP `query-blockstats` for machines with no
  serial line. `gw_wait_sock` / `gw_wait_exit` bound the ends.
  `BOOT_WAIT`, `WARMUP_WAIT` and `CMD_WAIT` are caps on giving up; every
  wait ends early if the guest exits (`GW_PID`).
- **`tools/qmpc.py`** drives a guest over an extra `-qmp
  unix:…,server,nowait`: keys, typing, screendumps. It types for a US
  layout; `QMPC_LAYOUT=it` in the environment (every script that calls
  it passes it on) types for an Italian guest, whose `&` and `>` the US
  keys would turn into `/` and `:`.
- Never run a sleep-polling waiter beside a run: it starves the guest.
- The traps that read as the thing under test failing (the Win98 power
  button, two TCG guests at once, screendumps, the shell traps) are in
  `docs/00-status.md`, "Driving a guest headless".

### Getting things in and out

- **Files out of XP.** A raw FAT32 image as `-hdb` is E:. Make it with
  `truncate -s 64M`, `sfdisk` (one partition at 2048) and `mkfs.fat -F 32
  --offset 2048`; read it with `mcopy -i img@@1048576 ::/path out`. XP's
  lazy writer can hold a small write for minutes, so wait on COM1 and
  read the disk after shutdown. Guest programs log to `C:\2KSBOX`
  (`guestlog.h`); `set BOXLOG=E:\` puts the logs on the scratch disk.
- **When a guest freezes,** the guest DLLs' and drivers' lines in the
  QEMU log are the only reliable channel: they arrive through the
  device's DEBUG register, in order with the device's own (`d3dpt: guest:
  …`), while files on the scratch disk sit in the guest's write cache. A
  DLL log with no `DLL_PROCESS_DETACH` means the process was terminated
  or crashed at exit.
- **Frames.** A QMP `screendump` shows only the VGA surface, frozen
  while 3D presents. Use `PLAYER_DUMP_OUT` or `PLAYER_SHOT_EVERY` for 3D
  frames. `grim` hangs inside the agent sandbox.
- **A disc swap under a running guest** is QMP `blockdev-change-medium`
  on `ide1-cd0`. Copy-protection runs need the disc on its own channel
  (`ide.1`, where the player puts it); SafeDisc 2 refused FIFA 2002 as
  the boot disk's slave (doc 17 §2.6b).

### Writing a harness

- **mtools scratch disks.** `mformat` leaves the BPB's hidden-sectors
  field at 0, and with the partition at LBA 2048 XP mounts no E:, which
  reads as "the batch never ran". Pass `-H 2048` (`mkfs.fat --offset`
  sets it).
- **A probe that waits for a marker in a log deletes the log first**, or
  it reads the previous run's marker.
- **`cmd | grep -q` under `set -o pipefail`** fails when the producer
  gets SIGPIPE. Capture the output, then match.
- **`--print-args` re-split by a shell cannot carry a path with a
  space.** The launcher spawns an argv, so the limit is the harness's.
- **macOS** has no `timeout`, `truncate` or `du -sb`, `stat -f` means
  something else, and BSD `tr` refuses the guest's CP-850 bytes in a
  UTF-8 locale (`LC_ALL=C`).
- **bsdtar** normalizes names to NFD on macOS (`café.txt` from a folder
  disc shows as missing; xorriso round-trips the bytes, so `dirdisc`
  prefers it), keeps ISO 9660's read-only modes (make an old extraction
  writable before deleting it), and lists an ISO in extent order.
- **Assert the value, not the line.** `d3dfeat9`'s occlusion query must
  answer `0x00000000` with a non-zero pixel count; grepping for the line
  passed while the native oracle said `S_FALSE, 0 pixels`. The test
  waits for it up to a 5 s deadline: a budget of 500 one-millisecond
  polls ran out on a loaded Mac and read as a failure.

## CPU and TCG

| Tool | Proves / runs |
|---|---|
| `tools/x87-fast-test.c` | host oracle for `x87-fast` (above) |
| `tools/x87-guest-test.py` | a DOS x87 battery, identical with the fast paths on and off; `QEMU_TCG_OPTS=<switch>` runs this and the other DOS batteries under an accelerator switch; `x87-guest`. Its results (and `sse-guest`'s) are hashed in the guest, one FNV-1a per 1024 lines (`hashed()`): printing all of them through the 16550 was 23 to 26 MB a run and most of the check's time (157 s and 169 s on the PC, now 28 s and 25 s, 2026-10-22). When the two runs' hashes differ, both run again with the whole output (X87FULL / SSEFULL) and the differing lines are printed as before |
| `tools/x87-fuzz-guest-test.py [seed] [files]` | random straight-line x87 sequences (150 per DOS `.COM`, 8 files by default) with the fast path on and off: the control, status and tag words, the registers not tagged empty and a 64-byte memory area after each, the first differing ones shrunk to the lines that matter (`SHRINK=n` how many). `STRICT=1` keeps the stack from under- or overflowing, the shrinker too (`depth_ok`). Every sequence starts from eight zeroed registers, so none sees what the one before left. What only a sequence shows: stack and tag tracking, a store read back, `fldcw` between modes inside a block. Found `fcomp m32/m64`'s double pop (patch 06, 2026-10-25, Vice City's freeze). Not in `test.sh`: 13 strict sequences of 3600 (seeds 1–3) differ where upstream softfloat, not the fast path, is off from the x87 (`fi* m32` and `frndint` at PC=24; doc 13, "Follow-ups") |
| `TESTS\NULLPAGE.EXE` (`guest-tools/src/nullpage.c`) | on a Windows guest, whether a Win32 program's read and write at address 0 fault, and whether a trap flag set from the handler single-steps (32 steps), with a `popf` control: SecuROM 4's start. Windows 98 under TCG said no fault before patch 106; into `C:\2KSBOX\NULLPAGE.LOG`, `NULLPAGE DONE` last (`win98-game-test.sh STAGE=... UNTIL=`) |
| `tools/x87-unwind-test.asm` | the x87 shadows are materialised on a fault's unwind (qemu-user, patch 06); run line in its header |
| `tools/sse-guest-test.py` | every SSE/SSE2 float op over edge-value pairs, `sse-fast` on/off identical, plus the SSEBENCH ratio (patch 11, doc 16); `sse-guest` |
| `tools/rep-guest-test.py` | 536 `rep movs`/`stos` cases, `rep-fast` on/off identical and equal to a Python model (patch 17); `rep-guest` |
| `tools/smc-guest-test.py` | 20 self-modifying-code cases right under all four `smc-same-value` × `soft-imm` combinations; the soft-imm runs must also *absorb* the writes at cases N, O, P, R, S, T, since a right answer does not prove a block survived (patches 18, 24); and once more in a 1 MiB code buffer (`tb-size=1`), which must flush and stay right: it exercises the in-place flush of a one-vCPU machine (patch 85) but did not crash the build without that patch, which only `tools/win98-game-test.sh` with Duke Nukem 3D in a DOS box does (the user's disc; local only); `smc-guest` |
| `tools/smc-diff.py` | two captures of a guest code page disassembled and diffed: which instructions and fields a game patches (`build/venv-capstone/bin/python`) |
| `tools/pit-guest-test.py` | QCLOCK under FreeDOS: no backward step, every window 100 % (patch 34; `isa-pit.overdue-irq=off` is the control, reported not required; on the Air 540 backward steps / 200 % without the patch). Then PITRATE at 1 kHz timed by the host, also with QEMU's waits rounded to 15.6 ms by `tools/wait-granularity.c` (LD_PRELOAD, Linux); `isa-pit.reinject=off` is the 6 % control (patch 65). `PIT_SECS=`, `PIT_RATE=0`; `pit-guest` |
| `tools/disk-save-test.py` | what a guest wrote outlives a player that never shut QEMU down (doc 11): a boot sector writes a sector and never flushes, as DOS; killed with the periodic save off the image loses it (the control), and with QEMU hung on its way out the player gives up after 15 s, logs its threads' stacks with the hung one's, and the image has the sector; `disk-save` |
| `tools/floppy-guest-test.py` | the Floppy menu as a guest sees it: FreeDOS in a batch file reads each floppy `launcherx --floppy-menu` swaps in, with no reset, its writes land on that image alone, one after a write-protected floppy is writable again, and a machine starts with a write-protected one; `floppy-guest` |
| `tools/dos-guest-test.py` | the DOS family end to end: bundle → `--print-args` → QEMU → FreeDOS; boots from floppy, a throttled machine forced to TCG, and a timed loop proves the CPU combo's rate (`-icount` needs `align=on`) |
| `tools/string-bench.py` | rep movs/stos/scas throughput for two QEMU binaries (it backed patch 09, upstream's string series, in QEMU since 10.0) |
| `guest-tools/src/ssebench.c`, `tools/xp-ssebench.sh` | `SSEBENCH.EXE` ns/op for SSE and x87; the script runs it in XP per `-cpu` config |
| `tools/specbench/` | doc 22's benchmark tier (nbench, 7-Zip, Super PI, SSEBENCH) in XP, one boot per emulator configuration: `build-guest.sh`, `run.sh <image> all` (resumable, `--status`, `PAUSE=1`, ~10 min a configuration, never beside other load), `report.py --md`; `SPEC=1` adds the CINT2006 ancestors |
| `tools/tcg-profile.sh <image> <name> ['cmd']` | where the vCPU's time goes (macOS `sample` + `-perfmap`, `tools/tcg-profile.py`); `CDS=`, `VGA=d3dpt`, `QEMU_BIN=`, `FPS=`, `SECS=`, `WARM=`, `BOOT_WAIT=`, `KEYS=`, `MEM=`, `PERFMAP=0`, `DDFLAGS=` (`32` puts a title back on its own software renderer), `QEMU_EXTRA=`; second pass `DFILTER=` + `tools/tcg-hot.py` (mnemonics need `capstone`) |
| `tools/tcg-fps.py <sock> <s>` | a guest's VGA frame rate from distinct screendumps; blind to 3D-device frames |
| `tools/moto-watch.py` | a row per second of a running guest: TB invalidations and host code generated (`info jit` at 4 Hz), a screendump, the worst seconds kept. A fourth argument (`4:3`) cycles throttle / brake over the same QMP connection (QEMU serves one client). `WATCH_TRACE_LOG=` (pages retranslated per phase), `WATCH_MEMSAVE=` (for `smc-diff.py`), `WATCH_SAMPLE_PID=` / `_PHASE` / `_SECS` (macOS `sample`); usually run by `xp-moto-race.sh` |
| `tools/memtrace.c` | LD_PRELOAD counting QEMU's `memcpy`/`memmove`/`memset` calls of ≥ 4 KiB per return address (perf cannot unwind out of glibc's AVX loops), into `$MEMTRACE_OUT.<pid>`; used as a `QEMU_BIN=` wrapper (header). Linux |
| `tools/hvf-el1/`, `tools/hwmmu/` | M9's Hypervisor.framework EL1 probe and the hardware-MMU census (macOS; their READMEs, the M9 track) |

## Display, adapters and the display drivers

| Tool | Proves / runs |
|---|---|
| `player-mitsuami/target/release/player-mitsuami --mode-sweep <dir>` | every mode through mode analysis, geometry and a real CRT preset: aspect, integer vertical scale, the preset's parameters, the scanline count counted in the frame; `PLAYER_MODE_PARAMS=0` the control; `mode-sweep` |
| `tools/player-mitsuami-test.sh [out]` | the mitsuami player (`player-mitsuami/`, M22, built from its own directory) on a private headless sway (`WLR_BACKENDS=headless`), so nothing opens on the desktop: `--mode-sweep` through it (player-core's session driven from mitsuami's loop), the test pattern on its `GpuSurface` read back with `grim` (five or more bright colours across the window's middle row), and a `wtype` Windows key arriving as `MetaLeft` down and up (`PLAYER_INPUT_LOG`). The headless seat has no pointer, so nothing here clicks; a guest run's recipe is in `tracks/m22-mitsuami-player.md`; `player-mitsuami` |
| `build/crtcal-render <dir>` (`tools/crtcal-render.c`) | doc 09's eight calibration patterns (`guest-tools/src/crtcal.h`) at every era mode, circles round; `crtcal`. `TESTS\CRTCAL.EXE` shows them on a real tube, `TESTS\TEXTCAL.COM` the 720×400 text-mode ones, `player-mitsuami --shader <preset> --calib <bmp\|dir>` renders them through a preset at 3200×2400 |
| `tools/vga-dirty-guest-test.py [13h\|vesa] [std\|cirrus]` | the display sees what the guest wrote to video memory, page by page (patch 28): polls screendumps throughout (an idle display hides lost dirty bits), stripes `rep stosw` against a byte loop (`FLIP=1`), and the guest reads back its writes (`VERIFY_BAD=`) to separate a lost store from a missed redraw; `--refill`. Two traps that look like a QEMU bug: `c6_to_8()` expands the 6-bit DAC by replicating the low bit (33 reads back 135, not 132), and the VBE window granularity is 64 KiB on std, 16 KiB on the Cirrus (read it from the mode-info block). `VBEPAL=1 … vesa` is the `vbe-palette` check: our VGA BIOS's 4F09h (`patches/seabios/`, `scripts/build-vgabios.sh`, `firmware/vgabios-*.bin`) |
| `tools/xp-driver-test.sh <image> <mode>` | the XP display-driver loop headless (doc 15), on Windows 7 too (track M18: `MEM=2048`; `install` then runs DRVINST in an administrator's console opened from the Start menu's search box and clicks the unsigned-driver prompt, the family read from `ver` on COM1): `install`, `ddtest` (8/16/32 bpp + windowed), `overlay` (OVLTEST: the YUY2 video overlay of `d3dpt/d3dpt_ovl.h` 1:1, stretched 2x and a flip chain, four screendumps checked by `tools/ovl-check.py`, PASS/FAIL; `OVL_ARGS='-uyvy'` or `'-key'`), `modes`, `vesa` (the inbox VGA driver's VESA mode change with no driver of ours installed, the patch 44 regression of 2026-09-24; PASS/FAIL from the screendump), `d3d7` (frame diffed against `d3dpt-dp2-test`'s), `d3dgame8` (XP's own d3d8.dll on the DX8 DDI), `shtest`, `cktest`, `ebtest [-rgb]`, `gamma`, `probe <NAME>`, `probes` (all ten DX8 probes, one boot), `cubetest`, `d3dgame9` (D3DGAME9 through XP's own d3d9.dll, M16), `d3dfeat9` (D3DFEAT9 the same way, its frame and query / getter lines against the native run's byte for byte, M16), `caps` (DX8CAPS + DX9CAPS), `winetest` (Wine's suites, M16), `cmd '<line>'`, `bat <file>` (staged as `E:\RUN.BAT`: the Run box truncates; `UNTIL=word` waits for the batch to echo it to COM1). Knobs: `CPU=pentium3`, `GAME_ISO=`, `SHOTS=n`, `SHOT_KEYS="12:esc"`, `QEMU_EXTRA=`, `VGA=cirrus` (inbox-driver control), `DRIVER_ISO=` (another build's driver), `NO_EXEC=1`, `EXEC=wine`, `FBVER=N` (the adapter reports another register-set version), `KEEP=1` (leave the guest up), `NO_KVM=1`, `OUT=`. `install` puts DRVINST's lines on COM1 and screendumps every 20 s |
| `tools/win98-driver-test.sh <image> [boot\|install]` | the 9x display driver (doc 19): installs the binaries, boots `d3dpt-vga`, reports the BARs, the driver's DEBUG-register lines, the screendump's colour count (≤ 16 = fell back to VGA) and the VGA text page read from VRAM, where a fatal exception writes itself (doc 19 §15); believe it over the screendump. `PROG=<exe>` starts a program through WIN.INI `run=` (`ddprobe.exe` exercises DirectDraw). `NAME_IN_INI=1` names the driver in SYSTEM.INI instead of letting PnP pick it ("does this build work", not "does it install"), `NO_EXEC=1`, `DDFLAGS=` (9x reads the high half), `SHOTS=`, `SETTLE=`, `BOOT_WAIT=`. Raw copy; the `test98` machine, not `~/vms/win98.qcow2` |
| `tools/win98-bsod-test.sh <image>` | a 9x blue screen is visible on `d3dpt-vga` (doc 19 §29): `BSOD.EXE` loads `BSODVXD.VXD`, whose init faults in ring 0; requires `message mode` and `linear mode off`, a blue screendump, the text page naming the VxD, then `linear mode on` after a key and a clean power-off. `WHEN=event` faults from a timer (`BSODTMR.VXD`, no screen switch), `TRIGGER=`/`STAGE=` another way |
| `tools/win98-reboot-test.sh <image> [qmp\|guest\|both]` | Win98 survives a restart (patch 22): a second SeaBIOS banner on the debugcon, a boot's worth of disk reads after it, `LVT0` back to ExtINT. `QEMU=`/`BIOS=0` the stock control |
| `pwrprobe.exe` | Windows' monitor power-down on demand (doc 19 §41): a blank reaches the driver as a screen switch only, so `switched out` then `linear mode off` within a millisecond in the QEMU log is the pass; `NO_DRIVER=1` is the control that must fail. `STAGE=…/pwrprobe.exe PULL=PWRPROBE.LOG GUEST_CMD='start /w C:\PWRPROBE.EXE 5' RUN_SECS=100 tools/win98-game-test.sh <image> pwr` |
| `DRIVER\SETMODE.EXE` | lists / switches XP display modes from a script |
| `DRIVER\DDTEST.EXE` | DirectDraw 7 through our driver: HAL caps, VRAM flip chain, windowed blit, fps, palette rotation at 8 bpp; `scanout offset` lines are the page flips; `sysmem blt` reads back four system-to-video blits (1:1, BltFast, stretched, colour-keyed) and says FAIL if one is wrong |
| `DRIVER\DITEST.EXE` | a game-style DirectInput keyboard: what buffered data, state, `GetAsyncKeyState` and `WM_KEYDOWN` each see |
| `ddprobe.exe` | a DirectDraw object's HAL/HEL caps and `WaitForVerticalBlank` (9x), `C:\2KSBOX\DDPROBE.LOG`. It, `pwrprobe.exe` and `bsod.exe` are built by `guest-tools/build-driver9x.sh` into `guest-tools/out/driver9x/` and staged by the harness, not on the ISO |
| `gdiprobe.exe` | the 9x driver's GDI path through the DIB Engine (doc 19 §27) and the DCI primary a 32-bit video codec draws through (§46): each raster op's pixels read back with `GetPixel`, then `DCICreatePrimary`'s address (a pointer below 4 MB fails) and one pixel written through it, at 16, 32 and 8 bpp; `gdiprobe: N cases, M failed` in `C:\2KSBOX\GDIPROBE.LOG`, of which five 8 bpp cases are its own palette quantisation. `STAGE=guest-tools/out/driver9x/gdiprobe.exe GUEST_CMD='C:\GDIPROBE.EXE' PULL='2KSBOX\GDIPROBE.LOG' tools/win98-game-test.sh <image> gdi` |
| `tools/embed-3d-test.c` | the window-less Mesa backend without a guest (Linux): several frames per dma-buf slot, each slot's memory followed; `embed-3d` |
| `tools/zc-vulkan-test.c` | the same ring through the frontend's Vulkan import alone, `--stage=`, `--use=`, `--threaded`, `--draw=` (doc 12 §4); every combination is clean |
| `tools/wgl-probe.c` | the Windows embed backend's WGL sequence without QEMU (`build/win/wgl-probe.exe`, shipped in the package): run it first on a Windows host that will run a GL guest. It cannot catch the WGL rule's fault (doc 12) |
| `PLAYER_DUMP_OUT=x.png` | the player's shaded frame, headless, even while occluded (`docs/development.md`) |

## Direct3D

| Tool | Proves / runs |
|---|---|
| `tools/d3dpt-gdi-test.cpp` | the WDDM driver's GDI records without a guest (track M25): the ROPs of a BitBlt and a ColorFill, StretchBlt (COLORONCOLOR, mirrored, the mono modes' AND / OR shrink), AlphaBlend (constant, per-pixel premultiplied, both, stretched), TransparentBlt and ClearTypeBlend (with and without a gamma table), each into plain VRAM and into a redirection bitmap's object (then copied out, and its VRAM checked), against GDI's BitBlt / PatBlt / StretchBlt / AlphaBlend / TransparentBlt on DIB sections with the sub-rectangles as the clip, and the DDI's formula where GDI has no call (90 checks, all exact but AlphaBlend's rounding, within 1). Windows 11 itself sends almost none of these (`gditest.exe` below), so this is where they are proved; `d3dpt-gdi` |
| `tools/d3dpt-dp2-test.cpp` | the display driver's records (doc 15 M7c): VRAM surfaces, a context, D3D7TEST's scene as DP2 tokens, readback checked, hostile records refused; its BMP is `D3D7TEST`'s oracle; `d3dpt-dp2`. Run it on both backends whenever the executor changes (138 checks on DXVK, 141 on the system's d3d9 on 2026-10-25). Its vs 1.0 and ps 1.0 cases are what Windows' own d3d9 refuses unless the executor hands them on as 1.1 (doc 19 §39a). Its fog case draws pre-transformed vertices under an identity projection with and without a WINFO: W fog only with a perspective one (DXVK patch 11; on the system's or Wine's d3d9, which WINFO never reaches, only that it draws). `exec-no-device` runs it with no Vulkan device: a second `Direct3DCreate9` on a DXVK whose constructor had thrown dereferenced a null instance (the community app on macOS 15; DXVK patch 09) |
| `exec-wine` (check) | `d3dpt-dp2-test` with `D3DPT_EXEC_LIB=build/d3dpt/libd3dpt_exec_remote.$SO`: the executor's Windows build under Wine on Wine's d3d9 must draw the in-process frame (M15). Skips without Wine, without mingw's `build/d3dpt/wine/`, or over ssh on macOS; prefix `build/wine-prefix` |
| `guest-tools/src/d3dgame9.c`, `d3dgame8.c` | the reference scene (doc 14): rig goldens first, diffed against every emulated path; `tools/d3dgame9-native.cpp` is it natively on DXVK, through the Win32 shim in `tools/d3dgame-native/` |
| `guest-tools/src/d3dgame11.c` (`TESTS\D3DGAME11.EXE`, 32-bit; an x64 build is the same line with `x86_64-w64-mingw32-gcc`) | the same scene on Direct3D 11 at feature level 10_0 (track M25), each part on a Direct3D 10 / 11 feature: SM 4.0 shaders and constant buffers, the cubes in one instanced draw with a texture array, the wave grid made on the GPU (`SV_VertexID`) and captured by stream output then drawn from it, DrawAuto, geometry-shader billboards, GenerateMips on the monitor's render target, occlusion predicates (a green marker drawn only if its box is visible, a red one only if its box under the ground is), an FP16 target tonemapped by a fullscreen triangle with no vertex buffer. `-compare N` draws frame N offscreen on our adapter and on WARP and prints PASS when under 0.5% of the pixels differ by more than 8 and the hidden box counted no samples (`d3d11-ours.bmp`, `d3d11-warp.bmp` beside the log); `-flip`, `-warp`, and d3dgame9's options. Each second's line gives the mean time inside `Present`; `-trace N` logs each of the first N frames' interval and `Present` time (how a blt-model window's frames alternated one and two vertical blanks, track M25). On the PC's Windows 11 test machine (2026-10-17): 9 of 307,200 pixels off, x64 and the WoW64 32-bit build alike, the same 9 this PC's RTX 3090 gives natively against WARP. Run as the logged-on user (`D:\vms\win11-test\G11\g11.ps1 <exe> '<args>'`, under `conhost --headless` so no console covers the window) |
| `guest-tools/src/gditest.c` (`TESTS\GDITEST.EXE`, 32-bit) | GDI's operations on a window against the same on a DIB section (track M25, GDI acceleration): BitBlt with nine ROPs from a DIB and a compatible bitmap, PatBlt's, FillRect, StretchBlt (grow, shrink, mirrored), AlphaBlend (constant, per-pixel, both, stretched), TransparentBlt, ClearType text (transparent and opaque) and a scroll within the window, the client read back and compared cell by cell; then GDI and Direct3D 11 on one `GDI_COMPATIBLE` texture (Notepad's text area: a clear, GDI's fill and text through `IDXGISurface1::GetDC`, GDI reading it back, a Direct3D copy, a GDI invert across it), read back through a staging copy; `gditest: N cases, M failed` in `C:\2KSBOX\GDITEST.LOG`. On the Windows 11 test machine (2026-10-19): 34 of 34 exact, then 37 of 37 with the texture cases and GDI acceleration off (the default); with `GdiAcceleration=1` the three texture cases fail (GDI's drawing lost, as Notepad's text). The kernel driver's `RenderKm in 5 s:` lines (its service key's `Trace` = 1 since 2026-10-23) show Windows 11 drew all of it with the CPU (one RenderKm copy, into ClearType's lookup table), so the host's half is `d3dpt-gdi`'s. With `GdiCpuVisible=0` every case fails (the window's drawing is lost, as `winver`'s was). Run as the logged-on user (`g11.ps1 GDITEST.EXE`) |
| `guest-tools/src/d3dfeat9.c` + `tools/d3dfeat9-native.cpp` | the D3D9 feature test (shaders, declarations, state blocks, queries, cube maps, surfaces, one quad per guest-DLL bug fixed, and row F: a vs_3_0 vertex texture fetch from R32F, its "getters 4" line saying whether it was drawn, and row G: a D24X8 depth texture filled as a pass's depth buffer, then sampled by a ps_2_0 as a shadow map, "getters 5"): the guest frame byte-identical to native, getter lines equal |
| `tools/dxvk-d3d9-test.cpp` | DXVK's d3d9 on patch 04's headless WSI alone |
| `DRIVER\D3D7TEST.EXE` | Direct3D 7 through the HAL: enumeration, Z, texture, the scene, fps; BMP equals `d3dpt-dp2-test`'s |
| `DRIVER\SHTEST.EXE` | vs/ps 1.x through XP's d3d8.dll on the DX8 DDI; ends `shtest: N cases, M failed` |
| `DRIVER\CKTEST.EXE` | palettized textures and colour keying through the DX7 HAL (protocol v8) |
| `DRIVER\EBTEST.EXE` | the DirectX 3 execute-buffer path through XP's `d3dim.dll`; `-rgb` is the software-device control |
| `DRIVER\DXTTEST.EXE` | every D3D8 texture format × pool: CheckDeviceFormat, Create, Lock, a quad read back; `C:\2KSBOX\DXTTEST.LOG` |
| `DRIVER\OVLTEST.EXE [seconds] [-uyvy] [-key]` | the adapter's video overlay through DirectDraw (`d3dpt/d3dpt_ovl.h`, CAP_OVERLAY): the overlay caps, a 320x240 YUY2 (or UYVY) overlay of four bars shown 1:1 and stretched 2x at (64,64), `SetOverlayPosition`, then a two-buffer flip chain flipped to its grey buffer; `-key` paints the left half of the destination in a key colour and shows the overlay through it (`DDOVER_KEYDESTOVERRIDE`). The overlay never reaches VRAM, so only a host screendump sees it: `xp-driver-test.sh <image> overlay` takes one per "shown:" line the program writes to COM1 and `tools/ovl-check.py` checks each bar's colour. "overlay ok" in `C:\2KSBOX\OVLTEST.LOG` says every call succeeded |
| `DRIVER\DX8CAPS.EXE`, `DX9CAPS.EXE` | what d3d8.dll / d3d9.dll make of the driver (M16): every adapter the runtime lists, `CheckDeviceType` per back buffer, depth formats, `CreateDevice` as Wine's tests call it, the caps; `xp-driver-test.sh <image> caps` |
| `DRIVER\WTPROBE8.EXE`, `WTPROBE9.EXE <tag>` | windowed `CreateDevice` in every combination of what Wine's tests and the caps tools do differently (the `static` window class or our own, hidden or visible, a 0x0 or 640x480 back buffer, A8R8G8B8 / X8R8G8B8 / UNKNOWN, no depth or D24S8, SWVP or HWVP), one line each into `WTPROBE<n>_<tag>.LOG`. Made for the rig's Win98, where the tests made no device and DX8CAPS did: `build/winetest/rigdiag/RIGDIAG/RIGDIAG.BAT` runs them plain, redirected and under WTRUN beside the caps tools and the stateblock tests, into `C:\2KSBOX\RIGDIAG`. On our Win98 guest: WTPROBE9 96 of 96, WTPROBE8 64 of 96 (d3d8 takes no UNKNOWN back buffer) |
| `DRIVER\D9CTEST.EXE [-readback \| -blits \| -alpha \| -query]` | the resources d3d9.dll creates on the driver (M16 step 5), one line and HRESULT each: textures of 10x10 and 16x16 with 0 to 2 levels, cubes of edge 3 and 4, volumes (Wine's 2x4x8 of 4 levels), per pool; a render target cleared and read back through `GetRenderTargetData` in A8R8G8B8 / A16B16G16R16F / A32B32G32R32F (texels printed); full-screen devices last. `C:\2KSBOX\D9CTEST.LOG`. On Win98: `STAGE=.../D9CTEST.EXE PULL='2KSBOX\D9CTEST.LOG' GUEST_CMD='C:\D9CTEST.EXE' tools/win98-game-test.sh <image> d9c` (with `SETBPP -save 32` first). `-blits` runs the pixel checks of the suite's `guest-blits` alone and ends `D9CTEST: blits, N failed`; `-alpha` and `-query` do the same for `guest-alpha` and `guest-query`. `-readback` alone keeps the driver's per-process surface log on the readback; `-modechange` replays Wine's `test_wndproc`'s first case (a device window apart from the focus window, a mode change under the full-screen device, focus to the desktop and back with messages pumped, Reset, then new full-screen devices), `-modechange -nolock` the same with Win98's foreground lock off. On XP: `xp-driver-test.sh <image> cmd 'D:\DRIVER\D9CTEST.EXE -modechange & copy C:\2KSBOX\D9CTEST.LOG E:\d9ctest.log'`, the log read off the scratch disk with `mtype` |
| `DRIVER\MS9TEST.EXE` | multisampling through d3d9.dll: `D3DCAPS3`'s `ALPHA_FULLSCREEN_FLIP_OR_DISCARD`, the types and levels offered, then a full-screen device per sample count and per `NONMASKABLE` level, the shades on a slanted edge counted after a resolve (n samples give n − 1). The first multisampled device is logged and not judged: on XP it reads back black after a start, with the driver from before PR #8 too, cause not known. `C:\2KSBOX\MS9TEST.LOG` |
| `D3D9MEM.EXE [managed\|default] [n]` | 4 MiB textures in that pool until `CreateTexture` fails: the count, the HRESULT, `GetAvailableTextureMem` before and after and the 32-bit address space left; `C:\2KSBOX\D3D9MEM.LOG` (track M25: at 512 MiB of budget Unigine Heaven's textures failed with no call reaching the driver) |
| DX8 probes: `CUBETEST STRMTEST VOLTEST FMTTEST BUMPTEST SPRTEST ANISTEST PATCHTST MSAATEST MGDTEST` | one program per D3D8 feature (`guest-tools/src/d3dptvid/*.c` over `d3d8probe.h`), every draw read back. A feature the caps lack ends `(not offered: <why>)`, so the same program becomes the check the day it is offered. Verdict PASS / NOT OFFERED / FAIL; no log is a FAIL |
| `guest-tools/build-winetests.sh` + `tools/xp-driver-test.sh <image> winetest` | Wine's d3d8 / d3d9 conformance tests (M16, the pinned tag in the script, `patches/winetest/`) through XP's own runtime on our driver. `WTRUN.EXE` runs each test file in its own process under a time cap; `tools/winetest-summary.py` gives a table per file and, against a baseline in `reference/winetest/`, exits 1 on any check failing more than there (`WT_BASELINE=`, `WT_SAVE=`, `WT_TESTS="d3d9:visual"`, `WT_CAP=`). The build's `RUNALL.BAT` runs the same set on the rig. A file that crashes stops there, so its later checks are not counted. `--by-function build/winetest/wine-<tag>` counts the worse keys per test function, and `--baseline rig-xp.txt --split dxvk-wine.txt` marks how many of them DXVK's own run fails too (`rig-xp.txt` is the oracle, `rig-98.txt` Win98's (run with the rig's skip list, `WTSKIP.TXT`), `win11-rtx3090.txt` a modern card for contrast; each one's raw output is in `reference/winetest/logs/<name>/`) |
| `tools/xp-dx9-test.sh <image> <guest-tools.iso>` | the XP half of the `guest` stage's Direct3D checks, alone: a fresh overlay, the driver installed (or the kept install, above; `FRESH=1`), then DDVMTEST, D3DGAME9, D3DGAME8, D3DFEAT9 and MS9TEST through XP's own runtime in one boot; leaves the frames and `guest-*.log` in `OUT=` for the caller to judge (about 3 minutes under KVM) |
| `tools/win7-aero-test.sh <win7-x86.iso>` | the `win7-aero` check alone (TCG on the PC: ~20 min for the base, once per disc and edition, ~15 min a run); `REBASE=1` makes the base again, `EDITION=` overrides the disc's own (read from `sources\ei.cfg`), `KEEP=1` leaves the last machine running; `OUT/startmenu.png` is the desktop composed |
| `tools/udfcat.py <image.iso> <path>` | one file of a UDF disc to stdout: Windows' install discs keep their files in UDF, which xorriso and bsdtar do not read |
| `tools/win98-cursor-test.sh <image>` | the `win98-cursors` check alone: `CURSORS.EXE` (`guest-tools/src/cursors.c`) sets each `IDC_*` in turn on a raw copy (`RAW=`, `OUT=`) booted in the player (`win98-game-test.sh PLAYER=1`) inside a private headless sway; with `PLAYER_CURSOR_LOG=1` every shape must come back as its standard cursor, in order, and `IDC_UPARROW` as none. Measuring a new family's hashes is the same run, read from `OUT/run/qemu.log` |
| `tools/win98-dx9-test.sh [image]` | the `win98-dx9` check alone: the scenes, the probes and DDTEST in one Win98 boot, PASS / FAIL per line, exit 1 on any failure (`RAW=`, `OUT=`, `FRESH=1`, `DDFLAGS=`; `DDFLAGS=0x40000000` is a control that must fail D3DFEAT9) |
| `tools/win98-winetest.sh [image]` | the same tests through Win98's DirectX 9.0c runtime on the 9x driver (M16 step 5), on a raw copy of `base98-br` by default: stages them in `C:\WT`, switches the desktop to 32 bpp for the session (`SETBPP`; on 16 bpp d3d8 refuses the tests' windowed A8R8G8B8 device and every d3d8 file skips), runs each file under `WTRUN` and stops when COM1 says `WTALL` (`tools/win98-game-test.sh`'s `UNTIL=`). Without a `voodoo2` in `EXTRA` it renames 3dfx's `3DFX32V2.DLL` to `.OFF` in the raw copy (`base98-br` has 3dfx's driver installed, and d3d8.dll loaded it with no card and crashed in it). `WT_TESTS=`, `WT_CAP=`, `WT_CANARY=1` (a device after every test function; the first that fails stops the run, `STOP.TXT` names the test; winetest patch 09), `WT_SKIP=a,b` (leave test functions out), `WT_BASELINE=` (a name in `reference/winetest/` or a path; `w98-driver` is the driver's Win98 baseline, and with one the script exits 1 on a worse key), `WT_SAVE=`, `WT_BPP=` (0: leave the depth), `FRESH=1` |
| `tools/winetest-dxvk.sh` | the same test EXEs under the host's Wine on DXVK's own 32-bit `d3d9.dll` / `d3d8.dll` (built into `build/dxvk-win32`), in a headless sway when sway is installed: what DXVK itself fails, `reference/winetest/dxvk-wine.txt` (`WT_SAVE=`, `WT_TESTS=`; the DXVK built is our patched one, and it runs with `DXVK_SHADER_CACHE=0` so a patch under test is never hidden by a cached shader). It is also the edit-test loop for `patches/dxvk/` (25 s for d3d9 visual). A guest run compared against it (`winetest-summary.py --baseline`) leaves the failures that are the driver's or the executor's (M16) |
| `D3DPT_DP2_TRACE=<flag file>` | QEMU env: one whole DP2 frame per `touch`: states, tokens, first vertices, bound textures' texel means, every level and the target after each draw as `.ppm`, its alpha as `draw-<n>-a.pgm` where the host keeps one (count pixels per `draw-<n>.ppm` to name the draw that paints an artefact). Also each DX9 shader as created (`vs\|ps-<ctx>-<handle>.bin`), each traced draw's vertices (`draw-<n>.vtx`) and a target texture's VRAM (`tex-<h>-vram.ppm`). `D3DPT_WATCH=<w>x<h>[,<x>,<y>]` logs the record / DP2 token that changes every surface of that size (or one texel of each). `D3DPT_DDI_REREAD=1` tells a stale host texture from VRAM never written, `D3DPT_DDI_NOFOG=1` rules fog out |
| `tools/wddm-probe.cpp` (x64 MSVC, build line in its header) | on x64 Windows 11 with the WDDM driver (M20): adapter 0's D3DCAPS9 fields d3d10level9 tests, then per adapter the Direct3D 11 device a WinUI 3 compositor makes: its feature level (9_3 since driver 0.3.17; WinUI 3 apps such as File Explorer's header and Notepad drop a 9_1 device and draw nothing), each format the 9_2 table wants with the support bits it lacks, shared / keyed-mutex textures, Direct2D, DirectComposition, a composition swap chain. Run it in the logged-on session: a scheduled task with `New-ScheduledTaskPrincipal -UserId <user> -LogonType Interactive`, output to `C:\2KSBOX` |
| `tools/d3d11-probe.cpp` (x64 MSVC, build line in its header) | on x64 Windows 11 with the WDDM driver's Direct3D 11 user-mode driver (M25): the feature level each adapter gives (10_1 on ours with every level asked for since 2026-10-20, 10_0 before; 9_3 on a host whose executor has no Direct3D 11), then one scene drawn on ours at 10_0 and on WARP in the same guest and compared pixel by pixel, then two triangles into a 4x target with a 4x depth buffer, resolved, against WARP's and with a few hundred blended edge pixels (2026-11-27: 0 off, 781 blended) (clears, an indexed textured quad, an immutable texture, UpdateSubresource, a dynamic constant buffer mapped per draw, blending, the depth test, a copy into a staging texture read back); the scene at 10_1 with shader model 4.1 (a Gather) on ours and WARP; and the scene through Direct3D 10's API on ours, `d3d10.dll`'s device and `d3d10_1.dll`'s at 10_1 and 10_0 (10.0's blend state, R8G8B8A8, since `d3d10.dll` has no B8G8R8A8 target), against WARP's 10_0 frame; at 11_0 (offered to every process since 2026-11-27; with `D3D11FL10` listing the probe the part is skipped), the compute pipeline and UAVs against WARP's, every answer equal (a dispatch with structured SRV / UAV and a constant buffer, raw-buffer atomics, an append buffer and `CopyStructureCount`, `DispatchIndirect`, a texture UAV after both UAV clears, a pixel shader's UAV through `Draw` and `DrawInstancedIndirect`; and a tessellated quad patch's frame, which must also be a quarter drawn; 2026-11-27: all equal); with `present` the same scene through a windowed swap chain of each DXGI model (DISCARD, FLIP_SEQUENTIAL), read off the screen after DWM composed it (a third argument holds each window that many milliseconds, for a screendump meanwhile); with `flags` instead, the level each `D3D11CreateDevice` flag gets on ours and whether the device is made (`VIDEO_SUPPORT` needs the 11.1 interface's video functions; DWM asks for it, M25 step 4). PASS: fewer than 200 pixels differ by more than 8 in a channel, in every part (2026-10-16: 0, the largest difference 1; 2026-10-17 with DWM composing through the 11.1 driver: 0 too; the same day at WDDM 1.2, 1920x1200 at 175%, both models: 0; 2026-10-20 the 10_1 scene and the three Direct3D 10 devices: 0 each). It is DPI-aware, since the screen is read at the window's coordinates and Windows scales an unaware window (a FAIL with the wallpaper's pixels was that). Its own thread prints the runtime's `OutputDebugString` lines. Run as the logged-on user, as wddm-probe; the frames go beside the output as PPMs |
| `tools/dxgi-modes.cpp` (x64 MSVC, build line in its header) | the display modes a Windows 10 / 11 guest offers games (M25): for each adapter and output, DXGI's mode list per format (B8G8R8A8, R8G8B8A8, their sRGB forms, R10G10B10A2, R16G16B16A16_FLOAT; plain and with scaling), `FindClosestMatchingMode` for the desktop's size in R8G8B8A8, and `EnumDisplaySettings`' list (2026-11-27: R8G8B8A8 had none before register set v17, a game had no resolutions; 19 since). With `fullscreen [ms]` an R8G8B8A8 swap chain full screen at 1280x720, cleared red for that long (12 s from the test machine's runner): a capture of the player's window (the ring) and a screendump of `d3dpt0` (VRAM) meanwhile must both be red (2026-11-27: R 255 G 0 B 0 in both). Run as the logged-on user, as d3d11-probe |
| `tools/xp-game-test.sh <image> "<dir>" <exe> [name]` | a game on the display driver headless (the image has the driver installed): `CDS=a.iso:b.iso`, `KEYS=8:ret,25:esc` (after the first Direct3D context), `SHOTS=n` (message boxes you cannot otherwise see, and the game's frames), `VGA=cirrus` (the control), `DRW_AFTER=s` (Dr. Watson: every thread's stack; `stacks <log>` prints them), `PAGEHEAP=1`, `CPU=pentium3`, `QEMU_EXTRA=`, `NO_ATTACH=1` (a run that expects no D3D device) |
| `tools/macvm-wine-spike.sh`, `tools/macos-wine-spike-local.sh` | the Wine executor on a pre-26 macOS: in a UTM VM (no GL: Apple's paravirtual GPU is Metal-only) and on a second macOS volume on the same Mac; frames diffed against DXVK's |

## OpenGL and the Voodoo 2

| Tool | Proves / runs |
|---|---|
| `TESTS\GLPROBE.EXE` | whose OpenGL a program gets: `GL_RENDERER` (`GDI Generic` is Microsoft's), a clear read back, 120 frames; `C:\GLPROBE.LOG` |
| `tools/voodoo-guest-test.py` | the Voodoo 2 device with no 3dfx code (doc 21): a FreeDOS program finds `121a:0002`, runs the init sequence, LFB fill, swap; the command FIFO as Glide drives it (JMP, read-pointer reads; under `ramfifo=on` only the device's packet walk can draw the frames); the dither phase (one 4x4 tile, patch 64; `RECOMP=off` interpreter, `DITHER_SUB=off` must fail); the partial packet (the read pointer never passes what was written); the swapped pair and its wrap (doc 21 §13); the teardown (status idle after the FIFO is switched off mid-ring); the stranded client (`FIFO_OFF_REGS=on` the control, doc 21 §11). The host's screendumps are the verdict. `VGA=d3dpt` also checks the hand-back to our adapter, the hardware cursor hidden while the Voodoo has the monitor (patch 66), and the adapter's flip rule: Windows 98's own `IDC_APPSTARTING` (its pixels in the program) hidden by a flip chain and shown again by a mode set or an idle chain on the desktop's page, a game's own shape kept over its flips. `voodoo-guest`, `-mmiofifo` (`RAMFIFO=off`), `-d3dpt`, `-undither` (`UNDITHER=on`: one flat (130,130,130)) |

## CD-ROM

| Tool | Proves / runs |
|---|---|
| `target/release/discx` | the CD model (doc 17): `selftest <dir>` (`libdisc`), `info` (also whether an image has its own subchannel, and an MDS's timing and bad-sector list) / `dump`, `scan` (L-EC per sector, failures split into read-anyway / repaired / unreadable; a protection band must be all unreadable), `repair <image> <out>` (the negative-control copy), `subscan`, `convert`, `export`, `mktree` |
| `tools/cdprobe.asm` | `CDPROBE.COM`: what a DOS CD driver answers through MSCDEX (drive count, drive check, the IOCTL INPUT subfunctions), for any DOS; build line in its header |
| `tools/cd-swap-test.py` | a disc swapped or ejected in the middle of a DMA read, over qtest with no guest: QEMU answers, the read ends (data or an error, never BUSY for good), the new disc reads; a cue sheet, a folder and an ISO, each after a control read with no swap (patch 111); `cd-swap` |
| `tools/cd-swap-dos-test.py [cue\|folder\|iso ...]` | FreeDOS with UDVD2 (by PIO) and SHSUCDX: a disc swapped in the middle of a copy, and at the next key, 7 s later (SHSUCDX looks for a new disc only then), the guest reads the new one; a cue sheet, a folder and an ISO (patch 111); fetches the CD driver once; `cd-swap-dos` |
| `tools/atapi-guest-test.py` | DOS drives the ATAPI drive by PIO on a cdimage disc (patch 51): replies identical to `discx dump`, MODE SENSE 2A's medium type (03h on the mixed disc, patch 56), sense, audio positions, both stops (after a stop the head stays where playback ended, patch 54), a SEEK to data during a play leaving it playing and one into the audio stopping it (M5h); MODE SELECT(6) setting a 2352-byte block, the READ(10) at it equal to READ CD 0xF8's sector, and 2048 back (patch 107); the audio status prints in *decimal* (`21` is `0x15`, play completed); the shelf (patch 52) with `CDSHELF.COM`, the boot disc listed as in the drive before any LOAD. `ATAPI_READ_ERROR=1` (Linux, `tools/read-error-inject.c`) makes audio sectors fail with EIO and play must continue as silence (patch 55); `ATAPI_AUDIO=ogg|flac|mp3` runs the battery with the disc's audio tracks in one compressed file under a cue sheet typing it WAVE, as GOG's are (libdisc `audio.rs`); `atapi-guest`, `atapi-read-error`, `atapi-cueaudio` |
| `tools/cd-rate-guest-test.py [image]` | what the guest reads does not depend on how fast it asks: PIO and bus-master DMA, several request sizes, byte-count limits and paces, checksummed against the host; `.iso` vs `.cue` is the driver A/B; `SCAN=1`. The guest must set PCI bus-master enable itself or DMA "succeeds" and writes nothing |
| `tools/xp-cdimage-test.sh <image> <disc> <ref>` | XP copies a whole disc (`.cue/.ccd/.mds/.iso` or `isodir:<dir>`) through cdrom.sys and every file matches; `CDTEST=` also plays track 2 through MCI into the drive's wav. Runs on macOS (mtools). `guest-cdimage`, `guest-dirdisc` |
| `tools/xp-clock-test.sh <image> <guest-tools.iso>` | XP's clock against its performance counter and DirectSound's play cursor: DSCLOCK for 20 s on an overlay, an AC'97 on the `none` backend, the batch and the disc found by drive letter; PASS/FAIL from its log. `ACCEL_ARGS="-accel whpx"` for WHPX, `QEMU_HIRES_WAIT=0` the A/B (patch 102 on Windows, 103 on a Mac), `SECS=`. `xp-clock` |
| `tools/dirdisc-guest-test.sh <image> [win98\|xp]` | a host folder as the CD on each family, proved by the guest's `dir`/`type`; `BIG=1` places markers past 703 MiB, 878 MiB, 2, 4 and 7.8 GiB (both families read all five), `MARKS=` |
| `tools/cdaudio-guest-test.sh <image> [win98\|xp]` | CD-DA through the guest's MCI with `CDIMAGE_TRACE=1`, printing the commands each family sends (Win9x stops with a SEEK, doc 17 §5.4); the drive and the wav are the verdict, not MCI's `status mode`. `PLAY=`, `DISC=`, `WAIT_SECS=` |
| `tools/cdshelf-guest-test.sh <image> [xp\|win98]` | `CDSHELF.EXE` in Windows: the machine boots with the ISO in the drive and the first listing must say so; then load it and read it with `dir`/`type`, refuse a missing disc, eject; SWAPTEST swaps in one step. The verbs' stdout goes to COM1, which XP's `cmd` passes; no `win98` pass recorded |
| `TESTS\CDTEST.EXE` | CD audio through MCI: tracks, play, positions while playing / paused / resumed |
| `GAMEFIX\GAMEFIX.EXE` | per-game fixes for installed games (a game's own data file that makes it accept our machine; Age of Mythology's card list entry for `1234:3d00`), from `GAMEFIX\FIXES.INI` beside it; `GAMEFIX /LIST`, `/APPLY <id>\|ALL`, `/UNDO <id>\|ALL`; log `C:\2KSBOX\GAMEFIX.LOG`. Checked on Windows 98 (`GUEST_CMD='start /w D:\GAMEFIX\GAMEFIX.EXE /APPLY ALL' CDS=<guest-tools.iso> PULL='2KSBOX\GAMEFIX.LOG' tools/win98-game-test.sh <image with AoM> gamefix`, then `/UNDO ALL`) and in XP's window (2026-11-30) |
| `CDSHELF\CDSHELF.EXE` / `.COM` | the disc shelf from inside the guest (doc 07); `CDSHELF LIST`, `CDSHELF <n>`, `CDSHELF E`; log `C:\2KSBOX\CDSHELF.LOG` |

## Audio and music

| Tool | Proves / runs |
|---|---|
| `target/release/synthx` (`cargo build --release -p libsynth`) | the engines without QEMU (doc 20): `selftest <dir>` (`libsynth`, `--roms <dir>` for the CM-32L), `wavtone <wav> <hz>` (the note is there), `wavclean <wav> <hz> [dB]` (and nothing else is below 3 kHz), `bank <sf2>`, `opl <wav>`; `midilog`/`opllog`/`play <log> <wav>` read captures from `LIBSYNTH_MIDI_LOG` / `LIBSYNTH_OPL_LOG` (doc 20 §7.2) and replay them with no guest. A fault both engines show is in neither engine |
| `tools/midi-guest-test.py` | a DOS program detects the AdLib, plays 440 Hz on the OPL3, then A4 through the MPU-401; then SPKTEST.COM's four parts on the PC speaker (`spk1`–`spk4`, and `spkall` in turn, doc 20 §5.4). QEMU's recorded wav is the evidence, and on the speaker the noise beside the note too. One boot each; `midi-guest`. `PLAYER=1` records what the player hands the sound card instead, `ICOUNT=5` throttles as a DOS machine is: `spk-player`, `spk-player-dos` A noisy speaker recording is made again when the engine's log shows the guest held up for over 9 ms, which is QEMU's `wav` backend writing its file under QEMU's lock (up to 20 ms on Windows) and never the player |
| `TESTS\SPKTEST.COM [1-4]` | the PC speaker each way a program drove it: a scale, a sampled sine polled and from the timer interrupt (soft), the data bit by hand (a buzz); all four, or one as 440 Hz for 2 s. Part 3 wants DOS itself and is skipped under Windows; part 4 clicks in a DOS box |
| `tools/audio-glitch-test.py [sb16\|opl\|cd\|cd+sb16]` | clicks counted in what the host would hear: a pure 441 Hz tone in the player into a simulated DAC (`PLAYER_AUDIO_NULL`, `PLAYER_AUDIO_TAP`); residual spikes of a sine recurrence are breaks. `PERIOD=`, `ICOUNT=1`, `MARGIN=`, `STALL=<MB>` (a 3D race's main-loop holds), `LOAD=`, `VGA=d3dpt`, `CDVOL=` (patch 61's CD half), `CDAMP=16000` (past full scale: samples at full scale are their own FAIL) |
| `tools/duke-guest-test.py` | Duke Nukem 3D's DOS build (from the user's disc, read-only) plays its score into our MPU-401 and the wav; `--run`, `--keys`, `--pause N` (QMP stop, a second, cont, every N s: the player's Pause) |
| `TESTS\WAVECAPS.EXE` | every wave/MIDI/mixer caps name with its NUL position (`-1` = none: kills DX9's DSOUND.DLL, doc 20 §5.3); `C:\2KSBOX\WAVECAPS.LOG` |
| `TESTS\DSCLOCK.EXE [s] [rate] [period]` | DirectSound's play cursor against `QueryPerformanceCounter`, the way a title syncs its picture to its music (3DMark 2001's demo reads the cursor): when it first moves, its step and longest stall, the write cursor's lead, its rate per second, and `timeGetTime` / `GetTickCount` against the counter, under `timeBeginPeriod(period)` (1; 0 asks for none); `C:\2KSBOX\DSCLOCK.LOG` (`BOXLOG=` moves it). Runs on the host too |
| `TESTS\QCLOCK.COM [s]` | DOS Quake's `Sys_FloatTime` against the TSC per ~1 s window: speed %, backward reads, tick bursts, gaps. In a DOS box Windows' tick clock skews the TSC calibration, so read `tsc_khz` first |
| `TESTS\WAITFILE.EXE` | a login wait that does not starve the guest (a CHOICE loop made 3dfx's init 12x slower): `run=` names it, `C:\WAITFILE.CFG` gives `file=`, `seconds=`, `then=` |

## Input and pads

| Tool | Proves / runs |
|---|---|
| `tools/hid-descriptor-check.py [file]` | the `usb-gamepad` HID descriptor: balanced collections, input items totalling `GAMEPAD_REPORT_LEN`, a hat with a null state; `pad` |
| `tools/pad-guest-test.py [dos\|xp\|win98]` | a pad as a guest meets it, always **in the player** (skips without a display), `PLAYER_PAD_SCRIPT` as the controller. `dos`: `PADTEST.COM` on the gameport under `-icount`, each axis judged against the undriven axis's spread (`UNTHROTTLED=1` the control). `xp`/`win98`: `PADWIN.EXE`, DirectInput and winmm agreeing on every axis, the hat's null state and the buttons; the d-pad drives axes on the gameport and only the hat on HID. `win98` names a launcher machine with the pad bound once. Never a `usb-tablet` beside the pad (Win98 DirectInput then sees no joystick). `pad-guest`, `pad-guest-xp`, `pad-guest-98` |
| `TESTS\PADWIN.EXE` | the HID pad through DirectInput and winmm on 0..255; logs to `%TEMP%` and COM1 |
| `TESTS\PADTEST.COM` | the gameport from DOS: counts and buttons to COM1 and the screen; idle reads `f0`, absent `ff` |
| `qemu-embed: input:` lines | the player's input queue: drain latency, zero-length presses, drops (only when something is off) |

## Launcher, installer and packaging

| Tool | Proves / runs |
|---|---|
| `launcher-capi/examples/smoke.c` | a C front end over the same models: a DOS machine's defaults, what the family picker does to fields under it, the shelf, the library, the profile editor, on a scratch library; `capi` |
| `SETUP.EXE` (ISO root) | the guest-tools installer (`guest-tools/README.md`): a window with no arguments; `SETUP /ALL`, `/LIST`, `/I <n>`, `/GAME <n> <dir>` with none; writes `SETUP.LOG`. A Windows program, so a 9x batch runs it with `START /W` and reads the log (`setup-guest-test.sh` types it to COM1) |
| `tools/setup-guest-test.sh <image> [xp\|win98]` | SETUP in a real guest on both families: `/LIST`, `/ALL`, `/GAME 3`, `/GAME 2`, `/GAME 1` (retired: says so, copies nothing), then Windows' own `dir` (and `net start MAPMEM` on NT) over COM1, because the exit code is not evidence. XP on `d3dpt-vga` (`d3dptvid: adapter found`); Win98 on cirrus checks the four INF files, and the second `/ALL` must stage the driver files with `WININIT.INI` renames. `REBOOT=1` adds `/REBOOT` (a second SeaBIOS banner; on Win98 the staged copies gone). `VOODOO=1` plants markers under 3dfx's Glide names that must survive and a `Voodoo2` Run entry that must move to our key. On Win98 `/I 7` (MS-DOS mode) runs twice: the driver copied and the desktop PIF written both times, and Windows' own `dir` finds the PIF. `NO_NET=1`/`NO_USB=1` for images installed without them; `ISO=` tests another guest-tools ISO than the newest in `guest-tools/out`, such as the Flatpak's (`share/2ksbox/guest-tools` in its installed files) |
| `scripts/package-linux.sh` | stages the relocatable prefix and asks the staged launcher (`--paths`, its GTK 4 through `ldd`, and its window through `LAUNCHER_SHOT` on a private Broadway display), player (`--companions`, `ldd`), `qemu-img` and the AppStream/desktop files whether everything resolves inside it; `package` |
| `scripts/package-macos.sh` | the app: the dylib closure rewritten to `@rpath`, then every image the loader touches under `DYLD_PRINT_LIBRARIES=1` must be inside the app, for the player and for the launcher drawing its window (`LAUNCHER_SHOT`; AppKit, nothing deployed); `LSMinimumSystemVersion` measured, and every Mach-O's architecture checked; on Apple Silicon a Windows 11 on Arm machine made by the staged launcher runs its firmware under HVF in the staged aarch64 player (the hypervisor entitlement, our EDK2, the drivers disc); `package` on a Mac (`docs/build-macos.md` "The app"). `--x86_64` is the Intel app from `scripts/build.sh --x86_64`, checked the same way under Rosetta; `package-x86_64` |
| `scripts/package-flatpak.sh` | the manifests' pins against the checkout (submodule commits, QEMU's EDK2 and subprojects, the Windows-only drivers' source hash, every crates.io package of the four lock files in `cargo-sources.json`), the guest-tools ISO built with every driver folder, the offline Flatpak build against `org.gnome.Sdk` 51 from declared sources only (HEAD from git, the guest side built in the SDK; `docs/development.md` "Flatpak"), then the Wine add-on (`com._2ksbox._2ksbox.Wine`, Wine from source plus the executor's PE pair through the mingw SDK extension; `--no-wine` skips it), then the installed app's `--paths` and `--companions` in its sandbox, its window through `LAUNCHER_SHOT` on a Broadway display inside the sandbox (GTK 4 from the runtime), where the guest-tools ISO and the drivers disc must be there, `wine`, `wine-host` and `d3dpt-remote` must resolve under /app and the pair must start under the add-on's Wine and speak this checkout's `D3DPT_PROTO_VERSION` (an add-on left from an older build starts too), and the portal: `--reach` must report the portal Flatpak, a qcow2 made by the sandbox's `qemu-img`, moved out of the app's reach and exported through the document portal must be kept as that document (`--picked`) and take a snapshot and be read by the sandbox's `qemu-img` (patch 108), the new-machine form's notes (`--kvm`) must warn about no device with the app's own `--device=all`, and under `flatpak run --nodevice=all` must warn how to allow KVM and gamepads and show the drive row disabled with its warning; and the window grab goes to `~/.var/app/<id>`; `--flathub <tag>` writes the Flathub repositories' contents for a signed, pushed tag at HEAD and runs Flathub's linter on them and the last build's repository; `--local-remote` then offers the exported repository to your own installation as the remote `2ksbox-local`; regenerate `packaging/flatpak/cargo-sources.json` with `scripts/gen-flatpak-cargo-sources.sh` after any dependency change; `FLATPAK_BUILD_DIR` |
| `scripts/gen-icons.sh [--check]` | every icon size derived from `packaging/icon/2ksbox.png`, Windows' and Linux's from the monitor layer `packaging/icon/2ksbox.icon/Assets/monitor.png` (the PNGs in `packaging/icon/`, the `.ico`, the Store's logos in `packaging/windows/Assets/` and the manual's favicon, logo and front-page picture), the 1024 the App Store build needs when the master is that large (and no stale one when it is not), and the macOS set on Apple's icon grid (`packaging/icon/macos/`) the `.icns` is built from; `icons` |
| `scripts/package-windows.sh` | the Windows zip, all MSVC: no staged binary imports or names a mingw DLL (import tables, then names loaded at run time), then the staged launcher's `--paths`, `LAUNCHER_PACKAGED=1`'s library, the player's `--companions`, the display driver's host test through the staged executor on DXVK and on the system d3d9, `launcher.log`, a static C runtime in `2ksbox.exe`, the player, QEMU's embed DLL and `qemu-img`, `d3dpt_exec.dll`, `dxvk_d3d9.dll`, `dxvk_d3d11.dll` and `dxvk_dxgi.dll`, the launcher's window (`LAUNCHER_SHOT`, WinUI 3), the player booting a BIOS with `-netdev user` and the x86_64 player (Windows 11's) a q35 one, `--wizard-new` through the staged `qemu-img`, `wgl-probe`. Natively in MSYS2's MINGW64 shell, where the launcher is built, with Windows-only `PATH` and `LAUNCHER_DATA_DIR` in scratch, where the window and the system-d3d9 run fail the package; which is the only place it runs since the cross build was retired (`build-windows.md` "Packaging on Windows") |
| `scripts/package-msix.sh <staged> [--pfx …]` | the Windows package as an MSIX: `makeappx` validates the manifest and every path it names, and with `--pfx` the package is signed for a sideload; on Linux the layout only (`build-windows.md` "The Store package"). `package-windows.sh`'s checks also run the staged launcher with `LAUNCHER_PACKAGED=1`, and its `settings` line must be `(package storage)`, which an uninstall deletes |
| `scripts/win-sideload.ps1 [<msix>] [-Check\|-NoInstall\|-Remove]` | on the PC: certificate, trust (one UAC prompt), sign, install. With `-Check`, the installed launcher's `--diagnose` run with package identity must write its `settings <LocalState> (package storage)` line into the `launcher.log` in its package's `LocalState`; the real answer to "where does a Store install keep its settings" |
| `appcert.exe test -appxpackagepath <signed msix> -reportoutputpath <xml>` | the Windows App Certification Kit on the sideload's signed copy: the checks Store certification runs. `OVERALL_RESULT` must be `PASS` (a WARNING also certifies; the DPI one was fixed by the executables' manifest); the two optional tests that fail by the package's nature are named in `build-windows.md` "The Store package" |
| `LAUNCHER_SHOT=<png> launcher-mitsuami` | the mitsuami launcher (M19) opens its window with its toolkit found and photographs the content; `LAUNCHER_SCREEN` picks a window and what it opens on (the table in the track doc), and the create and saveprofile runs must print `saved`; `LAUNCHER_PICK=<label>=<path>` answers the named path field's dialog and prints the dialog it would have opened (its start folder and filters); on Linux under `gtk4-broadwayd` (`GDK_BACKEND=broadway`), the recipe in `tracks/m19-mitsuami-launcher.md`. `scripts/test.sh`'s `mitsuami` check drives seven of these |
| `tools/rfb-shot.py <port> <png>` | one frame of a local VNC server: the whole KDE window, sidebar included, on Qt's VNC platform, where `LAUNCHER_SHOT` sees only the content (GTK: Broadway's web page) |
| `tools/gpl-scan.py`, `tools/third-party-notices.py` | GPL-2.0-only QEMU files (after a QEMU bump, ADR-010). `third-party-notices.py list --write THIRD-PARTY-NOTICES.md` regenerates the crate listing; its `stage` is the packagers' `licenses/`, and fails on a licence text that is missing |

## Games and benchmarks

Local only; each works on a raw copy or overlay of an image.

| Tool | Runs |
|---|---|
| `tools/win98-game-test.sh <image> <name>` | a game on the Win98 driver: `GUEST_CMD=` as `C:\RUN.BAT` started by WIN.INI `run=` (a DOS game needs `cd` first; a second Windows program needs `start /w` before the first), `CDS=`, `SHOTS=`, `KEYS=`/`CLICKS=`, `JIGGLE=1`, `DUMP_EVERY=`/`TRACE=1`, `VGA=cirrus`, `STAGE=`, `PULL=`, `TEXT_AT=`, `UNTIL=` (end the run when COM1 prints it; `RUN_SECS` is then the cap), `EXTRA=`, `MUSIC=gm\|mt32\|none`, `NO_DRIVER=1`. **`PLAYER=1`** runs it in the player (`player-mitsuami`, `PLAYER_BIN=` another), the only way to run an OpenGL title (frames every `PLAYER_SHOT_EVERY`). It builds the machine `launcherx --print-args` gives, sound card included (Total Annihilation quits without one, which reads like a driver failure); with a `voodoo2` it waits out 3dfx's login helper (`V2START.LOG`, `VOODOO_WAIT=`). Ends with the power button; a machine that ignores it gets `OUT/hang.txt` (`info registers` twice, `info pic`/`lapic`). With `EXTRA=-perfmap` delete `/tmp/perf-<pid>.map` afterwards (it grows by gigabytes) |
| `tools/w98-3dmark.sh <name> [perf\|whole]` | 3DMark 99 end to end; `tests.txt` (`tools/w98-3dmark-tests.py`) places every rate line by the test on screen (read a test's rate there only); `whole` + `tools/tcg-perf-cut.py`, `JIT_SNAPS=`, `PAGES=` + `tools/tcg-form-weights.py`, `QEMU_TCG_OPTS=`, `TABLET=0` |
| `tools/w98-mp2.sh <name> [perf\|dwarf]` | Max Payne 2 in `base98-br`'s hospital corridor from the user's save, uncapped (`CAP=1` keeps the vertical blank): the driver's benchmark (track M17). `rates.txt` from `tools/ddi-rate.py` (the level's frames/s, readback and executor time; with `D3DPT_DDI_FLUSH_AB=n` the within-run A/B by adjacent periods), `cpu.txt` per QEMU thread; `perf` adds `tools/guest-code-owner.py` (the vCPU by host library and by guest module), `dwarf` a call-graph profile for the executor's inclusive costs. Refuses to start beside another QEMU |
| `tools/w98-3dmark2001.sh <name>` | 3DMark2001 SE's Benchmark and its detail pages (`details-NN.png`); `CPU=pentium3,x87-pc64-as-53=on` the inexact switch's A/B; runs on Windows too (QMP through the per-run port `win98-game-test.sh` writes to `qmp.addr`), with `TDM_EXE=3DMARK~1.EXE` on the PC's `base98-br` |
| `tools/w98-blood.sh <name>` (+ `w98-blood-fps.py`) | Blood in a DOS box, fps from VBE page flips (`FRESH=1` each run) |
| `tools/w98-moto.sh <name>` | Moto Racer into a practice race by screendump classifier (`tools/motoracer-state.py`); `SOFT=1` software renderer, uncapped with `EXTRA='-global d3dpt-vga.ddflags=32768'` |
| `tools/w98-quake2.sh <name>` | Quake II's software timedemo, `fps.txt` from `QCONSOLE.LOG` |
| `tools/xp-motoracer.sh install\|play\|vm\|stop <image>` | Moto Racer on the XP driver (DX3 path): installer, then menus by `motoracer-state.py` into a race |
| `tools/xp-moto-race.sh <image> <name> [qemu]` | the M9 game oracle's fps; `RACE_SAMPLE=`, `RACE_MEMSAVE=` (for `smc-diff.py`), `RACE_DELAY=`, `FPS_RATE=`, `PERFMAP=0`; `RACE_BRAKE=1` (throttle and brake apart), `RACE_WATCH=<s>` / `RACE_CYCLE=A:B` / `RACE_TRACE=1` (`moto-watch.py`), `RACE_STAGE=demo` (the attract demo, no menus) |
| `tools/win11-dwm-leak-test.py [machine]` | DWM keeping the shared surfaces it opened (track M25, "DWM keeps the surfaces it opened"): on a copy of a Windows 11 machine on our adapter, the guest-tools disc's WDDM driver installed and its lifetime switches on (elevated, UAC clicked), Notepad and the "Create a user" page opened and closed, `D3DGAME9` run windowed (the Direct3D 9 driver), DWM restarted; the executor's orphans (`D3DPT_D11_LIVE=1`) at each phase; PASS when none is left, else which case the `life` lines show. `W11_PASSWORD`, `INSTALL=0`, `ROUNDS`, `DIALOGS`, `D3D9ROUNDS`; mtools; ~15 min; macOS and Windows (there mtools from MSYS2's `mingw64\bin` on PATH); not in the suite |
| `tools/xp-vicecity.sh play\|vm\|attach\|stop <image>` | GTA Vice City on the DX8 DDI into the city, `rates.txt` from `ddi:` lines; `DDFLAGS=` for the A/B, `NO_KVM=1`; the game's frame limiter must be off |
| `tools/xp-fifa-match.sh kvm\|tcg <image>` | FIFA 2000 into a match and a keyboard test (Esc's pause menu is the pass); `EXEC=wine` |
| `tools/xp-fifa2000.bat`, `tools/xp-maxpayne.bat`, `tools/xp-vicecity.bat` | batch files for `xp-driver-test.sh bat`: FIFA 2000, Max Payne and Vice City on the HAL with no wrapper DLL |
| `tools/xp-diablo.sh install\|play <image>` | Diablo on 8 bpp palettized modes into Tristram |
| `scripts/win-voodoo-ab.sh <prop=value>` | on Windows, `base98-br` in the player with one Voodoo 2 property changed (`ramfifo=off`, `recompiler=off`, `threads=1`; `vga:` for the adapter's, `no-voodoo` for no card), for an A/B the launcher has no switch for |

## Other tools

`tools/tpm-qtest.py [qemu-system-x86_64]` (the `tpm-qtest` host check;
patch 75, M20 step 2): the libtpms TPM backend with no guest. QEMU runs
under `-accel qtest` and the script is the CPU, sending raw TPM 2.0
commands through `tpm-crb`'s registers as QEMU's `tests/qtest/tpm-util.c`
does. A fresh TPM (Startup, GetRandom, a PCR extend checked against
SHA-256 computed in Python, an NV index), a second QEMU on the same state
file (the index survives, the PCR is reset), and a savevm / loadvm round
trip (PCR and index come back, and a third QEMU reads the snapshot's
index from the file). `OUT=`. On a Mac, which builds no x86_64 QEMU,
`scripts/test.sh` runs it on `qemu-system-i386`, whose q35 has the same
`tpm-crb`; on Windows on the MSVC build's `qemu-system-i386.exe`, the one
with the TPM. It talks to QEMU over `qemuhost.py`'s addresses (loopback
TCP on Windows).

`tools/win11-boot-prompt-test.sh [iso]` (M20): a new Windows 11 on Arm
machine starts setup from its disc with nobody at the keyboard. Makes
the machine with `launcherx` in `build/w11p` and runs the aarch64
player on its `--print-args` twice (the window opens): with an empty
drive until the firmware starts the EFI shell, which leaves the disc
after the shell in the variables' boot order, as a user's first start
does; then with the ISO inserted (`--drive insert`), where the firmware
must start the disc and never the shell, the player must answer the
disc's "Press any key" (`[boot]` in its log), and setup's screen must
fill a QMP screendump within two minutes (`build/w11p/setup.png`),
with the drivers disc in: setup on the machine's one screen, which a
driver of setup's taking the card blanks (viogpudo did, 2026-10-23).
About 1.5 minutes. Needs Microsoft's Arm64 ISO (`$W11_ISO`, or
`~/Downloads/Windows11_Client_arm64_*.iso`); Apple Silicon only for now.
The guest stage's `win11-boot-prompt`, which skips without the ISO.


`tools/win11-frames-test.py [machine-dir]` (M22): Windows 11 on Arm's
desktop in whole frames at the guest's pace. An installed launcher
machine (default the library's `win11`; `WIN11_FRAMES_MACHINE` in
`test.sh`) runs in `player-mitsuami` on a copy in `OUT=build/w11f`: a
qcow2 overlay of its disk, copies of its firmware variables and TPM
state, no disc, no network, `launcherx --print-args`' own arguments. It
logs in with `W11_PASSWORD` (required; empty for an account with none)
and runs `drag.ps1` from a FAT disk on USB: 15 s of idle desktop, then a
borderless magenta window dragged sideways for 20 s. The host counts the
frames the player publishes (`PLAYER_REFRESH_LOG`'s 100-frame counter)
and dumps virtio-gpu's surface over QMP during the drag. PASS: no dump of
the moving window is torn (its left edge one column from top to bottom;
the first three torn ones are kept as `torn-*.ppm`), at least 10 dumps
caught it, and at least 50 frames a second were published while it moved
(the player shows each guest flush, embed v12; the refresh tick alone
held it to ~44). Then, with the guest idle, the player's own frame (a
`PLAYER_SHOT_EVERY=600` shot of the texture it uploads into, read through
`sips`) must match virtio-gpu's surface within 0.5 % of its pixels: the
player uploads only what changed, so a missed rectangle would stay stale
(`shown.bmp` and `surface.ppm` are kept). Shots are rare on purpose: each
is a whole frame PNG-encoded on the player's main thread, which stalls
the picture (one a second took half of it). The idle rate and the
player's CPU per phase are printed, not judged. `PLAYER_FLUSH=0` in the
environment is the A/B; `PLAYER=` another player binary (an aarch64 one
needs the hypervisor entitlement: a bare `cargo build` drops it). About 4
minutes; the window opens.

`tools/clipboard-win11-test.sh [base]` (M23 steps 4-6): the clipboard
and the shared folder between the host and Windows 11, end to end, the
way a user gets them: on a Mac Windows 11 on Arm (base `build/w11d`), on
Linux x64 Windows 11 under KVM (base `/mnt/data2/david/w11`). The
machine runs in that processor's player itself (`tools/player-as-qemu.sh` as `win11-spike.py`'s `QEMU=`,
`PLAYER_OPTS=--share <dir>` as the launcher passes it, `CLIPBOARD=1`
adding `qemu-vdagent` and the virtio-serial port); its window opens.
`tools/win11-spike/clip.ps1` runs the drivers disc's
`2ksbox\install.ps1`. Checks: the agent's tasks, text on the host's
clipboard at boot in the guest, text the guest sets on the host
(`pbpaste`, `wl-paste` or `xclip`), a second host text in the guest, the
share mapped by `--map` and a host file read through it. The host's
clipboard is the user's: its text is saved and put back. About 5
minutes. Needs the player and the drivers disc for the processor
(`scripts/build-virtio-win.sh`, which builds the agent).

`tools/smb-try.sh <folder> [build/w11d]` (M23): the shared folder by
hand before the launcher has the setting. Windows 11 on Arm in the
aarch64 player, on the launcher's board, booted from a fresh overlay in
`build/w11s`, with `<folder>` at `\\10.0.2.4\host` (user `smb`, password
`smb`). smbserve's log is `build/w11s/smb.log`.

`tools/smb-win11-test.sh [build/w11d]` (M23 step 3): the shared folder
under Windows 11 on Arm's own use, on a fresh overlay of an installed
spike machine in `OUT=build/w11s`. smbserve serves a host tree with
awkward names and a 3000-file folder, and adds a file every 3 s for the
change-notification item. `tools/win11-spike/smb-explorer.ps1` (run as
`main.ps1` under `stub.ps1`) copies through Explorer's engine both ways,
times 512 MB, hashes 512 MB through the share twice (the lease's cache),
checks that a cached read sees another open's write and the host's
rewrite of `live.txt`, edits in place, watches the folder, and opens Explorer on
the share for `shots/desktop-hvf.png`. The host then checks the guest's
upload and lists what the server refused. About 10 minutes; macOS on
Apple Silicon only so far. `PROBE_PS1=` runs another guest script
(`smb-open.ps1`: Notepad and Paint on files of the share;
`smb-unc.ps1`: the share used by its `\\10.0.2.4\host` path, as typed
into Explorer), and `SEED=<folder>` copies a folder's files into the share
first.

`tools/win11-spike.py boot` with `SMB=<socket> PROBE=1
PROBE_PS1=tools/win11-spike/smb.ps1 NET=1 ARCH=aarch64` (M23 step 2): the
guest's `10.0.2.4:445` reaches `smbserve --unix <socket>` through QEMU
patch 79, and `smb.ps1`, elevated on the desktop, maps
`\\10.0.2.4\host` as `smb` / `smb`, reports `Get-SmbConnection`'s
dialect and signing, lists, reads, writes, copies `notepad.exe` and
compares hashes, then makes, renames and removes a folder. Run it on a
scratch overlay of an installed machine (`OUT=build/w11s`, a qcow2 on
`build/w11d`'s disk with copies of its `vars.fd` and `tpm.permall`).

`tools/win11-spike.py install <iso>` / `boot` (M20 step 1): stock
Windows 11 on our `qemu-system-x86_64` with q35, the secure EDK2 and a
swtpm TPM. `install` runs setup from `tools/win11-spike/autounattend.xml`
(one click on the product key page) and `spike.ps1` reports the build,
firmware, TPM and Secure Boot on COM1; `boot` times power-on to the
desktop and ends with the power button. `ACCEL=tcg`, `OUT=`, `SMP=`,
`MEM=`, `VNC=`, `SHOT=`, `SETTLE=`; needs `swtpm`, `xorriso`, `7z`.
`ARCH=aarch64` (M20 step 4) is Windows 11 on Arm from Microsoft's Arm64
ISO on `qemu-system-aarch64`'s `virt` board under HVF, the launcher's
machine: our EDK2 (`scripts/build-edk2.sh`; `FW_ARM=edk2` for QEMU's,
which needs `SB_BYPASS=1`), the disk and CDs on AHCI, `tpm-tis-device`
with the libtpms TPM, `ramfb`, HD Audio. Windows does not make the
board's PL011 a COM port, so the guest also writes its lines to a FAT
disk on USB (`OUT/report.img`), which the script reads with mtools;
`PROBE=1` on `boot` runs `tools/win11-spike/probe.ps1` from it elevated
(the TPM through `tpmtool` and WMI, every storage, display, sound and
USB device, the network adapters and addresses, the driver store, the
volumes). `LANG_ISO=en-US` stands in for `7z`. `NET=1` adds a network
card (`virtio-net` on aarch64, whose driver comes from the drivers disc,
`e1000e` on x86_64). The drivers disc,
`build/virtio-win/2ksbox-drivers-<arm64|x64>.iso`, is attached when it
exists (`DRIVERS=` for none), and `PROBE=1` works on x86_64 too, with
the same REPORT disk; `GPU=virtio-gpu-pci` swaps ramfb for
virtio-gpu. The firmware comes from `qemu/pc-bios` on both, as the
launcher's does.

`tools/bmpdiff.py` (frame diffs with masks and budgets),
`tools/ipc-latency-spike.c` (ADR-010's process-boundary numbers),
`tools/upload-server.py [dir] [port]` (getting files off the rig: one plain upload form on port 8000, files into `dir`, nothing overwritten; it prints the LAN address to open).
