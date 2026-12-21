# 2ksbox

2ksbox ("two-kays-box") runs Windows 98, Windows XP,
Windows 7 and DOS the way the machines of the era did, and Windows 11
beside them.
Period 3D games run accelerated on your GPU, the picture goes through a
CRT shader instead of a blurry stretched rectangle, and the CD-ROM drive
runs raw dumps of the discs you own, copy protection included.

Built on a patched QEMU. Runs on Linux, Windows and macOS.
Free software, GPL-2.0.

## What it does

- **A machine library, not a command line.** The launcher creates a
  Windows 98, Windows XP, Windows 7, Windows 11, DOS or "Other" (BeOS,
  a period Linux, OS/2) machine from a short wizard with defaults for
  each family. Each machine opens in its own player window.
- **Real 3D in the guest.** DirectX 1 up to 9 through our own
  paravirtual display adapter and driver, OpenGL passed through to the
  host, and an emulated 3dfx Voodoo 2 running 3dfx's own driver for
  Glide games. Quake II, Unreal Tournament, GTA
  Vice City, Max Payne and Need for Speed: Porsche Unleashed all run.
  On Windows 7 the same driver gives Aero. On Windows 11, an
  experimental 2ksbox adapter gives Direct3D 9, 10 and 11 games your
  graphics card.
- **Windows 11.** A modern machine with UEFI, Secure Boot and a TPM
  2.0, so stock install media works with no setup tricks. x64 on a
  Linux or Windows PC, Arm on a Mac. The clipboard goes both ways, and
  a folder of your computer's can be shared with it.
- **A CRT on your monitor.** The guest's own framebuffer, at its native
  resolution and aspect (320×200 included), through a libretro slang
  shader chain, with shader profiles and a live preview in the launcher.
- **Your discs.** cue/bin (music tracks as OGG, FLAC or MP3 too),
  CloneCD, Alcohol, ISO, and any folder on your disk served as a CD.
  Every machine shares one disc shelf; swap discs while a machine runs,
  from the launcher, the player's menu or inside the guest. CD audio
  plays. Your computer's own CD or DVD drive can be a second drive in
  the guest, and GOG game installers are unpacked onto the shelf for
  the old Windows that can't run them.
- **Music.** A Sound Blaster 16 with a real OPL3, and an MPU-401 with
  General MIDI (a bank is included) or a Roland MT-32 (bring your own
  ROMs).
- **Gamepads.** Your PlayStation, Xbox or Switch controller reaches the
  guest as a generic USB controller or a DOS gameport joystick.
- **Snapshots and clones.** Named snapshots ("fresh install", "before
  game X") and one-click copies of a whole machine.
- **DOS at period speed.** A DOS machine's processor is throttled to a
  chosen rate for speed-sensitive games (not yet widely tested).

Not the goal: cycle-accurate emulation of specific chipsets (that is
86Box and PCem) or piracy. Use only your own install
media, licences and disc dumps.

## What you need

| Host | Requirements |
|---|---|
| Linux | An x86-64 machine with GTK 4.10 or newer. KVM for near-native XP, Windows 7 and Windows 11 (optional; Windows 98 is emulated on purpose). A GPU with Vulkan 1.3 for the fast Direct3D path. Without it, Direct3D runs through Wine on the host if Wine is installed; with neither, the guest has no Direct3D (OpenGL and the Voodoo 2 still work). |
| macOS | Apple Silicon. The App Store build needs macOS 26 or newer; a build of your own runs on macOS 12 or newer. The era's guests are emulated (no x86 virtualization on these Macs) and still run faster than a period PC; Windows 11 on Arm runs under the Mac's hypervisor. The fast Direct3D path needs macOS 26; on older releases Direct3D runs through Wine if it is installed, and with no Wine the guest has no Direct3D (OpenGL and the Voodoo 2 still work). |
| Windows | 64-bit Windows 10 or 11 with the Windows App Runtime 2.4 or later. WHPX (the Windows Hypervisor Platform) accelerates XP, Windows 7 and Windows 11 when it is enabled (Windows 98 is emulated on purpose). Without Vulkan 1.3, Direct3D runs on Windows' own Direct3D 9. |

You also need install media for the guest operating system (your own
Windows 98, XP, 7 or 11 CD or ISO, a DOS floppy or CD) and, for games, dumps of
your own discs.

## Getting 2ksbox

Ready-to-run 2ksbox comes through the app stores: the
[Mac App Store](https://apps.apple.com/app/2ksbox/id6819470979) and the
[Microsoft Store](https://apps.microsoft.com/detail/9NVNN81VKF05). This repository is the
source, and building it yourself is supported on every platform: once
the tools are installed the build is one command, and it produces the
same launcher, player and guest-tools disc as the store builds.
Distributions and others are welcome to package it (see
[TRADEMARKS.md](TRADEMARKS.md) for the name).

## Building from source

### 1. Install the tools

**Linux.** Developed on Arch; the Debian/Ubuntu column was checked on
Debian 12 and 13 and Ubuntu 24.04 and 26.04.

| Purpose | Arch | Debian / Ubuntu |
|---|---|---|
| Compilers and build tools | `base-devel git ninja meson pkgconf` | `build-essential git ninja-build meson pkg-config autoconf automake libtool` |
| QEMU's libraries | `pixman zlib libffi mesa libx11` | `libpixman-1-dev zlib1g-dev libffi-dev libgl-dev libx11-dev` |
| The launcher (GTK 4.10 or newer) | `gtk4` | `libgtk-4-dev` |
| Direct3D executor (optional) | `vulkan-headers vulkan-icd-loader glslang` | `libvulkan-dev glslang-tools` |
| Direct3D through Wine, for a GPU without Vulkan 1.3 (optional) | `mingw-w64-gcc wine` | `g++-mingw-w64-x86-64 wine` |
| Guest tools disc (optional) | `mingw-w64-gcc nasm xorriso` | `gcc-mingw-w64-i686 nasm xorriso` |

QEMU gets a GLib of its own: the build downloads GLib, PCRE2 and libslirp
(and libtpms with OpenSSL, for Windows 11's TPM) and builds them for
it, which needs meson 1.4 or newer. Debian 12 and Ubuntu 24.04 package
older ones; there, `uv tool install meson` (uv is
below) gives a newer one.

The launcher draws with the system's GTK 4, so a machine that only
runs 2ksbox needs GTK 4 itself (Arch `gtk4`, Debian/Ubuntu
`libgtk-4-1`); the development package above brings it.

The guest tools disc also needs **Open Watcom v2** for the Windows 98
display driver. Unpack the `ow-snapshot.tar.xz`
of its [latest CI release](https://github.com/open-watcom/open-watcom-v2)
into `~/.local/opt/open-watcom`, or point `WATCOM` at it. Without it the
disc is built minus those two, and a Windows 98 machine then has no
display driver.

Then install Rust and uv from their own installers. uv provides the
Python QEMU's build wants; a system Python 3.8 to 3.13 works too with
`QEMU_PYTHON` set to it. Ubuntu 26.04's system Python is 3.14, which
QEMU's build refuses, so there uv is required.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
curl -LsSf https://astral.sh/uv/install.sh | sh
```

**macOS** (Apple Silicon):

```sh
xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ninja meson pkg-config gnu-sed uv   # build tools; the app's libraries are built from source by the build
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Optional on macOS: `brew install mingw-w64 nasm xorriso` and Open Watcom
(as above) for the guest tools disc, `brew install autoconf automake
libtool` for Windows 11's TPM, `brew install llvm lld` for Windows 11 on
Arm's firmware, and the Vulkan SDK with KosmicKrisp
for the Direct3D executor on macOS 26 (the recipe is in
[docs/build-macos.md](docs/build-macos.md)).

**Windows.** The launcher (WinUI 3) builds only on Windows, with
Visual Studio's C++ tools, so the Windows package is made on a Windows
PC in MSYS2 (step 5).

### 2. Get the source

```sh
git clone --recurse-submodules --shallow-submodules https://github.com/Roboport-Tecnologia/2ksbox
cd 2ksbox
```

If you cloned without submodules, run
`git submodule update --init --depth 1`.

### 3. Build

```sh
scripts/build.sh
```

That builds everything this machine has the tools for: QEMU, the Rust
programs, the launcher, the Direct3D executor and the guest-tools
disc. The first build takes about fifteen minutes and several
gigabytes; later ones redo only what changed. The closing summary lists
every stage as built or skipped, with the missing tool for a skipped
one. A skipped optional stage means a missing feature, not a broken
build: install the tool and run the command again.

Check two lines in the summary:

- `mitsuami` must be built, or there is no launcher.
- `guest` should be built. Without the guest-tools disc there are no
  guest drivers, and a machine has plain VGA and no 3D.

After every `git pull`, run `scripts/build.sh` again.

### 4. Run it

```sh
launcher-mitsuami/target/release/launcher-mitsuami
```

Nothing has to be installed: the launcher finds the player, QEMU, the
firmware and the guest-tools disc in its checkout. Machines, discs and
profiles go under your user data directory
(`~/.local/share/2ksbox` on Linux, `~/Library/Application Support/2ksbox`
on macOS).

### 5. Windows

The launcher is a WinUI 3 program built with MSVC, so the package comes
from a Windows PC. With MSYS2, rustup's `stable-x86_64-pc-windows-msvc`
toolchain and Visual Studio's C++ tools installed, in PowerShell from
the checkout:

```powershell
scripts\win.ps1 build --msys2-deps   # once: what the build needs from MSYS2
scripts\win.ps1 build
scripts\win.ps1 package
```

The result is `build/win/package/2ksbox-<version>-windows-x86_64.zip`.
Unzip it anywhere and run `2ksbox.exe`; it needs the Windows App
Runtime 2.4 or later, which Microsoft installs once per PC. The details
are in [docs/build-windows.md](docs/build-windows.md).

## First run

1. **Shader presets.** The first time the launcher starts with no
   shader collection, it offers to download libretro's. Say yes: the
   starter profiles are made from it. A source checkout already has it.
2. **Create a machine.** **New Machine** opens the machine's settings:
   family (Windows 98, Windows XP, Windows 7, Windows 11, DOS, Other),
   name, memory, processor, disk, display, sound, install media and the
   rest. The defaults suit the family; change anything later in the
   machine's settings.
3. **Install the operating system.** Point the install media at your
   Windows CD image and start the machine.
4. **Install the guest tools.** Open the **Disc Shelf**, pick
   *Add* > *Guest tools ISO*, and put it in the machine's CD drive. Inside the
   guest, run `SETUP.EXE` from that drive (`D:\SETUP.EXE /ALL` from the
   Run box installs everything this Windows can use: the display driver,
   the device mapper, the OpenGL pass-through, the disc-shelf program),
   then restart. `SETUP /LIST` shows what is on the disc; its
   `README.TXT` explains every folder.
5. **Take a snapshot.** Open the machine's **Snapshots** window.
   "Fresh install" is the one you will keep coming back to, especially
   on Windows 98.

## Playing games

- **Install from your dumps.** Add the disc image (or a folder) to the
  disc shelf, put it in the drive, install in the guest. For multi-disc
  installs, swap discs from the launcher, the player's *Machine* >
  *Disc* menu, or from inside the guest with
  `CDSHELF.EXE` (a DOS box has `CDSHELF.COM`), which the guest tools
  install.
- **DirectX 1 up to 9 games** run through the display driver, nothing to
  copy per game. On Windows 98, install DirectX 9.0c first; 98 SE's own
  DirectX 6.1 gets DirectDraw but no Direct3D.
- **When the host has no Direct3D for the guest** (no Vulkan 1.3 and no
  Wine), the guest has none either: the 2ksbox adapter keeps its 2D and
  DirectDraw, and OpenGL games and the Voodoo 2 still run. Installing
  Wine on the host brings Direct3D back.
- **Glide games** (3dfx) run on the emulated Voodoo 2: turn it on in the
  machine's settings and install 3dfx's own Voodoo 2 driver in the guest.
  The game then uses its own Glide against a real card.
- **OpenGL games** (Quake II and friends) get `OPENGL32.DLL` next to the
  game's EXE: `SETUP /GAME 3 <game folder>`, or copy the disc's
  `OPENGL\` folder.
- **Speed.** On an M1 Mac or a Ryzen 5700X the emulated machine is
  roughly a 1.7 GHz Pentium 4 (circa 2001), and both the M1 and an
  RX 9060 XT with the Ryzen ran era games at comfortable frame rates.
  The *Emulation optimizations* switches ship at the settings that
  measured best; they are for troubleshooting, not tuning.
- **Too fast, too slow, or wrong colours** usually means the game wants
  another setting: a slower processor on a DOS machine, a different
  display adapter, a sound card it knows. The wizard explains each
  choice.

## Day to day

Keys in the player window:

| Keys | What |
|---|---|
| Ctrl+Alt+G | release the mouse grab (a click grabs it again) |
| Ctrl+Alt+M | seamless mouse off and on while the machine runs |
| Ctrl+Alt+K | hand the host's own shortcuts (the Windows key, Alt+Tab) back to the host, or to the guest again |
| Ctrl+Alt+Shift+D | Ctrl+Alt+Del in the guest |
| Ctrl+Alt+Shift+F | windowed full screen on and off |
| Ctrl+Alt+S | save the guest's own frame as a PNG, in your Pictures folder's `2ksbox` (the Mac App Store build and the Flatpak: the machines folder) |
| Ctrl+Alt+Shift+S | save what the window shows (scaled, through the CRT shader) as a PNG, in the same folder |
| Alt+F4, Ctrl+Q | close the window; it asks first, since that stops the machine at once |

On macOS, Ctrl+Alt is ⌥⌘ and Ctrl+Q is ⌘Q.

Windows machines use a "seamless" mouse by default: the host pointer is
the guest's cursor and the window never grabs. For games that want a
real PS/2 mouse, turn it off with *Machine* > *Seamless Mouse*
(Ctrl+Alt+M) while it runs, or for good in the machine's settings.

- **Shaders** names a preset plus your parameter overrides, with
  a live preview against a screenshot. A machine picks a profile by name,
  or stays on "(default)", which is whichever profile you mark **Default**
  (CRT Aperture after the first download; "No default" means
  no shader).
- **Clone** copies a machine whole, disk and snapshots, under a new
  name.
- **Gamepads.** A machine's settings choose whether a pad appears in the
  guest as a USB controller (Windows 98 SE, Me and XP see it with no
  driver), a DOS gameport joystick, or keyboard keys.
- **Music.** A machine's settings choose its sound card and its MIDI
  port. General MIDI plays through the included bank or one of your own.
  The MT-32 needs your own ROMs, which you point the launcher at.

## When something goes wrong

- **A machine that won't start, or crashes,** says why: in an alert,
  or in a notification once its window has gone. Clicking the
  notification selects the machine.
- **"Something is missing."** `2ksbox --paths` (`launcher-mitsuami
  --paths` in a checkout) prints where this build looks for each companion program
  and file. `2ksbox --diagnose` prints the same plus what it found of
  this host's 3D, and writes it to `launcher.log` beside the machine
  library. Attach that log to a bug report. On Windows,
  `2ksbox-debug.bat` in a build of your own does both from a console
  window.
- **The Direct3D note in the machine's settings** says what this host
  gives the guest's Direct3D. Without Vulkan 1.3 it is Wine on the host
  (slower; the note names the Wine package if none is installed), and
  with no Wine there is no Direct3D. Neither is an error. Keep the
  2ksbox adapter anyway: only its Direct3D
  needs the host, and everything else it does still beats the Cirrus.
  "In software (slow)" means a software Vulkan driver was found; a game
  may be faster the other way, so try both.
- **The Windows key and Alt+Tab still go to the host, in a Flatpak on
  sway** (and other wlroots compositors). The sandbox never gets the
  protocol that hands shortcuts to a window, so the title says they are
  the host's. Run the app under X11 instead, once:
  `flatpak override --user --nosocket=wayland --socket=x11
  com._2ksbox._2ksbox`. GNOME and KDE may not need this.
- **A black desktop or a stop after a display-adapter change.** Windows
  wants a driver for the new adapter. If the guest tools were installed
  before the change, Windows finds it on the next boot; otherwise switch
  back, run `SETUP /ALL` in the guest, and switch again.

## Documentation

- [The user manual](https://roboport-tecnologia.github.io/2ksbox/):
  installing, your first machine, discs, 3D games, controllers,
  snapshots, the CRT look, music, Windows 11 and troubleshooting. Its
  source is `manual/`.
- [docs/06-guest-machines.md](docs/06-guest-machines.md): what each
  machine family is, its defaults, and what to expect from it.
- [docs/07-frontend.md](docs/07-frontend.md): the launcher and the
  player in detail (the library, the wizard, snapshots, the disc shelf).
- [docs/development.md](docs/development.md): the developer guide, with
  the design documents, the build stage by stage, every player option
  and environment variable, packaging and diagnostics.
- [docs/build-macos.md](docs/build-macos.md) and
  [docs/build-windows.md](docs/build-windows.md): the platform
  specifics.

## License

GPL-2.0. The player links QEMU in-process and is GPL-2.0-only. The
launcher is GPL-2.0-or-later. The licence text is in [COPYING](COPYING)
and every third-party component is listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

"2ksbox" and its logo are trademarks of Roboport Tecnologia (David
Rios Gomes Ltda); the GPL covers the code, not the name.
[TRADEMARKS.md](TRADEMARKS.md) says what you may do with it.

2ksbox collects nothing and connects to the internet only for the
shader download you accept and for a machine whose network you turn on:
[docs/privacy.md](docs/privacy.md).

If you package or redistribute the player, read the licensing section of
[docs/development.md](docs/development.md) first. Its dependency tree
contains Apache-2.0 crates that GPLv2 cannot formally combine with.
