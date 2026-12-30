# 0. Status and how to resume (updated 2026-12-27)

The handoff for a new session: the tracks and what each owns, where each
area stands, the everyday commands, open threads, next steps and the
gotchas that cost a day each. Current state only; a fixed thing moves to
its design doc and the commit log. Decisions are in doc 10, the
milestone plan in doc 08, test tools in `docs/testing.md`, build stages,
player options and logs in `docs/development.md`.

## Tracks (pick one per session)

Work runs as parallel tracks, one session each. Each track doc has its
scope, owned files, state, test loop and ordered next steps. This table
is the index.

| Track | Doc | Owns | State · next |
|---|---|---|---|
| **M4** paravirtual Direct3D device | `tracks/m4-d3d-device.md` | `d3dpt/exec/`, `scripts/test.sh`, doc 14 | Done; its guest DLLs and SysBus device retired by M16 step 7 (2026-09-27). The executor and its host harness stay |
| **M5** CD-ROM backend | `tracks/m5-cdrom-backend.md` | `libdisc/`, patches 50–59, `tools/atapi-guest-test.py`, `guest-tools/src/cdtest.c`, docs 05, 17 | Done (steps 1–8); cue sheets with OGG / FLAC / MP3 audio tracks, as GOG's CD games ship them (2026-11-24, `audio.rs`, doc 17 §2.3) · FIFA 2002's no-match, a second SafeDisc 2 title, SecuROM, multisession, CHD |
| **M5g** a host folder as a CD (`isodir:`) | `tracks/m5-dirdisc.md` | `libdisc/src/isodir.rs`, `libdisc/qemu/cdimage.c` | Done |
| **M5h** the host's own optical drive (`hostcd:`) | `tracks/m5-hostcd.md` | `libdisc/src/drive.rs`, the `hostcd` driver in `libdisc/qemu/cdimage.c`, `launcher-core/src/host_drive.rs`, `Machine::host_drive` | Opened 2026-11-23 on `track/m5-hostcd`, squash-merged to main 2026-12-03 and continuing there: on Linux a real drive is a second CD-ROM in the guest, beside the shelf's (the machine's Real CD/DVD drive setting; the model from the drive's TOC, sectors through `SG_IO`; the Moto Racer CD matches its `.mds`), and a disc taken out of the drive reaches the guest as its tray opening (`hostcd` check); since 2026-11-26 every read of the drive is off QEMU's main loop (CD audio through a read-ahead thread, data through patch 104), which froze the machine for seconds with each seek · Age of Mythology's SafeDisc 2 passes from the live drive on XP (2026-11-30); its card check needs the guest tools' new GAMEFIX; The Titans' blue screen on XP was the display driver's colour pointer at 16 bpp, and its crash at start on Win98 a fault inside an x87 slow block resuming at the wrong instruction (QEMU patch 105), both fixed; its pointer was hidden by the adapter's flip rule on both (now only Windows' own shapes hide behind a flip chain, doc 15); on Hyprland at a fractional scale the seamless pointer is the display scale too big (a Hyprland/GTK issue, doc 03, left as it is); Master of Olympus: Zeus (SecuROM 4) froze on Windows 98 because TCG checked no segment limit and Windows 9x's null page is one (QEMU patch 106; patch 107 the drive's MODE SELECT(6)), and its 9x check found the disc only with the real drive the first CD drive (the machine's new Real drive first, `host_drive_first`); Zeus and Diablo II play from their original CDs on Win98 (user, 2026-12-02); the rip tool (`2ksbox-rip`) parked · macOS reads the drive (2026-12-03, the App Store build too: the sandbox lets the disc's node through; the CD driver's `DKIOCCDREAD` on the disc's raw node, no root or unmount; the drive named by model; `discx info`/`scan` clean on the Air; the user's run works, an audio CD and a sandboxed app included) · a disc put in by hand, a guest playing from it, TestFlight with the drive, Windows hosts |
| **M6** launcher and packaging | `tracks/m6-launcher.md` | `launcher-core/`, `launcher-capi/`, `shader-chain/`, `scripts/package-*.sh`, doc 07 | Shipped (the front end is M19's since 2026-10-02, ADR-023), continues on `main`; the AppImage and an installer dropped (ADR-028); Flathub revived 2026-11-29 (user) on `track/m6-flathub` (worktree `.claude/worktrees/parallel`): the Flatpak built from declared sources only, GNOME 51, the app and the Wine add-on, `--device=all`; the shelf unpacks a game's installer (GOG's) on the host into a folder disc (2026-11-23, `installer.rs`, doc 07) · a snapshot from the player (its menus have pause, the disc and the shader since M22), thumbnails, bundle import/export, `CDSHELF.EXE`'s Win98 run |
| **M7** XP display driver | `tracks/m7-display-driver.md` | `d3dpt/hw/d3dpt_vga.c`, `d3dpt/hw/d3dpt_exec_load.[ch]`, `d3dpt/d3dpt_fb.h`, `d3dpt/exec/d3dpt_exec_ddi.cpp`, `guest-tools/src/d3dptvid/nt/`, `tools/xp-*.sh`, `tools/d3dpt-dp2-test.cpp`, doc 15 | Done through protocol v13 · a title for each probe-only DX8 feature, more 8 bpp titles, a driver stage in `scripts/test.sh` |
| **M8** x87 / SSE fast paths | `tracks/m8-tcg-fastpaths.md` | patches 05, 06, 11, 12, `tools/x87-*`, `tools/sse-guest-test.py`, docs 13, 16 | Done · a real Direct3D workload with and without `*-fast=off` |
| **M9** TCG on Apple Silicon | `tracks/m9-tcg-aarch64.md` | `tools/tcg-profile.*`, `tools/tcg-hot.py`, the TCG patches from 13 on | Done; optimization closed by user decision (2026-09-12); the game tests uncapped on the Air in doc 22 §6.2 (2026-09-16) · binary32 at PC=24 slower than PC=53 on aarch64, not profiled |
| **M10** Win98 display driver | `tracks/m10-win98-driver.md` | `guest-tools/src/d3dptvid/core/` and `w9x/`, `guest-tools/build-driver*.sh`, `setup.c`'s 9x role, `tools/win98-*.sh`, doc 19, ADR-012 | Active; steps 0–4 done, step 5 (real titles) under way; Age of Empires' intro videos froze Win98 until the DCI primary became a flat pointer (2026-10-11, doc 19 §46, `gdiprobe.exe`'s DCI case) · the ACPI standby resume, the HAL's `cmd_lock` after a fault (§36, accepted for v1) |
| **M11** Windows host | `tracks/m11-windows-host.md` | `packaging/windows/`, `build-windows.sh`, `package-windows.sh`, `package-msix.sh`, `win-run.sh`, `embed/mglcntx_embed.c`'s WGL half, `build-windows.md` | Done; Windows builds natively in MSYS2 (ADR-026), driven from PowerShell by `scripts\win.ps1`, the package is all MSVC, runs guests on the user's PC and packs as a Store MSIX (Partner Center's identity, certified 2026-10-17; an installer dropped, ADR-028) · Moto Racer's speed there, live control over AF_UNIX, the Store submission (the user's), zero-copy frames |
| **M12** music | `tracks/m12-music.md` | `libsynth/`, patches 60–61, 109–110, `soundfonts/`, `bundle::Sound` / `Music`, `tools/midi-guest-test.py`, doc 20 | All stages landed; the PC speaker since 2026-12-26 (tones, sampled speech, the data bit; doc 20 §5.4) · capture Win98's failing MIDI run, a host MIDI port |
| **M13** gamepads | `tracks/m13-gamepads.md` | `player-core/src/pad.rs`, `gamepad/`, patches 26–27, `bundle::Pad`, `tools/pad-guest-test.py` | Done · a real controller on the key mapping, the USB pad on Win98 FE / Me |
| **M14** Voodoo 2 device | `tracks/m14-voodoo2.md` | `voodoo/`, patch 62 and the Voodoo patches after it, `tools/voodoo-guest-test.py`, `scripts/sync-86box-voodoo.sh`, doc 21 | Active on `main`; the Air done 2026-10-04 (Quake II 147.9 fps, UT 39.9, as on Linux) · a second Glide game after one has quit, a client left on a dead ring, DxDiag's Direct3D 7 `GetDC`, the Windows build (no run on the MSVC QEMU), Diablo II measured, patches 64 and 71 upstream |
| **M15** Direct3D executor on Wine | `tracks/m15-wine-executor.md` | `d3dpt/exec/d3dpt_exec_host.c`, `d3dpt_exec_remote.c`, `d3dpt_remote.h`, the loader's library choice, `build-d3dpt-exec.sh --wine`, `player-core/src/companions.rs`, `launcher-core/src/host_gpu.rs` | Steps 1–7 done: the community app passed on a real macOS 15, WineD3D-in-guest was removed, and the Flatpak's Wine add-on `com._2ksbox._2ksbox.Wine` was built and checked in the sandbox (2026-09-23) · a game through the add-on on a below-floor host; the spike's host tests on the rig's Linux Wine |
| **M16** DirectX 9 driver, no custom DLLs | `tracks/m16-dx9-ddi.md` | the DX9 DDI in `guest-tools/src/d3dptvid/` (with M10 / M7's files), its decoder cases in `d3dpt/exec/d3dpt_exec_ddi.cpp`, the Wine test suites' build, runner and baselines, doc 15's DX9 section | Closed 2026-09-27 (user), steps 0–7: XP's and Win98's own `d3d9.dll` / `d3d8.dll` run on the driver with SM3 (protocol v21), Wine's d3d8 / d3d9 suites run whole on both against the rig's baselines, the DXVK patches (`patches/dxvk/10`-`14`) landed, the Direct3D DLLs and the SysBus `-device d3dpt` are gone; Max Payne 2, Vice City, 3DMark2001 SE and Crimson Skies play on Win98; depth textures claimed since 2026-10-19 (M25's change to the core's format list), a game's hardware shadows run on XP; since 2026-10-24 without wrap or mips, as NVIDIA's (Wine's d3d9 device test crashed on Win98, whose runtime refuses a depth texture without DEPTHSTENCIL as the rig's does; doc 15) · left open: the OpenGL ICD (step 8; `OPENGL32.DLL` stays per game, user: not worth it for now), vertex texture fetch in a title (the path checked on XP and Win98 by D3DFEAT9's row F since 2026-10-21), a game's depth-texture shadows on Win98 (the path checked on XP and Win98 by D3DFEAT9's row G since 2026-10-22) |
| **M17** the driver's speed, on Max Payne 2 | `tracks/m17-driver-perf.md` | `tools/w98-mp2.sh`, `tools/ddi-rate.py`, `tools/guest-code-owner.py`; the executor's and the 9x HAL's hot paths (with M7 / M10's files) | Closed 2026-09-27 (user). The vCPU is the limit; ours is ~12 % of it. A texel mean computed on every texture bind for a trace line (7.3 % of the vCPU) is gone, and a flush hint lets the GPU start before the readback (+4.7 %, within one run) · left: host vertex buffers for the draws, one HAL walk instead of two, the readback |
| **M18** Windows 7, and Aero on it | `tracks/m18-win7.md` | the NT driver's Windows 7 paths (with M7's files), `guest-tools/src/d3dptvid/wddm/`, `guest-tools/build-wddm.cmd`, `guest-tools/src/setup.manifest`, `tools/win7-aero-test.sh`, the Windows 7 half of `tools/xp-driver-test.sh` | Steps 1 and 2 on `main`; each stretch is a `track/m18-*` branch, merged and deleted. The XP-model driver runs on 32-bit Windows 7, and the WDDM driver (kernel + Direct3D 9 user-mode driver; with `irq=on`, register sets v6 to v8 put the vertical blank and fences on the device's interrupt and keep the pointer on under DWM) gives Aero, with every test program exact under composition. SETUP installs it and turns Aero on (`CompositionPolicy=2`); the launcher has a Windows 7 family; a fresh install reaches Aero with SETUP and one restart (`win7-aero` check, `WIN7_ISO`). Built on the PC with the EWDK 10.0.19041 (`build-windows.sh wddm`, `--publish`); Linux and macOS fetch it (`scripts/windows-drivers.sh`); since 2026-10-20 Windows 7 also gets M25's `d3dpt11.dll` (Direct3D 10 / 11 programs at 10_1), its DWM staying on Direct3D 9's driver (dxdiag rates the 32-bit kernel driver WDDM 1.0) · step 6's loose ends (32-bit indices and full-screen flips landed with M20 in the shared user-mode driver, unchecked on Windows 7), timeout recovery, a WDDM 1.1 kernel driver for Windows 7 (M25) |
| **M19** the launcher on mitsuami | `tracks/m19-mitsuami-launcher.md` | `launcher-mitsuami/`, ADR-023 | The only launcher since 2026-10-02 (AppKit, WinUI 3, GTK 4, Kirigami with `kde`); every packager ships it as `2ksbox` and checks its window (`LAUNCHER_SHOT`); mitsuami 2.7.0 from crates.io (since 2026-12-27; 2.6.0 from 2026-12-20, with `win32-fallback`: the Win32 controls where the Windows App Runtime is missing; 2.5.4 from 2026-12-10, 2.5.3 from 2026-12-07, 2.5.2 from 2026-12-05, 2.5.1 from 2026-11-24, 2.5.0 from 2026-11-20, 1.3.6 from 2026-10-20; crates.io since 2026-10-16, user; a git `rev` before); on macOS and GTK the machines are the window's sidebar (subtitle, menu, double-click, 250 wide; none in an empty library, whose window opens that much wider and gives the width back to the sidebar with the first machine), the toolbar Start and a group of the machine's Settings / Discs / Snapshots / Clone icons, New and the two libraries in File (GTK's primary menu, in the sidebar's header bar), on Windows (2026-10-11, user) no toolbar buttons but File, Machine and Help as a menu bar in the title bar before the title, as the player's, on KDE (2026-10-11, user) the same menus behind the drawer's button at the toolbar's start, New / Shelf / Shaders buttons at its end; the snapshots and shader profile tables edge to edge at their windows' top, and the details, those tables and the settings window's page scroll under the macOS 26 title bar; the disc shelf's drive and Library heading and About's header stay in the macOS title bar's glass, what's under them scrolling blurred to a hard edge (mitsuami's `header` and `header_edge`, 2026-10-11, user); the Flatpak's KDE add-on (2026-10-04) removed on 2026-12-04 (user) · the macOS floor with the AppKit launcher |
| **M20** Windows 11 | `tracks/m20-win11.md` | patches 75–77 and `tpm/qemu/` (the libtpms TPM backend), libcrypto and libtpms in `build-deps.sh`, the x86_64 and aarch64 players (`--features qemu-x86_64` / `qemu-aarch64`), `scripts/build-edk2.sh` and `patches/edk2/`, `scripts/build-virtio-win.sh`, `Family::Win11` and `bundle::Arch` in `launcher-core` (with M6), `tools/tpm-qtest.py`, `tools/win11-spike.py` | Resumed 2026-10-10 (user; on hold the day before), its video driver on hold again that day and carried on by M25 (2026-10-16), all of it on `main` (ADR-024; step 5 merged from `track/m20-wddm`, then deleted). Stock Windows 11 installs with no bypass, its TPM 2.0 in QEMU's process (`-tpmdev libtpms`); x64 under KVM on Linux through `2ksbox-player-x86_64`, Windows 11 on Arm under HVF on the Air (`virt` board, our EDK2, virtio-win's ARM64 drivers disc, viogpudo once installed). A new machine starts setup from its disc by itself (2026-10-07): the disk and the drive carry `bootindex`, and the player answers the disc's "Press any key" from the firmware's serial console (`player-core/src/boot_prompt.rs`, `tools/win11-boot-prompt-test.sh`). The Linux tarball and Flatpak ship the x64 player, the macOS app Windows 11 on Arm (hypervisor entitlement); the Windows zip and MSIX carry the x64 player too (the packager boots it to its BIOS). On a Windows host (2026-10-09) the launcher makes the same x64 Windows 11 under WHPX: the libtpms TPM in the MSVC QEMU (patches 88, 89; OpenSSL and libtpms in `build-deps.sh`'s MSVC set), the clipboard's `qemu-vdagent` (spice-protocol there too), our OVMF with Secure Boot and no SMM, which WHPX lacks (`build-edk2.sh x86_64`, built natively with Visual Studio 2022; `patches/edk2/03`), and a guest's own restart working under WHPX (patch 87, `WHvResetPartition`); step 5: M18's WDDM driver on x64, test signed: it loads on build 26100 under WHPX on the PC and DWM composes through it (the player follows our adapter); the shared-target blits (protocol v23), the leaked host contexts and the device churn are fixed; since protocol v24 and driver 0.3.17 (2026-10-09) the taskbar, the tray, window captions and WinUI 3 apps (File Explorer, Notepad) draw as on Basic Display: the first blit into a fresh target kept, ColorFill and system-memory uploads into shared targets on the host, and feature level 9_3 (32-bit DRAW8 indices, the 9_2 caps and formats; `tools/wddm-probe.cpp`); driver 0.3.25 adds the 32-bit user-mode driver for WoW64 (D3DGAME9 32-bit: frame 300 pixel-identical to native DXVK) and flips that wait for the vertical blank (a full-screen game runs through DWM); register set v9's host-side VRAM fill and copy take the paging fills, transfers and present blits off the guest's CPU (uncached under WHPX): windowed D3DGAME9 from ~29 to ~54 frames a second; 2026-10-10 (M24's lessons): DWM had ignored our blank while Basic Display's screen was extended, so the guest agent makes d3dpt-vga's screen the only one, the device's blank follows the host screen's (`host-vblank`, DWM at 13.88 ms on the PC's 144 Hz screen) and each flip is pushed to the player (`flip-push`; the user: "smoother"); then the old artifacts (a hovered menu lost its other rows, window shadows darkened, Explorer flickered): the executor lost the guest's scissor whenever it bound target 0 again (`Ctx::scissor`), and the TDRs: a preemption left out a flip held for the vertical blank (driver 0.3.32); found with the executor's surface log (`D3DPT_SURF_LOG`, doc 15); WHPX resets no longer leave a dead VM (patch 92 sizes the xsave read; the player's Reset runs a paused machine); Explorer's XAML, which never composed in about two of three windows on Direct3D 9, draws since DWM composes through M25's Direct3D 11 driver (WDDM 1.2, 2026-10-17); a big desktop under WHPX (2026-10-23; the user: choppier with the window on a 4K screen) composes at 3840x2160 as at 1920x1080 (DwmFlush p95 18.3 ms, against 26 ms and a 108 ms stall): QEMU patch 99 gives WHPX a real dirty log (every refresh had redrawn the whole frame) and a pushed flip carries only its changed rows (doc 15) · an install through the launcher end to end on the PC, App Review of the hypervisor entitlement (TestFlight runs Windows 11 on Arm since 2026-10-18), `FRAMES` on the host's blank for 98 / XP (the desktop follows the window on our adapter since 2026-10-22: register set v12, the agent applying the driver's custom mode, doc 15) |
| **M21** QEMU 9.2 to 11.1 | `tracks/m21-qemu-upgrade.md` | the `qemu` submodule pin, `scripts/prepare-qemu.sh`, `scripts/configure-qemu.sh`, `patches/qemu/`, the qemu-3dfx port | Merged to `main` 2026-10-02 (11.1.4 since 2026-12-28; the XP and Win98 checks run on the Mac too, `testing.md` "On a Mac"): QEMU 11.1.2, qemu-3dfx's OpenGL half ported (`patches/qemu-3dfx/`), every TCG patch ported and bit-exact, game A/Bs at or above 9.2. Step 4: Windows (WHPX back for era machines, patch 84) and the Mac (patch 82: Windows 11 on Arm under HVF; App Store, community and Intel apps pass) done; old bundles keep `pc-i440fx-9.2`; the Linux tarball and the Flatpak pass on 11.1 (2026-10-04) · doc 22's numbers, the user's hand test |
| **M22** the player on mitsuami | `tracks/m22-mitsuami-player.md` | `player-core/` (with M2's and M13's files in it), `player-mitsuami/`, `tools/player-mitsuami-test.sh`, ADR-025 | On `main`. Everything but the window is `player-core`, which `player-mitsuami/` drives. The only player since 2026-10-24, when the winit one (`player/`) was removed with `test.sh` and the tools moved to it (user; step 6); every package's since 2026-10-07 (Windows since 2026-10-03, MSVC, Direct3D 12 present). Checked headless on sway and by hand on Windows. Windows 11 on Arm's desktop (2026-10-08, step 7): the player shows each guest flush (embed v12 `on_flush`), and QEMU patch 86's `sync-ctrl` copies each viogpudo present before the guest draws the next (the user: less choppy); `win11-frames` checks whole frames; each machine's window size is remembered (`--window-state`), which a Windows 11 guest's resolution follows; x64 Windows 11 runs viogpudo too (one `virtio-vga` since 2026-10-22, the driver from its drivers disc, doc 06); a Disc menu (Machine > Disc since 2026-10-20) over the machine's drive and the shared shelf, Machine > Floppy beside it (2026-12-26, user: swap, eject, no shelf; the launcher's Machine, More and context menus have it too; `launcher_core::floppy`), and View > Shader, which swaps the machine's shader profile live, Off included (2026-10-19, step 5; both follow file notifications and the tray's QMP events, no timers; `launcher_core::shelf` and `shader_library`, the bundle from the launcher's `--machine`) · step 2, the pointer, menus and close alert on a real desktop, then X11 / KDE, macOS, step 5's menus by hand off Windows (and the App Store sandbox's disc picks) |
| **M23** shared folders and the clipboard | `tracks/m23-integration.md` | `libsmb/`, `guest-agent/`, `player-core/src/share.rs`, `player-core/src/clipboard.rs`, patch 79 (`guestfwd=…-unix:`), doc 24, ADR-027 | Windows 11 on Arm (Mac) and x64 (Linux, and Windows hosts since 2026-11-27 over Winsock's `AF_UNIX`, libslirp's `03-windows-unix-guestfwd`): a host folder through `libsmb` in the player (SMB 3.1.1 / 2.1, leases, `srvsvc`), the clipboard through `qemu-vdagent` (embed API v11) and our `guest-agent`; the drivers disc installs the guest agent at a new machine's first logon (`autounattend.xml`, 2026-10-09; `2ksbox\install.cmd` for one installed without the disc); the launcher's Clipboard and Shared folder settings; checks `smb`, `sharing`, `tools/smb-win11-test.sh`, `tools/clipboard-win11-test.sh` · the clipboard end to end on a Windows host |
| **M24** our viogpudo | `tracks/m24-viogpudo.md` | `patches/viogpudo/`, `scripts/build-viogpudo.sh`, `guest-tools/viogpudo/` | Merged to `main` 2026-10-09 (opened the same day, on `track/m24-viogpudo`, then deleted). Windows 11's choppy desktop: viogpudo gives no vertical blank, so DWM composes at 64 Hz against a 60 Hz host screen. Patch 01 gives the driver a 60 Hz blank of its own from a timer on an absolute schedule; test signed in the guest (user decision). Built on the PC from NuGet's WDK with Visual Studio 2022; on x64 Windows 11 there DWM composes every 16.667 ms (`DwmFlush`, 16.3–17.1 ms) against 15.6 ms upstream, and the user finds it "much better", at 72 Hz on a 144 Hz screen "very smooth"; the driver's present path costs ~1 ms a full screen. The desktop follows the window: the drivers disc's `2ksbox\install.ps1` installs viogpudo's resolution service, with our `viogpuap` (patch 03: upstream's found no virtio-gpu behind the other card), and the guest agent makes the virtio-gpu's screen the only one. Step 4: the guest's blank follows the host screen, its rate (embed API v15, patch 02; 72 Hz on the PC's 144 Hz screen) and its phase (QEMU patch 90, embed API v16, patch 04: the host screen's blank raises the guest's; DWM at 13.886 ms, half the timer's jitter); on the Air (Windows 11 on Arm) the host's blank needed QEMU patch 91 (HVF lost GICv2m's MSI pulses), then DWM at 16.661 ms and the user's "smooth"; a new machine gets the guest agent at its first logon (the drivers disc's `autounattend.xml`, local account); Linux reads the window's screen's rate and blank through DRM (the screen from Wayland's presentation feedback or X11's RandR), and the user finds x64 Windows 11 under KVM "very smooth"; ours on the drivers disc, opt-in (`2ksbox\experimental-display`, warnings in its README and twice from the script; 2026-10-11; run from the disc on fresh x64 installs, Windows and Linux hosts, by 2026-10-20) · Smart App Control blocking test signing, Linux with two real screens, shipping (signing; M25's own adapter beside it since 2026-10-17) |
| **M25** Direct3D 10 and 11 | `tracks/m25-d3d11-umd.md` | `guest-tools/src/d3dptvid/wddm/um11/` and `wddm/umd_log.c`, `d3dpt/exec/d3dpt_exec_d11.cpp`, protocol v25's D11 record and v26's, register set v10's `CAP_D3D11`, the x64 kernel driver's WDDM 1.2 DDIs, `tools/d3d11-probe.cpp`, ADR-029 and its amendment | Opened 2026-10-16 on `track/m25-d3d11-umd` (user: a real Direct3D 10 / 11 driver, from scratch, feature level 10_0 first), merged to `main` 2026-10-20 and deleted; further stretches are `track/m25-*` branches. The WDDM driver's second user-mode driver, `d3dpt11.dll` (the Direct3D 11 DDI, Windows 8's 11.1 interface with its video functions, and Windows 7's), on x64 Windows 11: `D3D11CreateDevice` gives **11_0** on our adapter (since 2026-11-27; 10_1 from 2026-10-20, 10_0 from 2026-10-16, 9_3 before), Direct3D 10 programs on it (Windows 11 runs them through the 11.1 interface; 32-bit Windows 7 gets the driver too, with Direct3D 10.0's and 10.1's own interfaces, `d10_dev.c`; its DWM stays on Direct3D 9's driver while Windows 7 rates the kernel driver WDDM 1.0), run on DXVK's d3d11 on the host with shaders passed through (the host rebuilds the DXBC container); `d3d11-probe`'s scene matches WARP to the pixel offscreen and through a windowed swap chain of either DXGI model; Windows 11's shell (Explorer, Search, Start, WebView2) draws on it, and since 2026-10-17 (step 4) **DWM composes the desktop through it**, the x64 kernel driver claiming WDDM 1.2 (DWM's device asks for `VIDEO_SUPPORT`, which needs the 11.1 interface; DXGI primaries scanned out; views follow a flip chain's rotation; the user-mode drivers' fix-up reserve is 24 bytes a patch on x64), Explorer's XAML (M20's open bug) drawing, one screen or two; a flip-model swap chain no longer drops DWM's device (dxgkrnl at 1.2 refuses a write to an allocation opened read-only, so the user-mode drivers list another process's allocations as read); a host without Direct3D 11 leaves the guest on 9_3 (`CAP_D3D11`); the desktop at 1600x1200 composes at the screen's rate again (~31 frames/s before: the Direct3D 9 user-mode driver flushed at every NOOVERWRITE lock, a submission and a fence wait per DWM draw); the WDDM driver offers widescreen modes (1280x720 to 3840x2160, where six frames fit the segment); `d3dgame11`, the reference scene on Direct3D 10 / 11 features at 10_0 (instancing, texture arrays, stream output, DrawAuto, geometry shaders, GenerateMips, predication, FP16), matches WARP to 9 pixels (the executor does predication itself: DXVK's d3d11 stubs it); the Direct3D 9 drivers (WDDM, XP, 9x) claim depth textures (shadow maps, D16 / D24X8 / D24S8) since 2026-10-19, a game's hardware shadows run on Windows 11 and XP, and the x64 kernel driver's 1 GiB aperture gives Direct3D 9 a 1472 MiB texture budget (512 before): Unigine Heaven in Direct3D 9 runs on it, slowly (1-3 frames/s, open); since 2026-11-27 The Witcher 3 runs, lists its resolutions and switches to full screen (each mode offered as A8B8G8R8 too, DXGI's R8G8B8A8, shown through register set v17's `SCAN_RGB`; a zero-element input layout, its distant terrain's, no longer refused), and Heaven in Direct3D 11 benchmarks on the PC at 200.6 frames/s full screen (1280x720 Low; 184.2 at 1920x1080 High) and runs ~70 windowed (1280x720, Low; a crash from Map's 8-byte-aligned pointers fixed, 1 MiB submissions of 512 allocations built in cached memory, GetData that never waits, an RGBA window's present done by the host, register sets v14 / v15: one-exit appends, asynchronous batches and flips; protocol v33); feature level 11_0 for every process (compute and UAVs, protocol v34; tessellation, v35; equal to WARP's; `D3D11FL10` keeps one at 10_1): Heaven with tessellation Normal 175.4 frames/s; multisampling at the counts the host's own Direct3D 11 offers (register set v16's CAPS bits; 2x / 4x / 8x on the PC; `D3D11NoMSAA` keeps a process without), Heaven at 4xAA 174.3; Heaven's Direct3D 11 benchmark 218.6 frames/s full screen with the right colours (a converting DXGI Blt) and each record flushed; Direct3D 9 27.3 -> 70.5 frames/s with the buffer cache and the late interleave, on by default (`D3DPT_DDI_VBCACHE=0` off; host copies of VRAM vertex / index buffers, each draw's bytes checked against VRAM; neutral on Win98 3DMark2001 under TCG); on the Mac (2026-10-20) Windows 11 on Arm's desktop runs on our adapter (the driver turns on memory decoding Windows on Arm leaves off; QEMU patches 97, 98), Mica included, `d3dgame11` and `d3dgame8` at 60 frames/s up to 3840x2160; a TDR under a full-screen repaint is gone (WHPX's EOI exit ran the IOAPIC without the BQL; QEMU patch 94); since 2026-10-23 the user-mode drivers log only failures unless `D3D11Trace` / `D3D9Trace` names the process, and the kernel driver's routine lines need its service key's `Trace` = 1 (each line is a VM exit a character); since 2026-10-24 a screen Windows turns off is black, not the VGA core's stripes (register set v13's `BLANK`, doc 15); since 2026-11-29 the Mac runs **our own KosmicKrisp** (`scripts/build-kosmickrisp.sh`: Mesa 26.3.1 with `patches/mesa/`, ADR-007's third amendment), the SDK's having frozen on Heaven's dual-source blend (Mesa patch 01; DXVK patch 22 for the query pools it cannot make), and Heaven in Direct3D 11 runs on Windows 11 on Arm (~7-15 frames/s windowed); since upstream `0126f4388a5` KosmicKrisp splits the render pass at every draw it unrolls with compute (Vice City on Windows 98 ~11 frames/s on 1.3.0's 26.3.1, 31 on the SDK's; bisected over Mesa main): 1.3.1's Mesa patch 02 reverted that commit, which brought back a Metal command buffer per render pass, and Windows 11 on Arm's "add a user" dialog grew the player past 31 GB of GPU mappings until Metal aborted it (2026-12-18); since then upstream's model stays and the unrolls are avoided instead: patch 02 unrolls a direct, non-indexed fan on the CPU (the fan repro 134.7 -> 0.6 ms a frame, frames byte-identical), patch 03 skips the 32-bit promotion of a 16-bit strip without restart when index 0xFFFF names no vertex (Vice City's ~3,100 unrolls a second; its opening cutscene at the game's 30 frames/s); indexed fans still take the GPU unroll; patch 04 releases each command buffer's Metal command allocator when the command buffer is reset (upstream handed it on unreset and it kept every chunk: the dialog had grown the player to ~6.5 GB of GPU mappings in 64 KiB pieces, 1.9 GB with it; what still grows is DXVK's memory), `patches/mesa/README.md`; since 2026-12-19 DWM no longer keeps the shared surfaces it opened after the app that made them is gone (the player's memory had grown with each window and dialog page until DWM restarted): `DestroyResource` in both user-mode drivers releases an opened resource and a shared one by `hResource` alone, `tools/win11-dwm-leak-test.py` passing on the PC and the Air (track doc, "DWM keeps the surfaces it opened") · games on Windows 11 on Arm (Heaven's speed, then the Witcher 3), Mesa patch 01 upstream, Windows 7's DWM on Direct3D 10.1 (a WDDM 1.1 kernel driver there) |
| **M26** zero-copy scanout | `tracks/m26-zero-copy.md` | the embed API's ring calls for Direct3D frames, the player's shared-texture import (`player-core/src/`), the executor's DXVK interop and slot copy (`d3dpt/exec/`, shared), the device's slot path in `d3dpt_vga.c` (with M7) | Opened 2026-10-23 on `track/m26-zero-copy`, merged to `main` 2026-10-24 and deleted (user: "probably good enough to merge") (user: a frame that changes everywhere, a full-screen video, the start menu, still goes from the GPU to VRAM, through three CPU copies and up again, 33 MB a frame at 3840x2160). Windows first: a ring of shared D3D12 textures the executor fills on the GPU at each flip and the player samples. Since 2026-10-23 Direct3D 11's flips (Windows 11's DWM) go through it (embed API v17, QEMU patch 101, `zero-copy` on d3dpt-vga; the user at 3840x2160: "much smoother"), and XP's and 98's Direct3D 9 flips (protocol v30's `SCANOUT`: the drivers no longer read back at EndScene; D3DGAME9 fullscreen at 1600x1200 on XP: 75 flips/s, 4 readbacks in 16 s). Since 2026-10-24: 98 on the ring in `player-mitsuami` (D3DGAME9 fullscreen at 800x600 under TCG, 60 flips/s, 3 readbacks in 25 s), a slot the player may still sample never written (embed API v18's `scanout_hold`, patch 101's `held`, `d3dpt_exec_ring_held`), and the guest cursor over a slot frame (a relative mouse, a grab) blended into a GPU copy of it. macOS on the ring the same day (step 6's half): one Metal heap per slot, the only handle KosmicKrisp's `VK_EXT_external_memory_metal` imports (DXVK patch 19), the player's texture placed on it described as KosmicKrisp's own (`metalring.rs`); D3DGAME9 fullscreen at 800x600 on 98 under TCG on the Air, 60 fps, 1539 slot frames, 4 readbacks ; Linux on the ring too (the player's Vulkan images exported as opaque fds, `vkring.rs`, DXVK patch 20 for `VK_KHR_external_memory_fd`; 98's D3DGAME9 at 60 flips/s and Windows 11's DWM under KVM, not yet through `test.sh all`). Windows 11 on Arm on the Mac (the user's machine): DWM's echoes fixed (a readback forgets the page's slots; a page's newest frame keeps its slot or goes back to VRAM), and five slots the default (`ring-slots`: with three, half of DWM's frames at 2560x1676 were read back); DWM makes about 40 frames/s in an animation at that size with the ring or without, GPU-bound (the track doc) · on Windows the commits since the Linux half (the echo fixes, five slots) neither built nor run on the PC; Linux not through it since the merge, nor the A/B at 4K |
| Everything else (M2's leftovers) | "Next steps" below | | as listed |

Rules: work on `main` or on a branch `track/<name>-<topic>` off it,
rebased on `main` before pushing and merged when green. Edit shared files
(`d3dpt/d3dpt_proto.h`, `d3dpt/exec/`, `scripts/test.sh`, `player-core/`,
`CLAUDE.md`, this doc) minimally and name the track in the commit
message. In this doc a track edits only its own row here, its "Where
things stand" row and its lines under "Next steps"; everything else goes
in its track doc. A merged track's branch and worktree are deleted.
Open branches: `track/m6-flathub-submit` (M6's Flathub submission,
worktree `.claude/worktrees/parallel`). Parked: `track/m9-hwmmu` (the hardware-MMU
gauge), `m14-glide3` (abandoned, tagged `m14-glide3-abandoned`) and
`track/m14-voodoo2-sli` (an SLI pair and the Voodoo 3's screen filter,
unmerged). The Mac pulls `main`.

## Where things stand

| Area | State |
|---|---|
| QEMU | v11.1.4 (since 2026-12-27) + our port of qemu-3dfx's OpenGL half (`patches/qemu-3dfx/`, from `d00e858`) + our patches 000–112 (`patches/qemu/README.md`; track M21). Built without display, host-audio, extra network or network-block backends (the `no-optionals` check). On Linux it links a GLib of its own, static and hidden (`scripts/build-deps.sh`, `QEMU_DEPS` in `development.md`), so a toolkit on the process's GLib never meets QEMU's main loop; the Mac build needs no XQuartz (patch 70). Windows builds it against MSVC's runtime (`build-windows.sh qemu-msvc`, patch 83, ADR-026's third amendment, `build-windows.md` "QEMU under MSVC"), which the package ships with no runtime DLL (`package-windows.sh` checks) and `test.sh` runs; the mingw build and the winit player's Windows build were removed on 2026-10-11, the winit player everywhere on 2026-10-24. MSVC's ABI makes every enum an `int`, so its build fails on any enum it would miscompile (`QEMU_ENUM_UNSIGNED`). WHPX serves era machines again since patch 84. |
| Emulated CPU (TCG) | x87 shadows at PC=24/53/64 (doc 13), SSE and SIMD inline (doc 16), the M9 queue (REP, same-value SMC, soft immediates, inline TB lookup, TLB work). Default was 2.34x geomean over pristine 9.2.4 on the Air (measured before M21), all switches off 0.97x (doc 22). Every patch has an off switch in the machine form. Upstream's use-after-free that killed the player on any one-vCPU machine whose code buffer filled (Duke Nukem 3D in a Win98 DOS box, within minutes) was our patch 85 from 2026-10-07 and is fixed upstream since 11.1.4. Pinned guest registers (patch 21, doc 18) crashed XP, were never offered, and were not ported to 11.1 (user decision, 2026-10-01). The hardware-MMU design (1.1–1.2x) is parked (user decision, 2026-09-16). |
| Player | QEMU in-process (`libqemu-embed`, embed API v19), wgpu + librashader CRT chain, mode analysis (doc 03), the embed audiodev (f32, paced to the guest's clock, limiter; doc 11), guest cursor as the window cursor, Windows 98's and Windows 11's standard cursors as the host's own (recognised by their pixels, mitsuami's `Cursor::System`; 2026-10-12, user: the guest's was tiny on a scaled picture, and scaled up looked worse; Windows 11's since 2026-10-20, at every display scaling from 100 % to 200 % and the default pointer size, the busy ones' every frame; XP's pointer is GDI's own, never the hardware cursor), any other at the picture's zoom, gamepads, host modifier keys, the host's shortcuts to the guest on all three hosts (macOS since 2026-09-24: the window server's hot keys off while focused, the private call UTM ships on the App Store, doc 03 "Input path"), Alt+F4 and Cmd+Q ask. Machine > Seamless Mouse (Ctrl+Alt+M, 2026-11-27, user) switches a tablet machine to its PS/2 mouse and back while it runs (embed API v19), the setting only the start; the user checked it by hand on Windows 98 and XP. Ctrl+Alt+S shoots the guest's frame, Ctrl+Alt+Shift+S the window's (scaled and shaded), into the Pictures folder's `2ksbox` (found the platform's way; in the App Store build's sandbox the machines folder, 2026-11-04); Save Screenshot as Shown crops to the picture (2026-11-05). View > Scale holds the picture at a whole scale in real pixels per scanline (1x is the guest's own resolution; 1x to 4x, 1x to 8x on Retina, so every scale the fit lands on has a name; user, 2026-10-09) or the largest that fits, cropping what overflows the window, and View > Fit Window to Picture sizes the window to it (`player-mitsuami`, 2026-10-07, doc 03 "Geometry"). Options: `docs/development.md`. Everything but the window is `player-core` (M22, 2026-10-01), so `player-mitsuami` (ADR-025) is the window: the player a checkout's launcher starts, and the one every package ships (macOS, Linux and the Flatpak since 2026-10-07); the winit player was removed on 2026-10-24 (user). View > Performance (Ctrl+Alt+P, 2026-12-23): the frame rate, a frame-time graph and the virtual CPU's load over the picture (doc 03) |
| OpenGL pass-through | In the player on Linux (EGL), macOS (CGL) and Windows (WGL, doc 12 "The WGL rule"). Zero-copy: dma-buf ring on Linux (repairs a slot that stops being written through), IOSurface on macOS. The Glide pass-through was removed on 2026-09-23 (ADR-020): Glide is the Voodoo 2's. |
| Voodoo 2 (doc 21) | `-device voodoo2`, 86Box's chip, the machine's only Glide (ADR-020). 3dfx's own Win98 driver runs Quake II, UT and NFS Porsche (the user, by hand). FIFA 2000's and Carmageddon's FIFO hangs fixed (doc 21 §11, §13). 8 MB board by default (`texmem=2`), command FIFO in guest RAM (`ramfifo=on`, Quake II 41 → 147.5 fps; 147.9 on the Air, where the ARM64 JIT is 2.07× the interpreter). Open: a second game after one quits sometimes starts glitched. |
| Direct3D executor (doc 14) | Protocol v35 (v23 / v24 M20's, v25 to v29 M25's Direct3D 11 and GDI records, v30 M26's `SCANOUT`, v31 the review's `SCOPE`: a WDDM process's records name only its own submission's surfaces; v32 M25's RGBA source for a GDI copy, a windowed R8G8B8A8 game's present; v33 the window header's append fields for register set v14's `DMA_APPEND1`; v34 compute and UAVs, v35 tessellation, M25's feature level 11_0), one decoder, four D3D9s. DXVK (native and on Windows) is the default and the golden reference. Below the Vulkan 1.3 floor: Windows' own `d3d9.dll` (`D3DPT_D3D9`, ADR-007's second amendment) or Wine's on a Linux / macOS host (`exec=wine`, ADR-018, M15). `no-exec=on` models a host with no executor. On Windows the executor and DXVK are MSVC since 2026-10-04 (ADR-026's second amendment), DXVK with our patch 15 (`build-windows.md` "DXVK under MSVC"); the same day the tools (`launcherx`, `discx`, `synthx`, `wgl-probe`) moved too, and QEMU after them (`qemu-msvc`), leaving only the guest code on mingw. |
| Direct3D 10 / 11 (M25) | The WDDM driver's Direct3D 11 user-mode driver (`d3dpt11.dll`, ADR-029) on x64 Windows 11 at feature level 11_0 since 2026-11-27 (compute, UAVs, tessellation, multisampling; `D3D11FL10` keeps a process at 10_1; and on 32-bit Windows 7, where Direct3D 10 programs get its 10.0 / 10.1 interfaces), DWM composing through it (11.1 interface, the x64 kernel driver claiming WDDM 1.2), protocol v25 / v26's D11 records (v27 to v29 the GDI side's) on DXVK's d3d11 (`d3dpt_exec_d11.cpp`), one host device with a context state per guest device. Checked against WARP in the guest (`tools/d3d11-probe.cpp`: offscreen and presented, 0 pixels off). Every package carries DXVK's d3d11 and dxgi since 2026-10-19 (without them `CAP_D3D11` stays off and Windows keeps d3d10level9); run on Windows, Linux (by hand under KVM, `d3dgame8`, `9` and `11`, 2026-10-20) and Mac hosts (DXVK's d3d11 and the executor build there since 2026-10-20, DXVK patch 18; Windows 11 on Arm, below). The driver also builds for Windows 11 on Arm (ARM64, its user-mode drivers ARM64X), and the aarch64 QEMU and the form offer the adapter there (experimental; on the Mac the machine boots Windows with its 512 MiB in a 64-bit BAR above 4 GiB since 2026-10-20, QEMU patch 97 giving an M1's 36-bit guest a high PCI window; since 2026-10-20 the desktop runs on it there, Mica included, DWM on DXVK's d3d11 on KosmicKrisp: the driver turns on the memory decoding Windows on Arm leaves off, and QEMU patch 98 fixed HVF's abort at the first present; `d3dgame11` and `d3dgame8` at 60 frames/s and every size up to 3840x2160 on the Air; Unigine Heaven in Direct3D 11 runs there since 2026-11-29 on our own KosmicKrisp, `scripts/build-kosmickrisp.sh`, the SDK's having frozen on its dual-source blend). On Windows 11 the form names it experimental, asks before taking it and warns that it needs test mode. |
| XP display driver (doc 15) | `d3dpt-vga`, register set v17 (v6 to v8 add the interrupt, the fences and the cursor ownership the Windows 7 WDDM driver uses, M18; v9 the host's VRAM fill and copy the WDDM driver's paging and presents use, M20; v10 `CAP_D3D11` and v11 `HOST_MHZ`, the vertical blank's rate, M25; v12 `CAP_FOLLOW`, the WDDM desktop following the window, M20; v13 `BLANK`, a source the WDDM driver turns off shown black, M25; v14 `DMA_APPEND1`, an append in one BQL-free register write, M25; v15 `ASYNC_KICK`, the WDDM driver's render batches run on the device's thread with their fences by interrupt, M25; v16 the host's Direct3D 11 multisample counts in `CAPS`, v17 `SCAN_RGB`, an R8G8B8A8 mode scanned out, M25). DirectDraw, a DirectX 9 DDI with shader model 3.0 to `d3d9.dll` (M16: the face, the tokens, the DX9 formats, mip generation, instancing, four render targets) and a DirectX 8 DDI with hardware T&L, shaders 1.x, palettes, colour keys, VRAM buffers, 16 streams, cube / volume textures, MSAA, gamma. Depth textures (D16 / D24X8 / D24S8) claimed since 2026-10-19 (M25), a game's hardware shadows run. Table fog on pre-transformed vertices follows the runtime's WINFO since 2026-10-20 (Gothic had no distance fog: DXVK patch 11, doc 15). FIFA 2000, Max Payne, Vice City, Moto Racer, Diablo and Gothic play. A YUY2 / UYVY video overlay (`CAP_OVERLAY`, `d3dpt/d3dpt_ovl.h`, no register-set bump; 2026-12-18) mixed over the primary at scan-out, for the FMV players that need one (The Godfather; DirectShow's Overlay Mixer): doc 15 "The video overlay", `xp-driver-test.sh overlay`. |
| Win98 display driver (doc 19) | The same core under a 9x layer; the default adapter for a new Win98 machine. The DirectX 3–8 checks pass as on XP, and a 2ksbox Win98 runs DirectX 9.0c. Crimson Skies, 3DMark 99 / 2001 SE, Carmageddon (Mode X), Blood in a DOS box, Age of Empires (§46). Blue screens and power-down show. |
| CD-ROM (docs 05, 17) | `libdisc` behind the `cdimage` driver: cue/bin (audio tracks in OGG / FLAC / MP3 too, 2026-11-24), CCD, MDS, ISO and `isodir:` folders, the host's own drive as a second CD-ROM (`hostcd:`, M5h, Linux, Windows and macOS, 2026-12-03), L-EC, subchannel, CD-DA, a DVD profile past 80 minutes, the disc shelf from inside the guest (patch 52, `CDSHELF`; the listing names the disc in the drive from the medium itself, boot disc included; on XP it leaves the medium-change report to Windows and never dismounts, so AutoPlay and Explorer see each swap, 2026-10-04). A disc swapped while the guest reads the drive no longer leaves it dead (patch 111, 2026-12-26, a user's report: a DMA read of a cue sheet or a folder stayed BUSY, and a DOS driver that sends no REQUEST SENSE, UDVD2, lost the drive after any swap; `cd-swap`, `cd-swap-dos`). SafeDisc 1.x's band read is the negative control; SafeDisc 2.x and ProtectCD never read theirs. |
| Music (doc 20) | OPL3 and MPU-401 (no IRQ line) on SoundFont GM or the user's MT-32 ROMs. The SB16 applies its mixer (patch 61). Open: Win98's own MIDI through our port loses instruments. |
| Gamepads (M13) | USB HID pad (patch 26), gameport (patch 27), key mapping. Done. |
| Guest machines (doc 06) | Six families: Windows 98, Windows XP, Windows 7, Windows 11, DOS, Other. Win98 / XP / Win7 start on `d3dpt-vga` (Win7 with `irq=on`), Windows 11 on `virtio-vga` alone on x64 (`q35`; since 2026-10-22, the standard VGA and a virtio-gpu before) and on Arm (`virt`; since 2026-10-23, ramfb and a virtio-gpu before), DOS / Other on `std`. No network card by default. Win98 is TCG with `hpet=off`; the BIOS date stamp makes it install ACPI. DOS paces with `-icount …,align=on`; every adapter has QEMU's `retrace=precise`, so a wait-for-retrace loop really waits (2026-09-24). |
| Guest tools (`guest-tools/README.md`) | One ISO. `SETUP.EXE` installs what this Windows can use; every program logs to `C:\2KSBOX` (`BOXLOG=` overrides). The Win98, XP and WDDM drivers carry the release's version (dxdiag's Display tab, the INFs' `DriverVer`; `wddm-install.ps1` keeps `A.B.C` and moves the fourth number; `guest-tools/version.sh`, `docs/release.md` "The version", 2026-12-16, user). |
| User manual | `manual/`, a Starlight site published to GitHub Pages (<https://roboport-tecnologia.github.io/2ksbox/>) by `.github/workflows/manual.yml` on every push to `main` that touches it (2026-10-09; `development.md` "The user manual"). Thirteen pages, the launcher's own window and setting names; the privacy page shows `docs/privacy.md`. The repository's Pages source is GitHub Actions (set 2026-10-09). |
| Launcher (doc 07) | `launcher-mitsuami` over `launcher-core` (also `launcherx`, `launcher-capi`) is the only launcher since 2026-10-02 (user; ADR-023, M19): every package ships it, and the Qt one is deleted. It has no default machines folder since 1.3.0 (user, 2026-12-10): it asks at start until one is chosen, and with none the library shows "No machines folder" with its own Choose Folder… and New Machine is off (doc 07). Its library is a machine list beside the chosen machine's details, as UTM and VirtualBox (2026-10-01), and its disc shelf is one drive card over the library, Insert and Eject setting the boot disc and swapping a running machine's tray, the card reading the tray back (2026-10-01, doc 07 "One drive"); Escape in a label's field drops the edit instead of closing the window, and on Windows the field from the rename pencil or the menu's Rename works since mitsuami 1.3.6 (`da71060`; the user on the PC, 2026-10-20). The family picker offers Windows 98, Windows XP, Windows 7, Windows 11, DOS, Other (labels and order, user 2026-10-04). A new machine opens on a quick page (user, 2026-12-10, a launcher shortcut over the core's whole form: family, name, a new disk's size, networking, the CD and the floppy; Advanced and Quick switch, an edit is always the whole form), and a new Windows 11 machine has networking on, its setup needing it (`bundle::default_network`). The machine form is a settings window, a page per section, every picker the style's own combo box over the model's rows; the Direct3D picker shows only what this host runs. A machine whose disk was deleted starts on a new empty one the size the old one was (`player::prepare`, 2026-10-11): the bundle's `disk_size`, which the wizard writes and the first start of an older bundle reads off the disk, else the family's default; unless the disk's folder is gone too (an unplugged drive). Extra QEMU arguments, clone (a copy of the disk, or the same disk with a one-at-a-time warning, 2026-09-26; on Windows its progress is `CopyFileExW`'s own count, 2026-10-19, doc 07), first-run preset download; the profile library has a default profile that every machine on "(default)" plays through, CRT Aperture from the first download (2026-09-24). The snapshot window is a tree (2026-09-23): a qcow2 records no parent, so the launcher writes each take and restore to `snapshots.toml` beside the bundle and reconciles it against the disk on every read; snapshots it has no record of sit at the top level; its header and rows share one set of column widths, so they line up at any window size (user report 2026-09-23). Window text is short and plain (user rule). An About window (2026-10-02) thanks the projects 2ksbox is built on (`launcher_core::about`, `launcherx --about`): in mitsuami from the toolbar's "i" (an info icon on every toolkit, user), and on macOS only from the application menu (user). A relative `disk`, `efi_vars` or `tpm_state` in `machine.toml` is the file beside it, and one in the machine's folder is written that way, so the folder moves whole (2026-10-11, doc 07 "The bundle"). Help > Open Machines Folder (macOS, GTK; 2026-10-11) opens the library's directory in the file manager. The System page has Processors (2026-10-11, doc 07): Windows 11 always, XP and 7 under hardware virtualization; emulated machines keep one. Emulation optimizations offer fifteen switches since 2026-12-16: QEMU patch 106's `expand-down-limits` (Windows 9x's null-page fault) joined them, so "Turn all off" is plain QEMU again. |
| Packages | All ship `launcher-mitsuami` as `2ksbox` since 2026-10-02 (ADR-023), and every packager opens its real window (`LAUNCHER_SHOT`). Linux tarball (the host's GTK 4; app ID `com._2ksbox._2ksbox`, the Flatpak's, since 2026-12-09); Flatpak (`org.gnome.Platform` 51 since 2026-11-30; add-on: Wine; the KDE one removed on 2026-12-04); macOS app in two builds (ADR-019: App Store 26+, community with the Wine pair down to macOS 12; bundle IDs `com.2ksbox.2ksbox` and `com.2ksbox.2ksbox-community`, ADR-011; signed by team `8JSATHUAL7`, `package-macos.sh --team`; the App Store one a sandboxed `.pkg`, `--app-store`, through TestFlight since 1.0.0 (2026-10-18), `build-macos.md` "The App Store package"; the icons in `packaging/icon/`; picks kept as security-scoped bookmarks, `launcher_core::grants`; nothing from Homebrew, `build-macos.md` "The libraries"; the Intel community app built on the Air under Rosetta, untested on an Intel Mac, "The Intel build"; on Apple Silicon both carry Windows 11 on Arm, `2ksbox-player-aarch64` with the hypervisor entitlement); Windows zip (built and checked natively on the PC, ADR-026; needs the Windows App Runtime 2.4+) and the same tree as a Microsoft Store MSIX (`scripts/package-msix.sh`, Partner Center's identity, passes the certification kit; `build-windows.md` "The Store package", `docs/privacy.md`; the listing and submission steps are in the store repo). The store listings are linked from `README.md`. The Windows checks fail on anything they write into the staged tree (a DXVK log and NVIDIA's `umdlogs` once shipped in the zip), and the launcher sends DXVK's log to the data directory. |
| Tests | `scripts/test.sh host` (~30 s) / `all` (+ XP and DOS guests). Integration only, local only; `docs/testing.md`. On Windows it runs natively in MSYS2's MINGW64 shell on what `build-windows.sh` built (user, 2026-10-02; `docs/testing.md` "On Windows"). |
| Guest images | Outside the repo, read-only for a session: `~/vms/win98.qcow2`, `winxp.qcow2`, `winxp-m7*.qcow2`, `scratch.img` (E: in XP), and the launcher library's machines (`~/.local/share/2ksbox/machines/`: `base98-br`, `base98-us`, `claude98`, `win98-2`, …). Boot an overlay or a copy. |

## Build / run cheat sheet

Stages, player options and packagers: `docs/development.md`. Test tools:
`docs/testing.md`.

```sh
scripts/build.sh           # after every pull: everything, only what changed
                           # (-f re-runs every prepare, --test adds test.sh host)
scripts/build.sh --x86_64  # on the Air: the Intel build, under Rosetta, into build/x86_64
                           # (macOS: the deps stage builds QEMU's libraries from source,
                           # build/deps/<arch>)
                           # (then package-macos.sh --x86_64; build-macos.md "The Intel build")
scripts/test.sh            # host stage; `all` adds the guests (before any
                           # commit touching QEMU, embed, the D3D device, guest DLLs)

# the PC, from PowerShell: each verb opens MINGW64 itself (build-windows.md
# "Building on Windows"; no verb lists them)
scripts\win.ps1 build      # build-windows.sh [stages]; --msys2-deps once
scripts\win.ps1 run        # win-run.sh launcher
scripts\win.ps1 test       # test.sh all, from a copy
scripts\win.ps1 package    # package-windows.sh; also drivers, sideload, sh, shell

# a machine the way the launcher runs it
target/release/launcherx --print-args <machine>/machine.toml   # the exact QEMU line
target/release/launcherx --start-args <machine>/machine.toml   # ... as a start runs it (a real drive not connected left out)
player-mitsuami/target/release/player-mitsuami --shader third_party/slang-shaders/crt/crt-lottes.slangp -- \
  -L $PWD/qemu/pc-bios -machine pc,hpet=off -cpu pentium3 -m 256 \
  -hda <overlay>.qcow2 -vga none -device d3dpt-vga -usb -device usb-tablet \
  -device sb16,audiodev=embed0 -qmp unix:/tmp/q.sock,server,nowait

# driving a guest
tools/qmpc.py /tmp/q.sock keys meta_l+r      # Run dialog; `type '…'`, `keys ret`
tools/qmpc.py /tmp/q.sock json '{"execute":"system_powerdown"}'   # clean stop
mcopy -i ~/vms/scratch.img@@1048576 ::/OUT/G9.BMP g9.bmp   # a file out of E:

# host-only D3D checks, and the XP driver loop
build/d3dpt-dp2-test x.bmp
tools/xp-driver-test.sh <overlay> d3d7        # NO_EXEC=1 / EXEC=wine for the fallbacks

# CD images
target/release/discx scan game.cue            # the bad-sector map of a dump
CDIMAGE_TRACE=1 build/qemu/qemu-system-i386 … -cdrom game.cue   # every ATAPI packet
# a disc with CD audio in the player: the explicit drive, on its own channel
#   -drive if=none,id=cd0,media=cdrom,file=game.cue \
#   -device ide-cd,bus=ide.1,id=ide1-cd0,drive=cd0,audiodev=embed0
```

A bare `qemu-system-i386` needs `-L qemu/pc-bios` by hand (its other
traps are under "Driving a guest headless"). The DOS batteries fetch the
FreeDOS floppy themselves; on a Mac they need `brew install nasm
mtools`.

## Open threads

Unfinished or unexplained things across tracks. A track's own open items
live in its track doc; fixed things leave this list.

- **Windows 98's VMM sometimes stops dispatching its global time-outs**
  (cause unknown; parked 2026-12-19). Found when the user's Win98 froze
  with a windowed D3DGAME8 (2026-12-18: the picture stops, the pointer
  moves, clicks do nothing). How to recognise it, and the proof (zeroing
  the pending count brings the guest back): gotcha under "Windows guests".
  D3DGAME8 made it a desktop freeze because Windows 98's DirectX paces a
  windowed `D3DSWAPEFFECT_COPY_VSYNC` present with a `Sleep` under the
  Win16 lock (`DDRAW+0x21049`); D3DGAME8 now presents windowed with
  `DISCARD` (`-copyvsync` brings the old swap back). Any program's
  `Sleep` and timers still stop in the stall.
  - **Reproduced** only with the launcher's exact command line (the CD
    drive, the restart, an Explorer double-click, the tablet pointer
    moving), about once in 5-15 restart cycles, and the rate moves with
    the harness: monitor polling or a gdbstub probe made it vanish, and the
    1.3.1 store player went 0 in 52 cycles under the last harness that
    still stalled a local build 2 in 15.
  - **Ruled out:** our 9x VxD, the HAL's spin lock, the CD and its shelf,
    the VMM critical section, and sleeping under the Win16 lock by itself
    (a test program did 24,844 lock/`Sleep(1)`/unlock rounds). Reworking
    patch 065 so an owed PIT tick never nests inside Win98's timer handler
    did not stop it (2 stalls in 15 cycles). A clean
    `-global isa-pit.reinject=off` A/B was never achieved: 0 in 23 cycles
    off, but 0 in 29 on under the same harness.
  - **Not yet examined:** DDHELP's `DriverInit`s, `ValidateMode` and DCI at
    a Direct3D program's start; the `usb-tablet`/MOUHID path; DirectSound's
    VxD on the SB16; VTD reading elapsed time from the PIT (patch 034).
  - Also: D3DGAME8 ignores Windows' shutdown (it quits only on
    `WM_DESTROY` or Escape).

- **A lost host GPU froze Windows 11 on Arm** (2026-12-28, the user's
  1.4.0 TestFlight build, the "add a user" dialog on a busy Mac). Fixed on
  the host: Mesa patch 05 (the oversized Metal command buffer), DXVK
  patch 23 and the executor's `exec_d11_check_lost` (the wait that never
  ended); the guest's Direct3D 11 driver reports the device removed, so
  DWM comes back after a loss (`wddm-997084662c593e09`). The user's
  run of the dialog on the fixed build works; the refusal itself was only
  reproduced on the host (`tracks/m25-d3d11-umd.md`, the last section).

- **The Godfather's FMVs on the video overlay** (2026-12-18). The game
  closed before its first video on an adapter with no overlay; XP's
  driver now offers one (doc 15 "The video overlay"), checked by OVLTEST
  (`xp-driver-test.sh overlay`). Headless on an Italian XP the game now
  plays its intro videos (EA's VP6 player: a 640x480 YUY2 overlay
  stretched to 1024x768, `UpdateOverlay` with `DDOVER_SHOW` every frame
  over two surfaces) and reaches its main menu; not yet watched by hand
  for smoothness or sound. Not on the Win98 driver.
  The scrambled and half-painted desktops it flashed before its videos
  were its mode switches: a new mode is now black for 750 ms (2026-12-27,
  `switch-black`, doc 15 "Mode switches do not flash"), checked frame by
  frame on the Air and by hand (user).
  The XP driver's line per surface and buffer is off by default since the
  same day (`log-surfaces=on`, doc 15); the 9x driver still logs its own:
  the switch is in the NT layer, as `core/` is in the prebuilt WDDM and
  Win98 drivers' source hashes.

- **Diablo II on the Voodoo 2 flashed the desktop at every change of
  screen** (2026-12-28, Win98, user). It closes Glide and opens it again
  between its 640x480 and 800x600 screens; the monitor is now black for
  1.5 s when the card lets go (`release-black`, doc 21 "Black when it
  lets go"), and the log says how long each gap was: 466 to 532 ms in
  the game. Checked with no guest, by `voodoo-guest` and by hand (user).

- **Diablo II 1.00 in Direct3D quits after its videos: known issue, not
  fixed** (2026-12-28, user's decision). The game overflows 32 bits above
  51.2 MB of free texture memory at 800x600 (doc 19 §47); its
  DirectDraw and Glide modes work, and the manual's Known issues page
  says so.

- **NFS Most Wanted: anti-aliasing** (2026-12-19). Its anti-aliasing
  never stuck: the driver's D3DCAPS3 was 0, the game read the missing
  `ALPHA_FULLSCREEN_FLIP_OR_DISCARD` as a card that needs
  `D3DSWAPEFFECT_COPY`, and `d3d9.dll` refuses COPY with multisampling
  (`D3DERR_INVALIDCALL`), so the game fell back to none and reset the
  slider. The driver now claims the bit, and D3DMULTISAMPLE_NONMASKABLE's
  quality levels are real sample counts, the host's 2 / 4 / 8 / 16 when
  its executor reports them (`d3dpt_ms_samples`, `d3d_ms_counts`; before,
  a NONMASKABLE surface was made with no multisampling at all, and the
  game's slider had only off and 4x). Its "Shadow detail" stays greyed
  out: the game enables it only for a PCI vendor it knows, a check in
  `speed.exe` behind its copy protection. Neither its data files nor its
  registry setting (`g_ShadowDetail`, reset to 0 at startup) reach it,
  so GAMEFIX has no fix for it. `-global d3dpt-vga.nvidia-id=on` in a
  machine's extra QEMU arguments shows games PCI vendor 10de with our
  device 3d00 (the INFs match both), and the option is then there. Found
  by a d3d9.dll proxy logging the game's queries, headless on a copy of
  an Italian XP; played by hand by the user (2026-12-19).

- **What hung QEMU on its way out?** Once, on the PC (2026-12-26, the
  user closing a DOS machine after a few resets and the Power Button), the
  player gave up after 15 s and the image lost the whole install. The disks
  are saved every 5 s since, and the next such exit writes every thread's
  stack to `player.log` (doc 11 "A QEMU that does not shut down"): read
  the `qemu` thread's first.

- **Crysis on XP** (2026-12-19 to 12-22; the reasons are in doc 15). It
  needs a 512 MiB board (**Video memory** on the machine form's Display
  page, doc 07; `vgamem_mb=512`), plus the new driver and the new
  executor. Not 256: that BAR lands at 0xE0000000,
  under the OpenGL pass-through's fixed windows, which hide the command
  window. Fixed, all in the driver and the executor:
  - the crash at a new game: the default board's 62 MiB heap has no room
    for its vertex buffers, and on 512 the view of the whole board did
    not fit in its address space (`D3DPT_HEAP_MAX`);
  - the menu's pointer, hidden while still (`GCAPS2_ALPHACURSOR`);
  - the crash loading a save from the main menu (`DELETEQUERY`,
    `resp_drop`);
  - anti-aliasing that reset to off (MSAA on the DX9 formats), High
    textures grey at 2.5 frames/s (ATI2), the quality shown as Custom
    (`DdGetAvailDriverMemory`);
  - 8x anti-aliasing at 23-25 frames/s, now at the 60 Hz limit
    (StretchRect on the host), its drops while shooting (the texture
    pool), and rainbow reflections after a texture quality change (small
    DXT and cube levels).

  Played by hand on Linux (KVM, RTX 5080 Laptop). The `guest-blits` check
  is new; it was run by hand (`D9CTEST -blits`), not in the guest stage.
  The small white dots between far palms at Low textures are the game's:
  `r_TexAtlasSize` goes from 1024 to 512 in the level and the palms'
  sprites are read at the new size from the old atlas until the device is
  reset.

- **Scarface on XP: dark patches of shadow on the characters** (2026-12-22;
  doc 15 "A back buffer's alpha"). A full-screen A8R8G8B8 back buffer lost
  its alpha, which the game uses to keep its shadows off its characters.
  The executor now keeps it; the driver and the protocol are unchanged.
  Played by hand on Linux. The new `guest-alpha` was run by hand on an XP
  copy, not in the guest stage. `D3DPT_DP2_TRACE` works again: it only
  ended a frame at a readback, and flips stopped being one in protocol v30.

- **Scarface on XP: the second run in a session froze after the intro**
  (2026-12-22; doc 15 "Queries"). The game exits with its queries alive;
  the driver lost them with the device object the mode switch replaced and
  numbered the next game's from 1 again, which the host refused. The
  executor now lets an XP or 9x query take a live one's handle (enough
  alone, with a driver already installed), and the driver's query table is
  global like its contexts. Any full-screen Direct3D 9 game with occlusion
  queries was open to it. Played by hand on Linux; the new `guest-query`
  hung before in two of three runs. The driver change was not run on Win98.

- **Vice City slow on a Windows host on 1.3.0** (the user, 2026-12-16).
  On the Mac the 1.3.0 slowdown was KosmicKrisp (Mesa patch 02), which a
  Windows host does not use; there it is not yet measured or explained.

- **Does `pit-guest`'s 13 % on the PC move with QEMU patch 102?** XP's
  clock lost a third of its ticks under a 1 kHz multimedia timer on
  Windows and Mac hosts; patches 102 (`dd6b4798`) and 103 (`bbcf5dc5`)
  fixed it (the `xp-clock` check; the user by hand on both, 2026-11-29).
  `pit-guest` skipped in that day's PC run (no FreeDOS floppy fetched).

- **GL on a Windows host.** The OpenGL pass-through runs there
  (`GLPROBE.EXE` in `base98-br` reads the host's renderer since the WGL
  fix, doc 12 "The WGL rule"), but no game has run on it. GLQuake is the
  user's next try.

- **Windows' own Direct3D 9 is unproved on the hosts it is for.** Both
  oracles match byte for byte on both backends, but only on an RTX 3090
  (ADR-007's second amendment). Expect gaps in pre-Broadwell Intel,
  Kepler and TeraScale drivers; next is a real title on such a host with
  `D3DPT_D3D9=system`.

- **Win98's ACPI standby does not come back** (doc 19 §41). Standby
  suspends the VM, input piles up in the embed queue (512 events, 151
  dropped, 20 s late on the user's run), and on wake nothing reprograms
  the adapter, so a blank text page idles back into standby.

- **Mortal Kombat 3 (DOS) dies on Start Game in a Win98 DOS box, and
  plays on pure DOS.** The user's report (2026-09-24): it looked
  timing-sensitive, and the 386DX combo got it a little further.
  Headless (`tools/win98-game-test.sh` on `base98-br`, the redump cue in
  the drive) the DOS box run is a DOS/4GW general protection fault right
  after "preloading fighter data", with EIP in the game's *data* object
  (a wild jump): the same unthrottled, with the precise retrace, and with
  every TCG fast path off (`x87-fast`, `sse-fast`, `simd-fast`,
  `rep-fast` and all nine `-accel tcg` switches), so not one of ours. The
  same install on the same image booted to DOS (`MSDOS.SYS`
  `BootGUI=0`, `OAKCDROM.SYS` + MSCDEX in CONFIG/AUTOEXEC, `MK3.EXE` from
  AUTOEXEC.BAT, unthrottled) plays: intro, fighter select, whole rounds,
  the round timer and the continue countdown at their own pace, and the
  Sound Blaster's own output (the CD's audio muted) recorded through
  `-audiodev wav`. A PCem report
  of the game going black on Start Game under Win9x, fixed by MS-DOS mode,
  is the same finding. Two things stood in the way and are fixed: the
  retrace (doc 06 "The display adapter") and the DOS drivers' "no disc"
  (patch 56). For the user: run it from a DOS family machine, or `SETUP
  /I 7` from the guest tools and open "2ksbox MS-DOS mode" on the desktop
  (doc 06 "DOS games in a Win98 DOS box"; the CD-ROM and `BLASTER` are
  there, and the game's SETSOUND then offers the SB16). Sound: the install has no
  `DIG.INI` (SETSOUND offers the Sound Blaster drivers only with a
  `BLASTER` variable, which the image does not set); a hand-written one
  (`SB16.DIG`, 220h/5/1/5) gets "Digital sound hardware not found" in the
  DOS box, where Blood and Duke find the card, and works on pure DOS.

- **`win98-winetest` leaves out `test_fog` and
  `test_texture_transform_flags`** (2026-12-11), as the rig's Win98 batch
  does: both read a float render target back through a null pointer
  (Win98's DirectDraw refuses the readback surface, doc 19 §45). Patch
  106's null-page fault made them crash in the 1.3.0 gate; before it TCG
  let the read through, and their keys in `w98-driver.txt` came from
  that. `docs/testing.md` (the guest stage).

- **Known failure on the Linux box**: `pit-guest` (the 15.6 ms-wait
  cases run the guest clock at 13 %, the same on a QEMU built without
  patch 56; the baseline in every Linux release gate since 1.0.0). On
  the PC it fails at times (Windows' own waits are 15.6 ms) and passed in
  the 1.0.0 gate. The Mac's host stage is green.

- **The zero-copy ring's frozen slot has no known cause.** `zc_probe()`
  repairs it; doc 12 §4 has what was ruled out and the suspects left.

- **3DMark 99 on the Windows PC: two threads** (M14/M11, `base98-br`,
  `scripts/win-voodoo-ab.sh`, log `build/win-voodoo-ab.log`; the FIFO
  hangs are fixed, doc 21 §9).
  - *A garbled loading screen*, seen once, usually the Fill Rate one. It
    is the 800x600 desktop on `d3dpt-vga` in stale bands, not a Voodoo
    frame. `vga:full-frames=on` does not change it, and no flips or
    executor batches run meanwhile, so the guest wrote those bytes. Next:
    which blit draws that background and where it reads from.
  - *The whole machine 3x slower after some guest restarts*, with no
    Voodoo (`no-voodoo`): 46.3, 46.7, 62.4, **15.0**, 37.8 fps across
    restarts in one player run, everything slower by the same factor. Not
    a context leak, the ring falling back to MMIO, or audio or input
    stalls. `d3dpt-vga` reports `N batches in 5.0 s, M ms of them in the
    executor`, and the script passes `-msg timestamp=on`. A flat host
    share with the rate halved points at the guest or the vCPU. Also
    check inside Windows (Performance tab: a file system not "32-bit"
    after hard resets) and the host's CPU use.

- **The NT side of the 3DMark2001 fixes is not re-run** (doc 19 §38):
  `xp-driver-test.sh install` installed no driver on a `winxp-m7`
  overlay (HEAD's and the previous driver alike), so BUMPTEST on XP is
  unmeasured. It matches the DRVINST Logo-dialog watcher bug fixed since;
  re-run with a current DRVINST.

- **A fault inside a DDI callback leaks the command-window lock** and
  freezes the session until the process dies (doc 19 §36). Accepted for
  v1 (user decision, 2026-09-16). The fix is an exception frame that
  releases the lock on unwind.

- **Win98 `SETUP /ALL` over an installed driver: `WININIT.INI [rename]`
  sometimes lacks the `SYSTEM\` entries** (`VOODOO=1
  tools/setup-guest-test.sh` on `~/vms/win98.qcow2`). All seven copies
  are staged and logged, but the INI read right after holds the four
  `INF\` renames and zero or one of the three `SYSTEM\` ones. Unknown
  whether the 9x profile cache had not flushed yet (`REBOOT=1` shows if
  the restart still applies them) or the renames are lost. That image's
  `SYSTEM\GLIDE*.DLL` and `FXMEMMAP.VXD` are read-only leftovers, so its
  three Voodoo marker checks fail regardless.

- **On the Cirrus, a VESA picture comes out in swapped blocks** (the user,
  in Duke Nukem 3D). The colours were the missing 4F09h, now fixed. Ruled
  out:
  - The chain-4 bug: in VBE modes both adapters map 0xA0000 as a RAM
    alias, so writes never reach `vga_mem_writeb`.
  - The window granularity: the Cirrus's 16 KiB is the hardware's, and
    `tools/vga-dirty-guest-test.py vesa cirrus` passes (`GRAN64=1`
    assumes 64 KiB, as the A/B).

  Untested hypothesis: Build's own Cirrus SVGA driver banks through
  GR9/GRB directly and may disagree with `cirrus_update_bank_ptr` about
  GR0B bit 5. Next: a test that drives those registers both ways round,
  or a log of the game's register writes.

- **Protected discs against the EDC-first cooked read: argued, not
  measured.** Re-run `discx scan` on the rig's protected dumps
  (`docs/tracks/m5-cdrom-backend.md` has the checks, doc 17 §2.5;
  `LIBDISC_NO_CORRECT=1` is the A/B).

- **The CD-ROM drive has no speed model.** It advertises 4x, `SET CD
  SPEED` does nothing, and a whole-disc read runs at hundreds of MB/s.
  `throttling.bps-read=` holds back a `.iso` but not a libdisc image.
  `tools/cd-rate-guest-test.py` shows the bytes do not depend on the read
  rate. Untested: whether a title that paces itself on CD reads minds a
  drive 100 times too fast. That needs a `speed=` on `ide-cd` both
  drivers honour (`docs/tracks/m5-cdrom-backend.md`).

- **Below the Vulkan floor: no real-user numbers.** Nobody has measured
  how many users are below DXVK's Vulkan 1.3 bar, or whether on such a
  host software Vulkan (lavapipe, "available, in software (slow)") beats
  the Wine executor (ADR-013/018, `launcherx --host-check`).

- **3D hand-off sync is `glFinish`** on both platforms. A fence would let
  the vCPU go on while the blit drains (doc 12).

## Next steps, in order

Each track's own order is in its track doc. This is the order across
tracks, plus the items no track owns.

0. **The review pass's last checks** (`tracks/review-fixes-windows.md`).
   The branch is on `main` (squashed 2026-10-26, `3e281956`), the WDDM
   driver published, and the result tested on Linux and the Mac (user).
   Left: the driver on 32-bit Windows 7, the player and launcher by hand
   on the PC, and the executor's GDI cache and limits in a long Windows
   11 session.

1. **M15, the Direct3D fallback on Wine** (ADR-018,
   `tracks/m15-wine-executor.md`). Steps 1–7 are done. Left: a game
   through the Flatpak's Wine add-on on a below-floor host, and the
   spike's two host tests on the rig's Linux Wine. A Windows host below
   the floor is not part of this; it runs its own `system32\d3d9.dll`.
   The Intel Mac app (ADR-019, built on the Air under Rosetta,
   `build-macos.md` "The Intel build") stays "untested" until an Intel
   Mac runs the reference scene; nobody here has one. The community
   build's floor, macOS 12 (`build-macos.md` "The floor"), was set
   before the AppKit launcher and holds until that launcher runs there.
2. **The measurements doc 22 still owes** (user decision, 2026-09-15).
   The Ryzen half of §6.2's games, including 3DMark2001 SE's high-detail
   Car Chase and Lobby as the benchmark for patch 47's inexact mode (+47 %
   and +15 % on the Air). Helper reach on x86-64, where it is the
   *always* case (`call [rip+pool]` from a PIE or a Windows EXE): a Linux
   / Win32 variant of patch 63 as the A/B through `tools/specbench`.
   Three QEMU builds from one tree behind a meson option (switches
   removed / hardwired on / switchable) to price the switches; later,
   "all off plus one switch". Not worth chasing: `bl` reach on the Mac
   (2 %).
3. **OpenGL pass-through (M3, doc 12).** Fence-based sync instead of
   `glFinish`, and a game on a Windows host (GLQuake). The Glide
   pass-through is gone (ADR-020, 2026-09-23); a Glide game on the DOS
   family runs on the Voodoo 2 and has not been tried.
4. **Display (M2, doc 03).** An answer for presets with no resolution
   override. XP's mode table fed from the player and a present
   signal in phase with its swapchain (M7). The player's own overlay
   controls: a snapshot (pause and the disc swap are its menus' since M22; doc 07).
5. **Windows host (M11's leftovers).** Moto Racer's speed on the PC
   (CPU-bound, not reproduced on Linux; M11 track doc). Live control
   over Winsock AF_UNIX on a real PC. The Store: the MSIX is packed with
   Partner Center's identity and certified (2026-10-17), the listing and
   steps are in the store repo; left for the user, the submission and
   screenshots of the player's window with games in it (never the
   guest-frame shot scaled up). Zero-copy frames are M26's (on `main`
   since 2026-10-24).
6. **M14, Voodoo 2** (its track doc, "Open, in order"): the glitched
   second Glide game, a client resuming on a dead ring, DxDiag's
   Direct3D 7 `GetDC` failure, the Windows build, Diablo II's
   numbers, patches 64 and 71 upstream.
7. **M10, Win98 driver** (its track doc, "Next steps"): the
   command-window lock (§36), the ACPI standby resume (§41).
8. **M12, music.** One dxdiag music run on Win98 with
   `LIBSYNTH_MIDI_LOG` and `LIBSYNTH_OPL_LOG` set (doc 20 §7.2). Then
   "MPU-401 Compatible" from Add New Hardware, the step Win98 needs
   before it plays MIDI to the port, and a host MIDI port (doc 20 §8).
9. **M6, launcher and packages.** `CDSHELF.EXE`'s Win98 (ASPI) run.
    The AppImage and the standalone Windows installer are dropped
    (ADR-028: binaries only through app stores). Flathub, revived
    2026-11-29 (user): the Flatpak is ready and on `main` (2026-12-05,
    the user's run from GNOME Software); left are a signed tag and the
    Flathub repository's manifest (`tracks/m6-launcher.md`). Since
    2026-12-09 (user) it builds no Open Watcom and no Windows Rust: the
    Win98 display driver and the guest agent are the PC's published
    builds, as the WDDM driver is (`windows-drivers.sh` `driver9x`,
    `agent`); publish them from the PC, then fill in the manifest's two
    `sha256`.
9a. **M19, the launcher on mitsuami.** The flip is done (2026-10-02);
    mitsuami is the crates.io release 2.7.0 (since 2026-12-27; macOS'
    `Group` cards not seen on the Mac yet; since 2.6.0 a Win32
    backend, which the launcher and the player build with
    `win32-fallback`, so a PC without the Windows App Runtime gets the
    classic controls; `MITSUAMI_BACKEND=winui` / `=win32` picks one;
    since 2026-12-26 also an unpackaged start before Windows 11 24H2
    (issue #13) and one after a start that WinUI crashed,
    `launcher-core/src/toolkit.rs`; run on the PC, 22H2 itself not yet;
    2.5.4 from 2026-12-10: a WinUI
    check box with no label is just the box, which took the gap out of
    the shader editor's parameters; 2.5.3 from 2026-12-07, WinUI's
    window-modal dialogs disable their owner; 2.5.2 from 2026-12-05,
    GTK's surface placed before the frame's paint; 2.5.1 from 2026-11-24,
    `c8c5b3a5`: remembered windows, crash notifications, the Windows
    message box; `tracks/m19-mitsuami-launcher.md`). Left: the macOS
    floor with the AppKit launcher. (The Flatpak's KDE add-on was
    removed on 2026-12-04, user.)
9b. **M22, the player on mitsuami.** Step 2: the pointer, the menus and
    the close alert on a real desktop
    (`tracks/m22-mitsuami-player.md`; mitsuami's tiled-window offset
    fixed by 2.5.2, user, 2026-12-05). Windows 11 on Arm's desktop (step
    7): the copies are down to what changed (2026-10-08) and the guest is
    not short of CPU (dwm 59 % of a core while a window moves); never a 1x
    guest screen (the user wants the window's pixels).
10. **M5, CD-ROM.** Triage FIFA 2002's no-match. Age of Mythology disc 1's
    image as a second SafeDisc 2 title (its original passes through M5h's
    drive). SecuROM from an image (needs DPM in `mds.rs`).
    Multisession. CHD. Win98's CD Player by ear. M5g: an MSCDEX run and El Torito
    (the stale-file rule is checked on the host only; a guest check would be flaky).
    M5h (on `main` since 2026-12-03, `4071e63f`; Age of Mythology, Zeus
    and Diablo II play from their original CDs): a disc put into the
    drive by hand reaching a running guest, the drive on TestFlight, then
    Windows hosts (`tracks/m5-hostcd.md`).
10a. **M20 step 5, our WDDM driver on Windows 11** (`tracks/m20-win11.md`;
    the video driver carried on by M25 since 2026-10-16). Explorer's XAML
    draws since DWM composes through M25's Direct3D 11 driver; the desktop
    follows the window (register set v12, 2026-10-22, doc 15); x64 and
    Arm Windows 11 have one adapter alone (QEMU patch 100, EDK2 patches
    04 and 05, doc 06), viogpudo added from the drivers disc at the first
    logon. Not yet run: a whole install to the first logon's viogpudo, x64
    setup on the new disc, the desktop following the window on Arm and
    through a launcher machine's own agent, a Windows 11 session
    recovering on `d3d9=system` (the Reset fix of 2026-10-22,
    `d3dpt-dp2-system`). Then `FRAMES` on the host's blank for 98 / XP
    (the user saw 3D games judder).
11. **M24, our viogpudo** (`tracks/m24-viogpudo.md`): on `main` since
    2026-10-09; the guest's blank follows the host screen's rate and
    phase on the PC, the Air and Linux (the user: "smooth" on each), and
    the drivers disc carries ours opt-in in `2ksbox\experimental-display`.
    Left: Smart App Control blocking test signing, Linux with two
    real screens, shipping (attestation signing or upstream). Not M24's
    but found there: the launcher has no way to delete a machine.
11a. **M25, Direct3D 10 and 11** (`tracks/m25-d3d11-umd.md`, "Next
    steps" and "Open"). The goal since 2026-11-26 (user): The Witcher 3 on
    its Direct3D 11 renderer in Windows 11 on Arm under HVF. Done: feature
    level 11_0 (2026-11-27, `47c3354b`), Heaven in Direct3D 11 at 200.6
    frames/s full screen on the PC, and Heaven on the Mac on our own
    KosmicKrisp (2026-11-29, `3001d9a1`). In order: Heaven's speed on the
    Mac (~7-15 frames/s windowed), geometry shaders on the Mac
    (KosmicKrisp has none; DXVK patch 02), a stepping-stone workload with
    a native Mac build, then the game. Off that path: Mesa patch 01
    upstream, DISCARD's present through Windows' system-memory
    redirection, multisampling's refused claims, the blank's ±2 ms,
    Windows 7's DWM on Direct3D 10.1 (a WDDM 1.1 kernel driver), Heaven in
    Direct3D 9 (1-3 frames/s), the PC's speed past the game's own thread.
12. **The finished tracks' leftovers.** M4: a decoder thread for the executor. M7: a shader title, a
    split-stream title, 3DMark2001's Nature for cubes, StarCraft on 8 bpp,
    a driver stage in `scripts/test.sh`.
    M8: a Direct3D title with and without `*-fast=off`. M9: binary32 at PC=24
    on aarch64 (0.49 s against PC=53's 0.38 s on the Air, not profiled). M16: the OpenGL ICD
    (step 8, left open by user decision), vertex texture fetch in a title (D3DFEAT9's row F proves the path on XP and Win98, 2026-10-21), a game's depth-texture shadows on Win98 (D3DFEAT9's row G proves the path on XP and Win98, 2026-10-22).
    M17: host vertex buffers for the draws, one HAL walk instead of two,
    the readback's wait (`tracks/m17-driver-perf.md`, `tools/w98-mp2.sh`).
13. **Releases** (`docs/release.md`, `scripts/release.sh`). The stores'
    listings are linked from `README.md` and the manual's `install.mdx`;
    the manual's release notes are the stores' *What's New*; App Store
    re-uploads take `package-macos.sh --build N` (`build-macos.md`); the
    notices and `licenses/` are `development.md`'s. v1.0.0 is tagged on
    `775833c6` (2026-10-17) and v1.1.0 on `40eb7822` (2026-10-18, the
    TestFlight fixes), each after the Linux, PC and Air gates (`pit-guest`
    the Linux baseline). v1.2.0 is tagged on
    `7419e486`, v1.3.0 on `67426258` (2026-12-11) and v1.3.1 on
    `301d02fe` (2026-12-17). **1.3.2** (version bumped 2026-12-19,
    user), a fix release for the Mac's KosmicKrisp: 1.3.1's Mesa patch
    02 (the revert of upstream's command buffers) crashed Windows 11
    out of GPU mappings, so patches 02 and 03 keep upstream's model and
    avoid its unrolls (Vice City's speed kept), and patch 04 releases
    the command allocators upstream never reset (Windows 11's memory);
    never released (user), its notes are in 1.4.0's. **1.4.0** (version
    bumped 2026-12-26, user): the Floppy menu, the PC speaker, the disks saved every 5 s, the
    performance overlay, XP's video overlay, Most Wanted's
    anti-aliasing, DWM's leak and the Win32 fallback. `stacks.rs`'s
    macOS half was never compiled: the Air's gate is its first build.
    Left: the metainfo date on the day of the tag, every gate, the tag,
    and republishing the prebuilt `wddm` and `driver9x` for the new
    version (`docs/release.md` "The version").
14. **The user manual** (`manual/`). Screenshots of the real windows,
    taken through `LAUNCHER_SHOT` and the player's headless dump so they
    never go stale.

## Gotchas

Cross-cutting traps, each as symptom → cause → rule. A trap that belongs
to one subsystem lives in its design doc; pointers are at the end.

### Building

- **A dependency's new release must not see its old headers.**
  `build-deps.sh` puts `-I$PREFIX/include` in `CFLAGS`, ahead of a
  source's own `include/`; OpenSSL 3.5.10 over an installed 3.5.9 failed
  on the PC (`PROV_R_ENTROPY_SOURCE_FAILED_*` undeclared in
  `provider_err.c`, the 1.3.0 gate, 2026-12-10). The OpenSSL recipe
  removes `$PREFIX/include/openssl` first; a library with the same
  trap gets the same line. The same goes for a subproject: glib 2.90.2
  found 2.90.0's libffi in the Windows prefix, fetched no subproject,
  and `package-windows.sh`'s notices had no libffi `LICENSE`
  (2026-12-11); the Windows glib forces the subproject
  (`--force-fallback-for=libffi`).
- **A Mac SDK newer than the floor declares functions the floor lacks.**
  Xcode 27's SDK declares `pipe2()` for macOS 27 and its libSystem
  exports it; glib's bare configure probe found it, so `qemu-img` and the
  player imported it weakly and jumped to NULL at startup on macOS 26
  (the 1.3.0 gate, 2026-12-10). `build-deps.sh` now builds every library
  with `-Werror=unguarded-availability-new`, as `configure-qemu.sh`
  already did, glib probes `pipe2()` through its declaration on macOS
  (`patches/deps/glib/01`), and `package-macos.sh` fails on a weak
  libSystem import it does not know. A Mac that runs the newer macOS
  passes every test with such a binary; only the packager's check sees it.
- **A mitsuami store action spawns with `Store::spawn`, never the free
  `spawn_local`.** The free one is cancelled with the caller's scope, and
  a button's scope goes when its branch of the view does: the profile
  list's Download button hid itself as the download began, its poll died
  with it, and the row stayed on "Downloading… 0.0 MB" (2026-12-10).
  Clone, snapshots and the disc shelf's pickers had the same pattern and
  now spawn in their stores too. A probe that calls an action from a
  long-lived scope never sees this; `profiles:download` presses from a
  scope it disposes at once.
- **A Mac library is matched by its leaf name.** A driver loaded as the
  SDK's `libvulkan_kosmickrisp.dylib` when the ICD named our build by
  full path: dyld answers a load with an image of the same leaf name
  already loaded or on `DYLD_LIBRARY_PATH` (the SDK's `lib/`). Our
  KosmicKrisp is `libvulkan_kosmickrisp_2ksbox.dylib`; check which one
  loaded (`vulkaninfo --summary`'s `driverInfo`) before trusting a run
  on a hand-built driver (2026-11-29, track M25).
- **An installed MSIX keeps its settings in its package and its
  machines outside it** (user, 2026-12-06): `discs.toml`, shader
  profiles, presets, the chosen machines folder and the logs in
  `%LOCALAPPDATA%\Packages\<family>\LocalState`, which an uninstall
  deletes; the default machines folder `%USERPROFILE%\2ksbox\machines`,
  which it leaves. Not `%APPDATA%`: its virtualisation applies only to a
  new folder, so beside a zip build's it wrote the real one, which
  outlived the app. `--paths`' `library` and `settings` lines;
  `build-windows.md` "The Store package".
- **On Windows, `scripts\win.ps1`'s MSYS2 login shell has
  `HOME=/home/<user>`, Git Bash `C:\Users\<user>`.** A tool found under
  `~` is in one or the other: Open Watcom was in the profile, so a
  `win.ps1 build` made a guest-tools ISO without `DRIVER9X\`, and SETUP
  told a Win98 guest "not on this disc" (2026-12-03).
  `build-driver9x.sh` now tries both, and `package-windows.sh` refuses
  an ISO without the Win98 driver. Likewise `build-windows.sh` now
  rebuilds libdisc and libsynth before QEMU's link, which ninja does not
  track (`undefined symbol: libdisc_read_raw_nowait`).
- **The repository moved to `github.com/Roboport-Tecnologia/2ksbox`
  (2026-10-05).** GitHub redirects the old `davidrios/2ksbox` URL, but
  a checkout made before the move (the Mac, the PC) should run `git
  remote set-url origin git@github.com:Roboport-Tecnologia/2ksbox.git`.
- **A new flag in `configure-qemu.sh` reaches a build only through a
  configure.** `build.sh` now reconfigures when that script is newer
  than `build/qemu/build.ninja` (it used to watch only the meson files):
  a checkout built before libpng and libjpeg were disabled kept linking
  them, and `no-optionals` failed on a build that was right when made.
- **Two builds must never share the `qemu/` tree at once.**
  `build-windows.sh` re-applies the patch queue while
  `package-flatpak.sh` copies the tree, and the copy fails deep in the
  compile with a header neither build uses. The outputs (`build/qemu`,
  `build/win/qemu-msvc`) are separate; the sources are not.
- **A build belongs to one checkout.** Never point `QEMU_BIN` or any
  `*_BIN` at another checkout's artefacts, configure into its `build/`,
  or run its scripts. That tests someone else's patch queue, and meson's
  recorded source path makes the other build compile *your* sources from
  then on (check `build/qemu/meson-logs/`' "Source dir"). Moving a
  checkout invalidates `build/` too: `scripts/build.sh -f`.
- **A source edit with no effect: is its directory in the stamp?**
  `scripts/build.sh` skips `prepare-qemu.sh` when the hashed inputs of
  `stamp_stale qemu-prepare …` are unchanged, so an overlay missing from
  that list rebuilds the *old* file silently (`libsynth/qemu` was). `-f`
  bypasses every stamp.
- **Removing a patch to A/B it leaves its edits behind.**
  `prepare-qemu.sh` restores only files a *current* patch touches, so a
  dropped patch's changes to other files, and its new files, survive.
  Use the patch's off switch if it has one; otherwise `git checkout`
  those files in `qemu/` and re-prepare.
- **`configure`: "found no usable distlib".** pip 26 vendors
  `distlib.scripts` but not `distlib.version`, which QEMU's `mkvenv`
  imports. Install the real `distlib` for that interpreter. Python is
  uv's 3.12; 3.14 works only with the real `distlib` (MSYS2).
- **An ISO older than its sources means a stage died.**
  `build-wrappers.sh` is `set -e` and writes the ISO last. On a Mac,
  Homebrew's mingw is a symlink, so `build-driver.sh` finds the DDK
  headers through `-print-sysroot`.
- **Guest binaries are msvcrt and `-march=pentium3`.** Modern mingw links
  the UCRT, which 9x lacks and XP never loads, and qemu-3dfx compiles for
  `x86-64-v2`; the scripts force and check both. Define `PSAPI_VERSION
  1`, or `psapi.h` binds Windows 7's `K32*` exports and XP's loader stops
  the process in a hard-error box before `DllMain`. Give `CreateThread`
  a thread id to fill in: 9x fails the call with NULL there, which NT
  allows (D3DFEAT9's loader thread never ran on Win98 until 2026-12-10,
  `win98-dx9`'s `F9-log`).
- **Host toolchain.** QEMU needs `--disable-werror`, `-fPIC` and
  `b_staticpic` for the shared library. On macOS every stage targets
  the community build's floor (`scripts/macos-floor.sh`, 12.0); a hand-run
  cargo needs `MACOSX_DEPLOYMENT_TARGET` exported, and a `cargo clean`
  after the floor rises (`build.sh` does both). The macOS link needs
  `qemu_default_main` (defined in `embed/libqemu_embed.c`) and our ld64
  export list.
- **Windows: `Unable to create index.lock: File exists`, the lock gone
  when you look.** A scanner holds the lock of the git that just exited.
  `prepare-qemu.sh` runs every git through `qgit`, which retries on that
  and nothing else. A retrying wrapper must pass git's stdout through
  (`2>&1 >&3` inside `{ } 3>&1`) or `ls-files` returns nothing.

### Running on a Mac

- **A GNU-only command in `test.sh` can end the run early with a green
  summary.** macOS has no `nproc`; the `cpus` check's `$(( $(nproc) …
  ))` was an arithmetic error, and bash drops the whole top-level `case`
  for that, so from 04d6e9cc to 2026-10-17 `test.sh all` on the Air
  stopped after `machine-details`. The summary still printed "0 failed"
  and the script exited 0. Count the stages (`==> guest stage`, `win98`, `win7`) in the
  log, and use `getconf _NPROCESSORS_ONLN` for a core count.
- **`/opt/homebrew/lib` on `DYLD_LIBRARY_PATH` kills every image
  decode** (`SIGBUS` at `0xbad4007` in `IIO_Reader_GIF`). dyld searches
  it by leaf name first, and on a case-insensitive disk it answers
  ImageIO's `libGIF` / `libPng` / `libTIFF` / `libJPEG` with Homebrew's.
  Put only `/opt/homebrew/opt/vulkan-loader/lib` there; unsetting it at
  run time is too late. `DYLD_PRINT_LIBRARIES=1` shows it.
- **A benchmark a third slower than the last is a far launch.** TCG's
  code buffer 8 GiB from the helpers turns every helper call into
  `movz/movk ×4 + blr` (x87 / SSE helpers at 0.55–0.65x). Patch 63
  reserves it near the image at load time. Check the JIT addresses in a
  `sample` before believing a difference, and use
  `build/specbench/noaslr` for runs that must repeat (doc 22 §5.0).
- **A DXVK program's memory is its peak footprint** (`/usr/bin/time
  -l`), not RSS, because GPU memory is the same RAM. SIP strips `DYLD_*`
  at every system binary, so put `env DYLD_LIBRARY_PATH=…` last in a
  wrapper chain. A producer that never waits outruns DXVK's deferred
  frees (a 16 GB Mac swapped for minutes; doc 14).
- **Never call `gl*` / `CGL*` / `IOSurface*` by link in the embed
  backend.** The symbol can bind to a GLX library that silently no-ops;
  `dlsym` from the OpenGL.framework handle.
- **Only the window server's private hot key mode takes Cmd+Tab and
  Ctrl+Up from the host** (`CGSSetGlobalHotKeyOperatingMode`, what UTM
  and VirtualBox call). Carbon's public `PushSymbolicHotKeyMode` is a
  stub on macOS 26 (reads back as pushed, changes nothing), and an event
  tap with Accessibility never sees those chords. Doc 03 "Input path".

- **The App Store's installer leaves the app's files compressed**
  (`ls -lO` says `compressed`), and `lseek(SEEK_DATA)` answers `ENXIO`
  at every offset of such a file. QEMU took it for one hole, so pflash
  loaded nothing and Windows 11 on Arm from TestFlight sat at "Guest has
  not initialized the display" with an all-zero flash (`xp /4x 0` over
  QMP; 2026-10-18). Patch 95; a check against an installed app needs
  its own copies, `ditto --hfsCompression` makes one (`compressed-file`).

- **macOS's open panel never shows a folder inside the app's sandbox
  container**: handed one, it opens at its last folder. So every launcher
  asks for its machines folder at start, and the App Store build's
  other answer is "Later", never the container (`library::chosen_dir`,
  doc 07; `library-folder`; 2026-10-18).

### The player and the QEMU thread

- **Never `exit()` while the QEMU thread is alive.** QEMU's atexit
  handlers race `qemu_cleanup` (`mutex->initialized` on macOS). The
  player joins the thread; headless paths use `_exit`. A guest power-off
  ends the loop while the UI still holds the handle, hence the stop /
  release handshake before `qemu_embed_destroy`.
- **An occluded window gets no swapchain image.** Per-frame work that
  must not stall (importing zero-copy slots) runs on the wake event.
- **A whole player that lags (pointer, menus, Close) with a guest that
  is fine is the UI thread waiting.** It was the draw's wait for the
  swapchain, 16.5 ms a frame on Windows at frame latency 1 (2026-10-16):
  player-mitsuami now draws on a thread of its own (`render.rs`) and
  Windows' frame latency is 2 (doc 03 "Latency budget"). Anything the UI
  thread waits on (the session's lock, `Render::resize`) is kept short.
  Measure before guessing: time `draw` and a 10 ms UI timer's lateness.
- **A crackle report: ask for the lines first.** `[audio] device asks for
  N frames`, `qemu-embed: audio:` and `[audio] the guest's mix went past
  full scale`. A timing fault and a clipping fault sound alike and read
  differently. Pacing design: doc 11; `tools/audio-glitch-test.py`
  (`STALL=`, `CDAMP=`) reproduces both.
- **The Windows player compiles its shaders with FXC** (2026-12-12).
  wgpu's default loads the first `dxcompiler.dll` on the DLL search path,
  whatever its version (the Vulkan SDK's `Bin` puts one on `PATH`), and on
  a user's RTX 2070 SUPER that lost the device at start-up ("the GPU
  didn't open (… Device(Lost))"); our PCs have none, so no test of ours
  saw it. DXC 1.7 to 1.9 on our RTX 3090 drew fine, so it was their DXC
  with their driver and GPU; a stand-in `dxcompiler.dll` that crashes
  showed the player under FXC never loads one. `WGPU_DX12_COMPILER=dxc` (or `auto`, wgpu's own choice) still
  overrides it; the log's `[gpu] … shaders compiled by` line says which ran.

- **Host shortcuts stay the host's in the Flatpak on sway.** The
  sandbox's Wayland socket carries a security context and wlroots hides
  the shortcut-inhibit protocol from it; the player says so on stderr.
  A limitation by decision (2026-09-23), with the X11 override in
  `development.md` "Flatpak" and the README. Doc 03 "Input path".

### Driving a guest headless

- **Wait for the guest, never a clock.** `tools/guestwait.sh` waits for a
  line our device wrote, QMP block stats going quiet, or a knock on the
  Run dialog answered on COM1 (`docs/testing.md`, "Driving a guest").
  `BOOT_WAIT` and friends are caps on giving up. A screendump is never
  evidence of life: `vga_draw_text` draws over a dead machine.
- **A frozen first frame with a blinking caret is a guest with no timer
  interrupt**, not a hung emulator. `info registers` twice (EIP
  unchanged), `info pic` (an unmasked `irr` bit with `isr=00`), `info
  lapic` (`LVT0 masked`). Win98's restart was this (patch 22).
- **A "hung" Win98 desktop may be idle and unrepainted**: EIP moving with
  `HLT=1` across two `info registers`. `hang.txt` from
  `win98-game-test.sh` has it.
- **XP's lazy writer holds small FAT writes for minutes.** A harness asks
  COM1, not the scratch disk, whether a command finished.
- **Four shell traps that read as the test failing.** A `pgrep -f` /
  `pkill -f` pattern that appears in the calling command matches the
  wrapper (and `pkill` kills the session's shell); use `patter[n]`. Find
  QEMU with `ps -C qemu-system-i386 -o pid=`, never `pgrep -x` (`comm` is
  truncated at 15 characters). A deep `OUT=` makes the QMP socket fail
  with `AF_UNIX path too long` and the run does nothing. Editing a bash
  script under a running instance breaks that instance.
- **`grep -c` prints `0` and exits 1**, so `$(grep -c x f || echo 0)` is
  `0\n0`.
- **The user's images are read-only.** Boot a qcow2 overlay or a copy;
  while an overlay runs, the backing file is write-locked. Never run two
  TCG guests at once on one box: they starve each other and a slow run
  reads as a failure.
- **End a Win98 run with the ACPI power button** (`system_powerdown`).
  Keystrokes die in a modal dialog, and a machine that does not power off
  leaves the FAT dirty, so the next boot is safe mode: no driver, empty
  logs, exactly like the thing under test failing. A failed boot does the
  same; let the safe-mode boot finish before trusting the next run.
- **Win98 runs under TCG, not KVM** (the family's default). Under `-accel
  kvm` Explorer dies at start ("illegal operation", then *SHELL32.DLL is
  linked to missing export SHLWAPI.DLL:GetFileAttributesA*), so there is
  no Start menu to drive.
- **A bare `qemu-system-i386` has no 3D and opens no window.** QEMU is
  built with no display, host-audio or extra backends (`configure-qemu.sh`,
  the `no-optionals` check; `--disable-dsound` needed patch 23), so
  pass-through is refused for want of a context provider. With no
  `-display`, QEMU starts a VNC server on `localhost:5900`. Look with
  `-display vnc=:0`, and play into `-audiodev none`.
- **A game that "freezes" is often showing a message box you cannot
  see.** The player falls back to the VGA surface after 1 s without a
  presented 3D frame. Headless, `SHOTS=` in the game harnesses shows the
  box and `DRW_AFTER=` the stacks (XP).
- **A glitch shorter than a second shows only in the player's own
  frames** (`PLAYER=1 PLAYER_SHOT_EVERY=6`). QMP screendumps come once a
  second, a headless console refreshes only when asked, and a screendump
  shows the VGA surface, frozen while 3D presents.
- **An API's own answer is not evidence; the device's is.** `mcicda`
  answers `status mode` from the state it commanded (Win98 said
  "stopped" while the drive played on), and a check that greps for a
  *line* proves nothing about the value in it. Ask the device (a trace)
  and the output (the wav, the pixels), and assert the value.
- **Headless changes timing, not just output.** With no device window
  DXVK's `Present` returns at once, so a busy-poll of a query starved the
  thread that had to answer it. Put `Sleep(1)` between polls. A cold
  pipeline cache is the load that makes such a race show.
- **A game that runs far too fast is presenting, not timing.** Era titles
  pace by `Flip`, so a flip that never blocks is a missing frame limiter.
  `d3dpt-vga: N page flips in 5.0 s` is the guest's real frame rate; no
  line means it blits to the primary. `DDFLAGS=32768` turns the vertical
  blank off for the A/B.
- **KVM `-cpu host` breaks Max Payne's level loading** ("Corrupt JPEG
  data": a CPUID-dispatched decoder). `-cpu pentium3` under KVM works.
  Prefer an era CPU model for games.
- **An XP game "crashes at startup" with `0xc0000142`**: a DLL of ours
  returned FALSE from `DllMain`. Either qemu-3dfx's `OPENGL32.DLL` could
  not open `\\.\MAPMEM` (FXPTL.SYS and the MAPMEM service missing:
  install SETUP's device-mapper component as Administrator; OpenGL needs it
  too).
- **A benchmark inside a DOS `.COM` keeps its data off the code page**,
  or self-modifying-code invalidation dominates the number.

### Windows guests

- **A Win98 guest whose taskbar clock stops and whose `Sleep`s never
  return** has a VMM that stopped dispatching global time-outs: the tick
  handler schedules the dispatch once, when the first time-out expires,
  and adds every later tick to the pending count at `[0xc001140c+0xc]`
  (`0xc0011418`, VMM 4.10.2222) until the dispatch runs. HMP
  `x /1wx 0xc0011418` twice: 0 or a few ms is healthy, a value growing with
  the system time (`0xc001141c`, ms) is this. Writing 0 there from the
  gdbstub (`gdbserver tcp:…`) brings the guest back. Cause unknown (open
  thread, 2026-12-19). The idle loop's
  `EIP=ff02ddcd` (`sti; hlt`) in every `info registers` sample is the
  other sign.
- **Win98 must be an ACPI install**, or PCI hot-adds (USB tablet, AC'97,
  NIC) are never seen and Device Manager shows "Plug and Play BIOS".
  Setup compares F000:FFF5 with 12/01/99; `prepare-qemu.sh` stamps the
  firmware 12/31/99 (the `bios-date` check), so a plain `SETUP` installs
  ACPI. Repair an older image in Device Manager (`build-macos.md`), don't
  reinstall.
- **"Windows protection error" on `d3dpt-vga`, fine on the Cirrus.** A
  display driver built before 2026-09-12 wants the register set exactly
  and refuses a newer adapter, and `*DisplayFallback=0` leaves no VGA.
  Boot on the Cirrus, run the ISO's `SETUP /ALL`, switch back. Newer
  drivers accept any later register set (doc 15).
- **A fresh XP on the inbox VGA driver goes black (or to an empty text
  mode) when the resolution is changed, and at our driver's install**,
  which restarts the display the same way. Not the adapter: QEMU's own
  `-vga std` did it too, and KVM did not. Patch 44's retired TLB table
  was dropped in name only and came back at the next `mov cr3` (the VGA
  window's topology flush, then XP's int10 call), fixed 2026-09-24.
  `tools/xp-driver-test.sh <image> vesa` is the check; `-accel
  tcg,tlb-retire=off` the A/B. A black screen on a mode change is a TCG
  switch before it is a device.
- **`ExitWindowsEx` from a console program never returns on 9x** and
  holds the Win16Mutex; a worker thread makes it worse. Call it from a
  process with no console. Since 2026-12-03 `SETUP` is a Windows
  program (a window with no arguments, windowless with them), because
  the console kept freezing on Win98, so it calls it itself (no more
  `/REBOOTNOW` re-exec). A 9x batch runs it as `START /W SETUP …` and
  reads `C:\2KSBOX\SETUP.LOG`: COMMAND.COM neither waits for a Windows
  program nor redirects it. The window, its install and its restart
  were run by hand on Windows 98 and XP (user, 2026-12-03);
  `setup-guest-test.sh` and `win7-aero-test.sh` have not run since the
  `START /W` change. `rundll32 krnl386.exe,exitkernel` restarts
  with a dirty FAT. The proof of a restart is a second SeaBIOS banner.
- **Never overwrite a loaded 9x driver file in place.** KERNEL reloads
  discarded segments from the new file at the old addresses. Stage it as
  `NAME.EX_` and rename it through `WININIT.INI` on the restart
  (`guest-tools/README.md`).
- **An ISA device of ours must not sit on IRQ 9.** PIIX4 puts the ACPI
  SCI there, so a line only the guest can lower is re-entered on every
  `IRET` until #DF and a triple fault, which looks like a spontaneous
  reboot. DOS masks IRQ 9 and never shows it. Prefer no interrupt line
  where none is needed (doc 20 §5.1).
- **A guest that bugchecks under WHPX and runs under KVM**: look in
  `player.log` for "Unimplemented handler (<eip>) for <X>". WHPX runs
  every MMIO access through QEMU's own x86 emulator, which lacks
  instructions KVM's has and steps over them silently. PUSH was one
  (patch 93, 2026-10-12: Warcraft III's gamma ramp, our XP driver's
  `push [regs+0xa00]`, an unbalanced stack, a BSOD).
- **A level-triggered interrupt lost for good under WHPX** (a TDR with
  every fence done, the device's IRQ status pending): WHPX's EOI exit
  broadcast to the IOAPIC without the BQL, racing a device's raise on
  another vCPU. Patch 94 locks it (track M25, on main since 2026-10-17).
- **A DX8 game whose models are missing only with `d3d9=system`**: look
  in `player.log` for `CreateVertexShader 0x8876086c` / `CreatePixelShader
  0x8876086c`. Windows' own d3d9 refuses shader version 1.0, which DXVK
  takes; the executor hands 1.0 on as 1.1 since 2026-10-25 (3DMark2001
  SE's Dragothic, doc 19 §39a).
- **A game that freezes in its own code with the fast path on and not
  with `x87-fast=off`**: an x87 bug, not the device. Vice City's was
  `fcomp m32/m64` popping twice on the slow path (patch 06, fixed
  2026-10-25; doc 13 "Follow-ups"). `info registers` a few times over QMP
  shows the loop; `tools/x87-fuzz-guest-test.py` finds the sequence.
- **"Expected VxD version 1.4, got 1.2" from a Glide game on the Voodoo
  2**: the guest's `SYSTEM\FXMEMMAP.VXD` is our (qemu-3dfx's) 1.2, not
  3dfx's 1.4. A SETUP run while the card was off put it there; since
  2026-10-25 SETUP never replaces a newer one. Copy 3dfx's back from its
  driver package (doc 21, "Our guest tools stay out of its way").

### Devices and corruption

- **What the guest writes is read once.** Shared memory (the command
  window, a header in VRAM) can change between a check and its use when
  another vCPU runs beside the device (any accelerator but TCG): copy it
  or read the field once, as `d3dpt_exec_submit` and `d3d_dma_append` do
  (doc 14 "Transport").
- **An interrupt a guest cannot acknowledge costs the line, not one
  interrupt.** On the edge-triggered i8259 every later assertion into the
  held line is lost silently (doc 20 §5.2). `info irq` counts rising
  edges, so a count that stops while the device still raises is this.
  Diagnose with `-d trace:pic_set_irq`, `trace-event-set-state
  memory_region_ops_write` over QMP for the ten seconds that matter, and
  the device's own status read from the monitor (`o` / `i`).
- **A crash that moves from victim to victim is memory corruption: A/B
  the TCG switches before the driver.** Win98 dying in `SETUP` was patch
  44's `uint16_t` TLB list wrapping, and one lucky control cost an
  evening. Use `-accel tcg,<switch>=off` per patch, repeat every control,
  and catch the reset with `-action reboot=shutdown,shutdown=pause -d
  cpu_reset`, reading the blue screen out of VRAM.
- **A QMP medium change must pass `force`.** Without it a guest that
  locked the tray (XP, for any open handle) gets an eject *request*, the
  command is refused, and the swap lands whenever the guest lets go.

### Where the subsystem traps live

- The WGL rule (a `wgl*ARB` call with no context faults): doc 12.
- The Win98 display driver: the text page behind the linear frame buffer
  (doc 19 §15), `pnpdrvr.drv` and the INF's `DelReg` (§16), `__loadds`
  and 32-bit register access (§14, §18), the DOS box's repaint (§29),
  Mode X for 320×200 (§30).
- The XP driver's dxg rules, the DirectX 6 flip chain, untracked GDI
  writes: doc 15.
- The CD drive: how each Windows stops a CD (doc 17 §5.4), and `libdisc`
  never asserting on a disc's values (doc 17).
- x87 precision modes and the batteries: doc 13. SSE: doc 16.
- A slang preset smearing its edges (`clamp_to_border`): doc 03.
- The macOS bundle: `build-macos.md` "The app".
- The Windows launcher (MSVC, WinUI 3, the App Runtime), the DLL
  closure, the Store package: `build-windows.md`.
