# Building and packaging for Windows

Everything Windows is built **natively on a Windows PC** (ADR-026):
from PowerShell through `scripts\win.ps1`, which runs each bash script
in MSYS2's MINGW64 shell for you, with Visual Studio's C++ tools beside
it ("Building on Windows" below), and the zip and the MSIX are rolled and
checked there too, by Windows itself. The cross build from Linux
(`scripts/win-cross.sh` and its Fedora container) was retired on
2026-10-03. What builds each part is under "The toolchains".

The package runs on the user's PC (Ryzen 9 5900X, RTX 3090), 3D guests
included; what has run there is in `docs/tracks/m11-windows-host.md`.
Names and the install layout are in doc 07.

## The short version

```powershell
# on the PC, in PowerShell from the checkout ("Building on Windows"):
scripts\win.ps1 build             # qemu-msvc rust mitsuami exec wddm edk2 virtio guest
scripts\win.ps1 run               # the launcher, out of the checkout
scripts\win.ps1 test              # scripts/test.sh all
scripts\win.ps1 package           # the zip, checked on this PC
scripts\win.ps1 package --msix    # ... and the Store's MSIX layout ("The Store package")
```

In a MINGW64 shell the same are `scripts/build-windows.sh`,
`scripts/win-run.sh launcher`, `scripts/test.sh all` and
`scripts/package-windows.sh`.

The artefact is `build/win/package/2ksbox-<version>-windows-x86_64.zip`,
for testing and for whoever packages from source: the project ships
Windows binaries only as the Store's MSIX (ADR-028).
Windows output goes to `build/win/`, `target/x86_64-pc-windows-gnu/` and
`target/x86_64-pc-windows-msvc/`,
never `build/qemu` or `target/release`, so a checkout holds both builds.
The *sources* are shared: never run `build-windows.sh` (which
re-applies the patch queue) while another build reads `qemu/`
(00-status, "Building").

## The toolchains

| Part | Built with | Why |
|---|---|---|
| the package's QEMU, `libqemu-embed-i386.dll`, `qemu-img` (`build/win/qemu-msvc`) | MSYS2's clang targeting `x86_64-pc-windows-msvc`, Visual Studio's headers and the static C runtime, lld-link; its libraries static from `build-deps.sh` | everything the package ships is MSVC (ADR-026's third amendment), so it carries no runtime DLL ("QEMU under MSVC") |
| `libdisc`, `libsynth` (inside QEMU) | Rust `x86_64-pc-windows-msvc` (`scripts/cargo-msvc.sh`) | QEMU's own ABI |
| `launcherx`, `discx`, `synthx`, `tools\wgl-probe.exe` | Rust `x86_64-pc-windows-msvc` (`scripts/cargo-msvc.sh`) and `cl`, static C runtime | everything that does not link into QEMU is MSVC (ADR-026's second amendment) |
| `2ksbox.exe` (`launcher-mitsuami`), `2ksbox-player.exe` (`player-mitsuami`) | Rust `x86_64-pc-windows-msvc`, static C runtime | WinUI 3 needs MSVC (ADR-023, ADR-025); the player imports the embed DLL by name |
| DXVK's `d3d9.dll`, `d3dpt_exec.dll` | Visual Studio's `cl`, static C runtime, in the environment `scripts/msvc-env.sh` sets up | DXVK throws C++ exceptions out of `Direct3DCreate9`, which only an executor built by the same compiler catches, so the two moved to MSVC together (ADR-026's amendments). QEMU loads the executor by name; only C crosses that edge. DXVK under MSVC needed patch 15 ("DXVK under MSVC" below) |
| the guest-tools ISO | MSYS2's i686 GCC with Linux's i686 runtime, Open Watcom | Windows 9x and XP guests; modern MSVC targets neither |
| `d3dpt-dp2-test.exe`, `launcher-capi`'s check in `test.sh` | MSYS2's GCC, Rust `x86_64-pc-windows-gnu` | test programs only, never shipped: the executor's host test loads the MSVC executor across two C runtimes, which only C crosses |
| the WDDM driver | the Enterprise WDK 10.0.19041, and for Windows 11 on Arm VS 2022 17.8+ with its ARM64EC build tools (the user-mode drivers) and viogpudo's toolchain (the kernel driver) | Windows 7 and 32-bit kernel drivers; ARM64X, which VS 2019 cannot build; an Arm kernel driver Windows 11 on Arm loads ("The WDDM driver") |
| our viogpudo (track M24) | Visual Studio 2022 with the WDK 10.0.26100 from NuGet | ARM64 and x64 Windows 11 kernel drivers; the NuGet kit needs no EWDK ISO ("Our viogpudo") |

QEMU's libraries are ours (`build-deps.sh`), not MSYS2's, which are
mingw's; libslirp is among them: every launcher machine asks
for `-netdev user`, and a QEMU built without it dies with "network
backend 'user' is not compiled into this binary" while configure only
said `slirp support: NO`; `package-windows.sh` boots its BIOS check
machine with `-netdev user` (libslirp is linked statically, so no import
table shows it).

`build-windows.sh` configures QEMU only when `build/win/qemu-msvc/build.ninja`
is missing, the QEMU release changed, or a meson file, `configure-qemu.sh`
or `build-deps.sh`'s `.pc` directory is newer than the last configure.

The mingw QEMU (`build/win/qemu`, MSYS2's clang against msvcrt) and the
winit player built on it were removed on 2026-10-11, after two days
deprecated (user, 2026-10-09: "those are not shipping anymore, there's
no reason to test them and not the shipping ones"). A checkout's old
`build/win/qemu` and `target/x86_64-pc-windows-gnu/release/player.exe`
are unused and can be deleted.

## What each stage produces

| Stage | Output | Notes |
|---|---|---|
| `qemu-msvc` | `build/win/qemu-msvc/{qemu-system-i386,qemu-img,qemu-io}.exe`, `libqemu-embed-i386.dll`, and `libqemu-embed-x86_64.dll` (Windows 11's) | the package's QEMU: prepares the tree, `build-deps.sh`, then `configure-qemu.sh` when it never has or its inputs moved, then `ninja` ("QEMU under MSVC"); a directory from another QEMU release configures afresh; WHPX in i386 through patch 84 (Acceleration) |
| `rust` | `target/x86_64-pc-windows-msvc/release/{launcherx,discx,synthx}.exe` | the tools are MSVC (`scripts/cargo-msvc.sh`, rustup's `stable-x86_64-pc-windows-msvc`), skipped without it |
| `mitsuami` | `launcher-mitsuami/target/release/launcher-mitsuami.exe`, `player-mitsuami/target/release/player-mitsuami.exe`, `player-mitsuami/target/qemu-x86_64/release/player-mitsuami.exe` | the package's `2ksbox.exe`, `2ksbox-player.exe` and `2ksbox-player-x86_64.exe` (ADR-023, track M22; the last `--features qemu-x86_64`, Windows 11's, track M20); their own workspaces; MSVC ("The launcher") |
| `exec` | `build/win/dxvk/src/{d3d9/d3d9,d3d11/d3d11,dxgi/dxgi}.dll` (copied beside the executor as `dxvk_d3d9.dll`, `dxvk_d3d11.dll`, `dxvk_dxgi.dll`; the last two are the executor's Direct3D 10 / 11 side, M25), `build/win/d3dpt/d3dpt_exec.dll`, `build/win/d3dpt-dp2-test.exe`, `build/win/wgl-probe.exe` | DXVK (patch 08's headless WSI), the executor and the offscreen-GL probe, MSVC; the executor's host test (mingw, so it proves the C-only boundary across two C runtimes). Skipped without Visual Studio's C++ tools |
| `wddm` | `build/wddm/x86/{d3dptkmd.sys,d3dptumd.dll,d3dpt11.dll,d3dptkmd.inf}`, and `build/wddm/x64` for Windows 11 with the x86 user-mode drivers beside them as `d3dptumd32.dll` and `d3dpt11_32.dll` for 32-bit processes (WoW64; unsigned; `wddm-install.ps1` test signs it in the guest), and `build/wddm/arm64` for Windows 11 on Arm (the kernel driver ARM64, the user-mode drivers ARM64X, the x86 ones beside them) | Windows 7's WDDM driver through a mounted EWDK, or the published build for these sources without one ("The WDDM driver") |
| `edk2` | `qemu/pc-bios/2ksbox-x86_64-{code,vars}.fd` | Windows 11's firmware (`build-edk2.sh x86_64`, track M20): OvmfPkgX64 with Secure Boot and no SMM, which WHPX lacks, built with Visual Studio 2022 (EDK2's `VS2022` toolchain in a batch file of the script's), MINGW64's nasm, iasl built once from ACPICA's pinned source with msbuild (MSYS2's bison and flex), and the Python launcher's 3.12 (EDK2's BaseTools refuse MINGW64's). Fetches EDK2 and its submodules (~400 MB) once; its own stamp |
| `virtio` | `build/virtio-win/2ksbox-drivers-x64.iso` | Windows 11's drivers disc (`build-virtio-win.sh x64`), as on Linux. Downloads virtio-win's ISO once; needs xorriso and the agent's `x86_64-pc-windows-gnu` target |
| `guest` | `guest-tools/out/guest-tools-*.iso` | host-independent, rebuilt when its sources move (`build.sh`'s stamp) |

## The package

A Windows package is **one folder**, not a Unix prefix: executables at
the top, every DLL beside them (where the loader looks), data
directories under it.

```
2ksbox.exe  2ksbox-player.exe  2ksbox-player-x86_64.exe  qemu-img.exe
libqemu-embed-i386.dll  libqemu-embed-x86_64.dll  d3dpt_exec.dll  dxvk_d3d9.dll
pc-bios\  soundfonts\  guest-tools\  shaders\  tools\  doc\
2ksbox.ico  2ksbox-debug.bat
```

`launcher-core/src/paths.rs` takes the executable's directory as the
prefix, with `pc-bios\` as the marker. User data lives in
`%APPDATA%\2ksbox\data` (from an installed MSIX, the machines in
`%USERPROFILE%\2ksbox` and the settings in the package's own storage;
"The Store package").

**Both programs are windowed** (`windows_subsystem = "windows"`), or a
double-click opens a black terminal. So the package provides:

- a console for the debug verbs: `launcher-core/src/console.rs`
  attaches the launching one and starts every child with
  `CREATE_NO_WINDOW` and none of the launcher's standard handles. A
  windowed program started from a terminal (`win-run.sh launcher`) gets
  that terminal's handle numbers without its console; with WinUI up they
  can name objects Windows will not duplicate, and a child that inherits
  them fails with "The request is not supported" (os error 50; a new
  machine's `qemu-img create`, 2026-10-09). So no `status()` there:
  `output()`, or the player's log;
- a home for the player's output, `%APPDATA%\2ksbox\data\player.log`;
- somewhere for a failure to go. `launcher-core/src/fatal.rs`, the
  launcher's first call, writes `launcher.log` beside `player.log` with a
  milestone per start-up step (the last line names the step that died),
  and a panic hook files message, location and backtrace and shows a
  message box (mitsuami's `fatal_error`, handed to `fatal::install`). `--diagnose` writes `--paths` and `--host-check` there.

Every Play writes the player command line, quoted for a shell, into
`launcher.log` as `[player] …`, into the head of `player.log`, and to a
terminal if there is one. DXVK's own log, `2ksbox-player_d3d9.log`, goes
beside them too: the launcher sets `DXVK_LOG_PATH` to the data directory
unless the caller set one, because DXVK otherwise writes into the working
directory, which for a double-clicked launcher is the package's folder.

**`2ksbox-debug.bat`** runs the launcher through `start "" /b /wait`
(cmd does not wait for a windowed program, and that form does not pass
redirection on, so output comes from the program's own files) and
writes `2ksbox-debug.log` with the exit codes and a copy of
`launcher.log`. **A missing `launcher.log` is itself the answer**:
nothing of ours ran, and the exit code says why (`0xC0000135` a missing
DLL, `0xC0000142` an initialiser, `0xC0000005` a fault).

**A verb ends the process with `TerminateProcess`, not `exit`**
(`launcher_core::console::exit_after_verb`): it has written everything
by then, and no global destructor runs after its DLLs are gone. The Qt
launcher (retired 2026-10-02) printed every `--paths` and `--diagnose`
answer and then died with `0xC0000005` in a Qt destructor that way.

**No runtime DLL ships.** Everything in the package is MSVC with a
static C runtime (ADR-026's third amendment, 2026-10-04), QEMU's
libraries linked into it, so every DLL a staged binary imports is
Windows' own (`kernel32`, `opengl32`, `d3d9`, the `api-ms-win-*` sets).
`objdump` walks the staged binaries' import tables, and a second pass
their strings for DLL names (what is loaded at run time: Fedora's SDL2
once `LoadLibrary`ed SDL3); any name MSYS2's `/mingw64/bin` has fails
the package, because a mingw binary slipped in. Until then the walk
shipped the mingw QEMU's closure, 16 DLLs.

### The checks

**`package-windows.sh` runs the staged package** on Windows itself
("Packaging on Windows"), from outside the checkout with an empty
environment:

- the launcher's `--paths` must answer inside the package;
- the player's `--companions` must name the staged executor and
  `dxvk_d3d9.dll` (loaded by name, in no import table);
- the display driver's host test must draw through that pair and read
  the right pixels (skipped without a Vulkan device), and on the PC's
  own `system32\d3d9.dll`;
- the packaged `qemu-img.exe` must write a qcow2;
- no staged binary imports or names a mingw DLL, and none of the MSVC
  ones imports `vcruntime*` / `msvcp*` (they link their C runtime
  statically; "The launcher");
- the launcher must draw its window, and the player must run a machine
  with a General MIDI port and `-netdev user` to its BIOS and quit, from
  outside the package folder, and the x86_64 player (Windows 11's) a q35
  machine under TCG the same way.

### Packaging on Windows

The binutils are MSYS2's own (`objdump`, `strings`), and its
`/mingw64/bin` is what the mingw check compares against; Windows'
Vulkan loader is exempt although `/mingw64/bin` carries one
(`vulkan-1.dll` must be the GPU driver's).

The checks run the package itself, from its folder, with `PATH` holding
only `%SystemRoot%`'s directories, so a DLL missing from the package
fails here instead of being found in MSYS2. `LAUNCHER_DATA_DIR` points
the launcher's data (library, `launcher.log`, the check's machine) at a
scratch directory, because Windows' known folders, not the environment,
place `%APPDATA%`. The `LAUNCHER_PACKAGED=1` check has to see the real
`%USERPROFILE%\2ksbox` as the machines' folder, but writes nothing
there: with no package, its settings and log go to the temporary
directory. Since the
checks run from the package's folder, anything written into the working
directory would ship: `DXVK_LOG_PATH`, `%ProgramData%` (without which
NVIDIA's driver makes `NVIDIA Corporation\umdlogs` there) and
`%LOCALAPPDATA%` point at the scratch directory, and the staged tree is listed before and after; a new
entry is removed and fails the package.

The launcher's window is `LAUNCHER_SHOT`, which starts WinUI 3 and the
Windows App Runtime (the window shows for a moment), and `wgl-probe`
answers for the PC's real GL.

The first run with the mitsuami launcher (2026-10-02) passed every
check but one: 16 mingw DLLs where the Qt launcher needed 71, the window
drawn, the C runtime static. The one is the executor's open thread on
the system d3d9 (00-status).

## Which Direct3D 9 the executor runs on

DXVK, as everywhere (ADR-007). On Windows only, the **system's own
Direct3D 9** is the fallback for a host below DXVK's Vulkan 1.3 floor
(pre-Broadwell Intel, Kepler and older, TeraScale; ADR-007's second
amendment has the reasons). DXVK stays the default and the only
rasteriser a frame is compared against.

```sh
D3DPT_D3D9=auto      # DXVK, then the system library if DXVK opens no adapter
D3DPT_D3D9=dxvk      # DXVK or nothing
D3DPT_D3D9=system    # this PC's own d3d9.dll (%SystemRoot%\system32, by full path)
```

A machine says it as `-device d3dpt-vga,d3d9=<which>`, written by the
form's **Direct3D** row; the launcher resolves `auto` from its own
Vulkan probe, the only side that can tell software Vulkan from a real
device. The environment variable wins over the property, which is how
the two are compared on one host. DXVK is loaded only as
`dxvk_d3d9.dll`, never by the system's name.

**Both host tests run on both backends, and that is the check** (the
backend's first version had no oracle and drew black on a user's PC):

```sh
export D3DPT_EXEC_LIB=build/win/d3dpt/d3dpt_exec.dll
export D3DPT_DXVK_LIB="$PWD/build/win/d3dpt/dxvk_d3d9.dll"
for b in dxvk system; do
  D3DPT_D3D9=$b build/win/d3dpt-dp2-test.exe out-dp2-$b.bmp    # the display driver's checks
done
```

Both must PASS, and the two BMPs should be byte-identical (they were on
the RTX 3090).

### DXVK under MSVC

DXVK and the executor are built with Visual Studio's `cl` (2026-10-04,
ADR-026's second amendment), so a C++ exception DXVK throws (a host with
no Vulkan device, `test.sh`'s `exec-no-device`) is caught by the
executor rather than ending QEMU. `scripts/msvc-env.sh`, sourced, puts
`cl`, `link`, `rc` and the SDK on `PATH` with `INCLUDE`/`LIB` from
`vcvars64.bat` (found by `vswhere`); `configure-dxvk.sh --windows` and
`build-d3dpt-exec.sh --windows` source it, and `build-windows.sh` runs
DXVK's ninja inside it. A `build/win/dxvk` configured before the move
(no `.2ksbox-cc` saying `msvc`) is configured afresh. Both DLLs link the
C runtime statically and import only system DLLs; `package-windows.sh`
checks that. The host test `d3dpt-dp2-test.exe` stays mingw on purpose:
it opens the executor across two C runtimes, so anything but C crossing
that edge fails there.

The first MSVC DXVK failed 8 of the oracle's 127 checks (the fixed
function on a two-stream declaration, cube and volume textures) with
every CPU-side value identical to the mingw build's. The cause was an
upstream bug that only MSVC's STL reaches: `DxvkGraphicsPipelineVertexInputState::eq`
overwrote a `false` from the attribute comparison with the divisor
loop's result, so two vertex layouts with the same counts and divisors
compared equal. libstdc++'s `unordered_map` compares the stored hash
before calling `eq`, MSVC's does not, so only the MSVC build reused the
wrong pipeline (one `vkCreateGraphicsPipelines` fewer in a
`VK_LAYER_LUNARG_api_dump` diff of the two builds). DXVK patch 15 fixes
it. An MSVC-only rendering difference is most likely another such `eq`:
diff the two builds' API dumps before reading code.

### QEMU under MSVC

QEMU builds against MSVC's runtime (2026-10-04, user: "see if you
can also make qemu compile on msvc"), in `build/win/qemu-msvc`; since
the same day it is the QEMU the package ships (`build-windows.sh
qemu-msvc`, a stage of every default run; ADR-026's third amendment),
and since 2026-10-11 the only Windows QEMU (the mingw one it was built
beside is gone). By hand:

```sh
scripts/build-deps.sh               # zlib, pcre2, glib, pixman, libslirp, libepoxy
scripts/configure-qemu.sh
ninja -C build/win/qemu-msvc        # in any MINGW64 shell
scripts/test.sh all
```

The two scripts find Visual Studio themselves (`scripts/msvc-env.sh`),
and configure writes what the build needs of it into the build
directory: its header and library directories as `-idirafter` and
`-Wl,-libpath:` flags (8.3 short names, since configure splits its
flags on spaces; `-idirafter` and its directory as two words, since
MSYS2 rewrites the `/PROGRA~1` in a joined `-idirafterC:/PROGRA~1`; not
`-L`, which meson's own link checks hand lld-link as an unknown `-L`;
clang finds no UCRT here on its own), and the libraries' `.pc`
directory as meson's `pkg_config_libdir`, so a regeneration under a
plain `ninja` does not take MSYS2's mingw glib. A build directory
configured before 2026-10-04's fix wants `msvc-env.sh` sourced first
(`fatal error: 'sys/types.h' file not found` otherwise), or configuring
again. GLib's two include directories also go in as `-isystem`: its
headers test `#if __GNUC__`, which this target leaves undefined, and
QEMU's `-Wundef` otherwise prints four warnings for every file that
includes `glib.h`. Clang drops pkg-config's `-I` for the same
directory, so QEMU's own code keeps the warning.

- **The compiler** is MSYS2's clang targeting `x86_64-pc-windows-msvc`
  (its GNU driver, since QEMU's flags are GCC's; Visual Studio ships no
  clang-cl here), with Visual Studio's headers, the UCRT and the static C
  runtime (`-Db_vscrt=mt`), linked by lld-link. Not `cl`: QEMU is GNU C
  throughout (statement expressions, `typeof`, `__attribute__`).
- **The libraries** are ours, static, from `scripts/build-deps.sh` on
  Windows into `build/deps/x86_64-msvc`, with clang-cl (glib's meson
  takes only an MSVC-syntax compiler for MSVC). MSYS2's are mingw's. The
  embed DLL then imports nothing but Windows' own DLLs. libslirp's and libepoxy's `.pc` files gain the
  define that stops their headers declaring `dllimport`
  (`LIBSLIRP_STATIC`, `EPOXY_PUBLIC=extern`); libslirp has a patch
  making iconv optional (`patches/deps/README.md`); libepoxy's EGL half
  builds against `third_party/khronos/EGL`.
- **QEMU's side** is patch 83 (`patches/qemu/README.md`): POSIX headers
  mingw has and the UCRT lacks (`qemu/include/msvc/`, functions in
  `util/oslib-msvc.c`), compiler-rt's 128-bit division, `setjmp` without
  unwinding, and the enums. **MSVC's ABI makes every enum an `int`**:
  an enum bit-field one bit short reads back negative (`TCGTemp.kind`
  turned `TEMP_CONST` into -4 and TCG aborted in `la_bb_end`; the Sound
  Blaster raised no interrupt), and an enumerator past `INT_MAX` is
  truncated. `QEMU_ENUM_UNSIGNED` types those enums, and the MSVC build
  makes the three warnings that find them errors, so a QEMU bump that
  adds one fails to build rather than to run.
- **WHPX** needs the Windows SDK 10.0.26100 (its VMX capability codes);
  `configure-qemu.sh` stops on an older SDK rather than build without it
  (user).
- Not built under MSVC: `qemu-nbd` (POSIX threads), the guest agent
  (lld-link refuses its two resource objects), bzip2 (dmg's bz2 chunks).
  None ships.
- `libqemu-embed-*.dll` keeps mingw's `lib` prefix, the name the players
  import (`raw-dylib`), found on `PATH`. `scripts/win-run.sh launcher`
  (or `player`, `qemu`) puts `build/win/qemu-msvc` there; the launcher's
  players inherit it, and its `qemu-img` comes from the same directory
  (`LAUNCHER_QEMU_IMG_BIN`). `qemu-img.exe` imports only Windows' DLLs.

**Tested (2026-10-04):** QEMU's own unit tests, 99 of 99 (the RCU ones
with the arguments meson gives them, the subprocess ones with glib's
`gspawn-win64-helper.exe` beside them); `scripts/test.sh all` with the
MSVC build, which takes the MSVC build for the host checks and the guest
tools (`tools/guestwait.sh`, `tools/qemuhost.py`; XP's Direct3D frames
among them): 47 passed, 1 failed, 28 skipped, the same checks as the
mingw build's run the same day (`sharing` fails on both: `qemu-vdagent`
needed spice-protocol, which Windows then built without). The checks that
boot a machine through a player skipped there (no player built in that
checkout); by hand, `player-mitsuami` with `build/win/qemu-msvc` first on
`PATH` boots the XP machine (`launcherx --print-args`, through an
overlay) to its desktop, `PLAYER_DUMP` frame #3000 after 53 s, the mingw
DLL's run 52 s with the same frame. Not done yet: a real speed
comparison.

**Iterating on the device alone.** A change to `d3dpt/hw/` (or
`d3dpt_proto.h` / `d3dpt_fb.h`) moves `build.sh`'s prepare stamp, and a
prepare restores every patched file, so the next `qemu-msvc` stage
recompiles most of QEMU (~20 min on the PC). While iterating, in
MINGW64, do what prepare's overlay step does and let ninja take only
what changed (seconds):

```sh
rsync -rc --delete --exclude d3dpt_proto.h --exclude d3dpt_fb.h --exclude d3dpt_exec.h d3dpt/hw/ qemu/hw/d3dpt/
rsync -c d3dpt/d3dpt_proto.h d3dpt/d3dpt_fb.h d3dpt/exec/d3dpt_exec.h qemu/hw/d3dpt/
ninja -C build/win/qemu-msvc -j 4 qemu-system-i386.exe qemu-img.exe qemu-io.exe \
  libqemu-embed-i386.dll libqemu-embed-x86_64.dll
```

The player picks the new embed DLL up from `build/win/qemu-msvc` (it
imports it by name). The stamp still says a prepare is owed, so the next
`build.sh` / `build-windows.sh` does the full one; a `D3DPT_PROTO_VERSION`
bump also needs the `exec` stage (M25, 2026-11-27).

## OpenGL for a Win98 guest

A Win98 guest's 3D is qemu-3dfx's Mesa pass-through, which needs a GL
context **inside the embed library**, where there is no window. On
Windows `embed/mglcntx_embed.c` uses WGL with a `WGL_ARB_pbuffer`
standing in for the window (doc 12). `TESTS\GLPROBE.EXE` in a Win98
guest on the user's PC reads `NVIDIA GeForce RTX 3090/PCIe/SSE2`.

- **Every ARB call borrows a context.** An ARB entry point called
  through libepoxy with no context current *faults* (GLQuake took the
  process down; doc 12, "The WGL rule").
- **One window remains**, a 1×1 popup never shown: WGL reaches pixel
  formats and extension entry points only through a window's DC, and
  `wglCreatePbufferARB` takes one to name the device.
- **`mglcntx_mingw.c` is split, not weakened.** qemu-3dfx's own WGL
  backend stays for `qemu-system-i386.exe`, but a COFF weak external is
  not an ELF weak definition, so the backend sits behind
  `MESAGL_WGL_BACKEND` and patch 10 compiles it into the emulators alone
  (patch 31 has the Linux/macOS side). `strings` is the check: the
  emulator has the WGL backend's messages, the DLL the window-less
  one's, neither the other's.
- **`tools\wgl-probe.exe`**, shipped in the package, runs the pbuffer
  sequence with no QEMU and prints where it stops. Run it first when a
  Win98 guest gets no 3D. It answers "will this driver give me an
  offscreen pbuffer", not "does our dispatch survive" (it resolves its
  pointers with a context current).

## The launcher

`2ksbox.exe` is `launcher-mitsuami` (ADR-023): WinUI 3 through
mitsuami. The same stage then builds `player-mitsuami` (track M22),
which the package ships as `2ksbox-player.exe` (2026-10-03), MSVC as
well. It runs the MSVC QEMU, in the package and in a checkout, where a
launcher starts it once built. Each
links a static C runtime. `package-windows.sh` checks both import no Visual C++ runtime DLL, and
runs the staged player from outside the package folder on a machine
with a General MIDI port to its BIOS and a clean exit, which is WinUI
3, Direct3D 12 on its surface, QEMU's DLL and the packaged SoundFont at
once. `build-windows.sh mitsuami` builds it in
MSYS2's MINGW64 shell with `cargo +stable-x86_64-pc-windows-msvc` (Visual
Studio's C++ tools must be installed; `rustup toolchain install
stable-x86_64-pc-windows-msvc` once), into
`launcher-mitsuami/target/release/`.

- **Coreutils' `link` shadows Microsoft's.** MSYS2's `/usr/bin` has a
  `link.exe` of its own, found before Visual Studio's ("link: extra
  operand"), so the stage runs cargo with `/usr/bin` and `/bin` off
  `PATH`. `/mingw64/bin` stays, for `windres`.
- **A static C runtime** (`-C target-feature=+crt-static`), so the exe
  imports no `vcruntime140.dll`, which no Windows comes with; the
  packager checks it stays that way. It talks to the player and QEMU
  only through a command line, so the two C runtimes never meet.
- **The Windows App Runtime 2.4 or later** is a framework package that
  Microsoft installs once per PC. mitsuami adds it to the process at
  start (a dynamic package dependency); without it the launcher's log
  says to install it. The zip cannot carry it; the MSIX declares it
  (`PackageDependency` on `Microsoft.WindowsAppRuntime.2`), and the
  Store installs it with the app.
- **The icon and manifest** come from `packaging/windows/win-icon.rs`,
  as for the player: on MSVC `windres` writes a `.res` that Microsoft's
  linker takes as it is, and the linker makes no manifest of its own
  (`/MANIFEST:NO`). WinUI starts with that manifest (checked
  2026-10-02).

## The Store package

The Microsoft Store takes a Win32 app as an **MSIX**, which is the
staged folder above plus a manifest and four logos, so the Store package
is the zip's contents and nothing more. `scripts/package-msix.sh
<staged>` writes that layout under `build/win/package/msix/` and packs
it; `package-windows.sh --msix` runs it after the zip's checks.

- `packaging/windows/AppxManifest.xml.in` is the manifest: a full-trust
  desktop app (`runFullTrust`, because the launcher spawns the player and
  QEMU runs in-process) with `internetClient` for the first-run preset
  download, on Windows 10 2004 and later, x64.
- `packaging/windows/Assets/` holds the logos at the sizes the Store
  checks (44, 50, 150, 310×150), derived by `scripts/gen-icons.sh` like
  every other icon. Windows' icons are the monitor alone on
  transparency, with no teal plate (user, 2026-10-17), from the Icon
  Composer document's monitor layer.
- `2ksbox-debug.bat` is left out: an installed package's folder is
  read-only. The launcher's log is where it always is.

Packing needs `makeappx.exe` and `makepri.exe`, which are the Windows
SDK's (the script finds the newest under `Windows Kits`). `makepri`
writes the `resources.pri` through which Windows finds the taskbar's
own sizes of the 44 px logo, `Square44x44Logo.targetsize-N_altform-unplated`
(and `lightunplated`, the light taskbar's): without them the taskbar
scales the 44 and draws it on a plate of the accent colour (2026-10-17). `makeappx` validates the manifest and every path it names, so a
pack that succeeds is structurally what the Store's upload check
accepts.

```sh
scripts/package-msix.sh build/win/package/2ksbox-<version>-windows-x86_64
```

**Identity.** An MSIX carries the publisher's identity, and the Store's
comes from Partner Center: reserve the name `2ksbox` there, and its
*Product identity* page gives the package name, the publisher
(`CN=<GUID>`) and the publisher display name. Pass them as `--identity`,
`--publisher`, `--publisher-display` (or `MSIX_IDENTITY`,
`MSIX_PUBLISHER`, `MSIX_PUBLISHER_DISPLAY`); an upload whose values
differ is refused. Without them the script fills in a development
identity (`CN=2ksbox-dev`) that installs only sideloaded. The version is
four numbers, `Cargo.toml`'s plus a fourth. For a Store identity it is
`.0`: the Store keeps that number for itself and each upload must be
higher than the last accepted one. For the development identity it
counts up on every pack (`build/win/package/msix-revision`), because
Windows refuses to install a package whose version it already has, and
a development package is installed over and over; only the newest
package is kept in the folder.

**A sideload**, to run the package as the Store would install it. The
Store signs its own uploads, so an upload stays unsigned; a sideload is
signed with a certificate whose subject equals the manifest's publisher
and which the PC trusts. `scripts/win-sideload.ps1` does all of it:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/win-sideload.ps1            # newest build/win/package/*.msix
powershell -ExecutionPolicy Bypass -File scripts/win-sideload.ps1 -Check     # ... and read back where it keeps its library
powershell -ExecutionPolicy Bypass -File scripts/win-sideload.ps1 -NoInstall # sign only, no administrator
powershell -ExecutionPolicy Bypass -File scripts/win-sideload.ps1 -Remove    # uninstall; the library stays
```

It reads the identity out of the package, makes (once) a certificate in
the user's store with that publisher as its subject, trusts it in
`LocalMachine\TrustedPeople` through one UAC prompt (the only step that
needs an administrator), signs a copy (`*-sideload.msix`) and installs
it; the app is then in the Start menu. With `-Check` it also runs the
installed launcher's `--diagnose` **with package identity**
(`Invoke-CommandInDesktopPackage`, given the executable's full path: a
bare name resolves against the caller's directory) and reads the
`library` line back out of the `launcher.log` it wrote: the line must
be `%USERPROFILE%\2ksbox (packaged)` and the log must be in the
package's `LocalState`, or the script fails. The check is off by default because it starts the
app, which an install does not need (user). `package-msix.sh --pfx` is
the same signing for a PFX of your own. The Windows App Certification Kit runs against the installed
package (`appcert.exe test -appxpackagepath <msix> -reportoutputpath
report.xml`), and certification runs the same checks, so run it before
an upload.

**What differs from the zip: the machines in `%USERPROFILE%\2ksbox`,
the settings in the package.** An uninstall must leave the user's
machines and their disks, and take the settings with it, or a user has
no way to clear them (user, 2026-12-06). A packaged app's writes to
`%APPDATA%` are **virtualised** into
`%LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming`, which an
uninstall deletes, but only where the folder is new: beside a zip
build's `%APPDATA%\2ksbox` they went to the real folder and outlived
the app. The `unvirtualizedResources` capability would turn that off,
but Microsoft reserves it for its partners' games (it "could compromise
the system's ability to uninstall cleanly"), so it is not declared.
Instead the launcher asks Windows whether it runs with package identity
(`GetCurrentPackageFullName`, `paths::packaged()`) and, when it does,
keeps:

- **the default machines folder** at the profile root,
  `%USERPROFILE%\2ksbox\machines` (`paths::library_home`), as VirtualBox
  keeps `VirtualBox VMs` there: not virtualised, not synced by OneDrive
  as `Documents` is, and untouched by an uninstall;
- **everything else** (the chosen machines folder, `discs.toml`, shader
  profiles, downloaded presets, the window's state, `launcher.log`,
  `player.log`) in the package's own `LocalState`,
  `%LOCALAPPDATA%\Packages\<family>\LocalState` (`paths::data_dir`,
  `GetCurrentPackageFamilyName`), which Windows deletes on uninstall and
  does not virtualise.

`2ksbox.exe --paths` (and `--diagnose`'s copy in `launcher.log`) prints
them as `library … (packaged)` and `settings … (package storage)`;
`LAUNCHER_PACKAGED=1` makes a plain build answer the same, its settings
in the temporary directory, for a check without an install, and
`scripts/win-sideload.ps1 -Check` checks the real thing from an installed
package. Nothing is moved in from elsewhere (user): settings a packaged
build before 2026-12-06 kept in `%USERPROFILE%\2ksbox` are not read, and
the first start asks for the machines folder again. A library the zip
build made in `%APPDATA%\2ksbox\data` is not adopted either: pick its
`machines` folder at that question, or copy it into
`%USERPROFILE%\2ksbox`.

**Certification, before the upload.** The Windows App Certification Kit
(`appcert.exe`, in the Windows SDK) runs the checks certification runs,
against a *signed* package, so the sideload's copy is the one to test:

```powershell
& 'C:\Program Files (x86)\Windows Kits\10\App Certification Kit\appcert.exe' test `
  -appxpackagepath build\win\package\2ksbox-<version>-windows-x64-sideload.msix `
  -reportoutputpath build\win\package\wack-report.xml     # elevates: one UAC prompt, ~5 min
```

The 2026-09-23 run of the development package: `OVERALL_RESULT=PASS`.
Two *optional* tests fail by the package's nature and stay so (an
optional FAIL does not change the overall result): "Archive files
usage" (PE files inside an archive: the guest tools' EXEs and DLLs
inside the ISO) and "Blocked executables" (references to process-launch
APIs: the launcher starts the player). The first run was a WARNING for
"DPI awareness", because neither executable's manifest declared it;
`packaging/windows/app.manifest` (per-monitor v2, embedded by
`packaging/windows/win-icon.rs` beside the icon, in place of mingw's
default manifest) answers it, and the second run passed.

**The submission** (the steps, and the text and answers Partner Center
asks for) is kept in the store repo since 2026-10-04 (user), so the listing copy is no ready-made kit for an
impostor listing. Everything that makes the package stays here.

Microsoft lets the listing carry the app's own licence terms, and its
policy permits open-source apps; whether GPL-2 QEMU and 86Box go up
under Store terms is the same question ADR-019 leaves to the user.

## Acceleration

Windows' hardware acceleration is **WHPX** (Windows Hypervisor
Platform), for era machines (`qemu-system-i386`) and Windows 11
(`qemu-system-x86_64`, with patch 88's libtpms TPM and our OVMF without
SMM; track M20). QEMU 11.1 builds WHPX into x86_64 only;
**patch 84** puts it back into i386 and fixes what killed it there
(11.1's WHPX emulates MMIO with an x86 emulator whose 64-bit register
stores overran the i386 target's 32-bit registers, so a machine died in
SeaBIOS; track M21, step 4). That emulator is also missing
instructions KVM's has: **patch 93** adds PUSH, whose absence unbalanced
the stack of a guest pushing from MMIO (Warcraft III bugchecked XP
through our display driver); a log line "Unimplemented handler ... for
X" names the next one. The `whpx-i386` check boots SeaBIOS under
it, then a boot sector that pushes from MMIO. From 2026-10-02 to 10-04 era machines were emulated on Windows
while it was missing. `Accel::Auto` is `whpx:tcg`, "hardware
acceleration required" is `whpx`, and the wizard's hint asks
`WHvGetCapability`, because the feature can be installed and still off
(Hyper-V or WSL2 may hold the root partition). Turn it on with:

```
dism /online /enable-feature /featurename:HypervisorPlatform /all
```

A machine with a fixed processor speed (doc 06's DOS family) is
emulated regardless.

## What is not there yet

- **Zero-copy OpenGL frames.** The OpenGL pass-through's frames take the
  readback path (a copy per frame); the counterpart of Linux's dma-buf
  and macOS's IOSurface would be a DXGI shared handle. Direct3D's flips
  on `d3dpt-vga` go through M26's ring of shared Direct3D 12 textures
  since 2026-10-23 (`player-core/src/d3d12ring.rs`,
  `tracks/m26-zero-copy.md`).
- **Live control on a real PC.** The QMP socket for snapshots and the
  disc shelf is `unix:` on Windows too, reached through Winsock AF_UNIX
  (`launcher-core/src/control.rs`). Wine has no AF_UNIX (`socket()`
  answers 10047), so it has never run. `live control off: …` in
  `launcher.log` means the trial bind failed and the machine ran
  without it.

## Building on Windows

`scripts/build-windows.sh` runs all its stages in **MSYS2's MINGW64
shell**, and `scripts/win-run.sh` runs the result out
of the checkout. Every stage builds on the user's PC and the launcher
runs there; the ISO this build makes installs the XP display driver in
a guest and runs `test.sh`'s Direct3D checks (2026-10-03), its
`SETUP.EXE` and the Win98 half untried. The launcher builds only here, so `scripts/package-windows.sh`
rolls and checks the zip here too ("Packaging on Windows").

**`scripts\win.ps1` is the way in from PowerShell**, and the way this
section uses: each verb starts MSYS2's MINGW64 login shell in the
checkout (MSYS2 from `$env:MSYS2_ROOT`, Scoop's or `C:\msys64`) with
PowerShell's full environment, puts cargo on `PATH`
(`scripts/win-ps1.sh`) and runs the bash script, arguments passed
through. Nobody has to open the MINGW64 shell, and an MSYS2 bash
started from Git Bash instead gets a stripped environment in which
rustc finds no Visual Studio.

**MINGW64, not UCRT64 or CLANG64**: the package is MSVC, so the shell
only supplies tools (clang and lld-link for QEMU, nasm, perl, windres,
the i686 guest toolchain), and the build was made and tested in this
one. The scripts refuse the other two shells, and `win.ps1` always
starts MINGW64.

Once, on the PC:

```powershell
# 1. MSYS2 from https://www.msys2.org (or `winget install MSYS2.MSYS2`),
#    then once in its shell: pacman -Syu (again if it asks to restart).
# 2. Visual Studio (or its Build Tools) with the C++ desktop workload and the
#    Windows 11 SDK 10.0.26100 (WHPX needs it), found by scripts/msvc-env.sh.
# 3. Rust from https://rustup.rs, with both toolchains: MSVC for QEMU's
#    crates, the launcher, the players and the tools, GNU for the guest
#    agent and launcher-capi's check. Every script names the one it
#    wants, so either can be rustup's default:
.\rustup-init.exe -y
rustup toolchain install stable-x86_64-pc-windows-msvc stable-x86_64-pc-windows-gnu

# 4. The checkout, with Git for Windows' git and no CRLF conversion (it
#    breaks every patch of the queue), then what the build needs from MSYS2.
#    Windows runs no local script until the execution policy allows it:
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
git -c core.autocrlf=false clone --recurse-submodules --shallow-submodules https://github.com/Roboport-Tecnologia/2ksbox C:\2ksbox
cd C:\2ksbox
scripts\win.ps1 build --msys2-deps

# 5. Open Watcom: the same ow-snapshot.tar.xz as on Linux (binaries in binnt64),
#    open-watcom-v2's Last-CI-build release, unpacked where build-driver9x.sh
#    looks by default (or anywhere, with WATCOM= naming it). ~ is MSYS2's
#    /home/<user> or, when that has none, %USERPROFILE%: win.ps1's login
#    shell and Git Bash disagree on HOME, and both are tried. Without it
#    the ISO has no DRIVER9X\ (SETUP tells a Win98 guest "not on this
#    disc"), and package-windows.sh refuses such an ISO:
scripts\win.ps1 shell
#    and in that shell:
#    curl -LO https://github.com/open-watcom/open-watcom-v2/releases/download/Last-CI-build/ow-snapshot.tar.xz
#    mkdir -p ~/.local/opt/open-watcom && tar -C ~/.local/opt/open-watcom -xf ow-snapshot.tar.xz
```

`--msys2-deps` (`pacman -S --needed`, MSYS2's `git` among them) also
installs what `scripts/test.sh` needs here (`docs/testing.md` "On
Windows").

Line endings: Git for Windows (the `git` outside MSYS2, which Visual
Studio and most editors use) sets `core.autocrlf=true` system-wide, and a
clone or `git worktree add` made with it converts unless told not to,
as step 4 does. `.gitattributes`
(`* -text`) keeps this repository's files as committed regardless. The
submodules have their own attributes, so `build-windows.sh` runs every
git with `core.autocrlf=false` and checks out again any submodule it
finds converted.

Then, as often as needed:

```powershell
scripts\win.ps1 build                     # qemu-msvc rust mitsuami exec wddm edk2 virtio, and the ISO when its sources moved
scripts\win.ps1 build rust                # one stage
scripts\win.ps1 build guest               # the ISO again, whatever the stamp says
scripts\win.ps1 run                       # the launcher, out of the checkout
scripts\win.ps1 run player ...            # the player
scripts\win.ps1 test [checks...]          # test.sh, all by default, from a copy (build/test-run.sh)
scripts\win.ps1 package [args...]         # the zip ("Packaging on Windows")
scripts\win.ps1 drivers [publish|fetch]   # windows-drivers.sh, publish by default
scripts\win.ps1 sideload [args...]        # win-sideload.ps1, no MSYS2
scripts\win.ps1 sh <script> [args...]     # any other script, in MINGW64
scripts\win.ps1 shell                     # an interactive MINGW64 shell in the checkout
```

`scripts\win.ps1` with no verb prints this list. Arguments reach bash
as words: PowerShell 5.1 does not quote embedded quotes for a native
program, so keep them simple, and use `shell` for anything with an
environment variable in front (`GDB=1 scripts/win-run.sh player ...`
runs the player under gdb).

The MINGW64 shell itself still works: the verbs are
`scripts/build-windows.sh`, `scripts/win-run.sh`, `scripts/test.sh`,
`scripts/package-windows.sh` and `scripts/windows-drivers.sh`. Started
from MSYS2's own shortcut, that shell needs cargo on `PATH` from
`~/.bashrc`:

```sh
echo 'export PATH="$(cygpath "$USERPROFILE")/.cargo/bin:$PATH"' >> ~/.bashrc
```

`scripts/win-run.sh` stands in for the one-folder package: it puts
`build/win/qemu-msvc` on `PATH` for the embed DLL (the launcher finds
`player-mitsuami` in the checkout itself) and names the executor and
DXVK (copied to `dxvk_d3d9.dll`) to QEMU. The launcher writes nothing to the terminal, so paste the
`[player] …` line from `launcher.log` after `GDB=1 scripts/win-run.sh
player`.

Notes on the build, and why:

- **Python is MSYS2's own 3.14**, with `python-distlib`. MSYS2 has no
  older one, and a python.org venv has `Scripts\` where configure looks
  for `bin/`. QEMU 11.1 builds on 3.14 with the real `distlib`, and
  `configure-qemu.sh` accepts 3.14 only then. (9.2's mkvenv gave pip a
  `file://C:/…` wheels URL, a host named `C:`; patch 69 fixed that
  until 11.0 passed a plain path.)
- **Optional libraries are pinned off.** QEMU links what it detects, and
  MSYS2 has zstd, gnutls and others the package does not ship, so
  `configure-qemu.sh` disables each one.
- **lld is named through meson's `CC_LD`.**
- **Paths in meson's files are `C:/…`** (`cygpath -m`).
  `qemu-embed/build.rs` strips `canonicalize`'s `\\?\` prefix, because
  the linker appends `/libqemu-embed-…` and `/` is not a separator in a
  verbatim path.
- **Package versions follow MSYS2.**
- **Prepare is skipped by `build.sh`'s stamp** (`build/.stamp-qemu-prepare`,
  the same inputs and file). It used to run every time, and since it
  rewrites every patched file, ninja rebuilt all of QEMU (~1400 steps,
  4 minutes) on each run. The stamp is removed before a prepare and
  written once it finishes, so an interrupted prepare is redone; `-f`
  prepares regardless.
- `prepare-qemu.sh` runs every git through `qgit`, which retries on
  `Unable to create index.lock: File exists`, a scanner holding the lock
  of the git that just exited (00-status, "Building").

**The guest-tools ISO** is rebuilt by a default run when its sources
moved, by `scripts/build.sh`'s stamp (`build/.stamp-guest-tools`: the
guest sources, the protocol and register headers, the build scripts and
qemu-3dfx's revision; one file for both scripts, since one checkout holds
one ISO). Until 2026-10-03 a default run only checked that an ISO
existed, and one from before M16 failed the XP Direct3D checks with
`CreateDevice failed 0x8876086c` (a vs 1.1 / ps 1.4 driver). It comes
from the same scripts as on Linux
(`build-wrappers.sh`, `build-driver.sh`, `build-driver9x.sh`), each of
which first sources `guest-tools/msys2-i686.sh`, the whole port:

- qemu-3dfx's `conf_wrapper` builds natively only with
  `MSYSTEM=MINGW32` and an i686 `gcc`, so the file sets that, puts
  `/mingw32/bin` first on `PATH` (the x86_64 python3 and gendef behind
  it), and shims the target-prefixed binutils our scripts call
  (`i686-w64-mingw32-objdump`, `-nm`, `-ar`, `-windres`). conf_wrapper
  writes a plain `gcc` into its Makefiles, so `build-wrappers.sh` gives
  plain `gcc` the same msvcrt and `-march=pentium3` flags.
- **It links Linux's i686 runtime, not MSYS2's.** MSYS2's 32-bit
  runtime targets the Pentium 4 (SSE2 in printf/dtoa, libgcc's
  double-to-unsigned conversion, msvcrt's stat and time helpers,
  libwinpthread), so nearly every guest program linked with it fails
  the ISO's Pentium III check. The first run downloads
  Arch's `mingw-w64-crt` and `-winpthreads` 14.0.0-1 and the i686 libgcc
  of `mingw-w64-gcc` 16.2.0-2, pinned by sha256, into
  `guest-tools/tools/i686-runtime/`; the i686 `gcc` shims link them with
  `-B`/`-L`, and headers stay MSYS2's. MSYS2's i686 gcc must be 16.2.0,
  or the script says to re-pin.
- Open Watcom runs from `binnt64`.
- Paths need no conversion (MSYS2 rewrites `/c/…` arguments and
  environment lists like Watcom's `INCLUDE` for a native program); only
  Watcom's `@file` gets `cygpath -m`.
- QEMU's seven symbolic links are in Linux-only subprojects that are
  never built, so a checkout without symlink support is fine.

## Our viogpudo

Track M24's build of virtio-win's display-only driver
(`docs/tracks/m24-viogpudo.md`), not a `build-windows.sh` stage. The
drivers disc carries it, opt-in, in `2ksbox\experimental-display`
(`build-virtio-win.sh`, from the fetched build). The kit is Microsoft's WDK and SDK NuGet packages (user
decision 2026-10-09, over the 26H1 EWDK's 15 GB ISO), which the script
restores into `build/viogpudo/packages` with a `nuget.exe` it fetches,
and imports through a `Directory.Build.props` it writes at the source
tree's root, as Microsoft's driver samples do (`scripts/nuget-wdk.sh`,
shared with the WDDM driver's Arm kernel driver). Visual Studio 2022 brings
the rest; it needs four components, which the script names when one is
missing (Visual Studio Installer > Modify, or `setup.exe modify --add`):

- `Component.Microsoft.Windows.DriverKit`: the "Windows Driver Kit"
  extension, without which MSBuild finds no `WindowsKernelModeDriver10.0`
  toolset (MSB8020) even with the packages restored;
- `Microsoft.VisualStudio.Component.VC.Tools.ARM64`;
- `Microsoft.VisualStudio.Component.VC.Runtimes.x86.x64.Spectre` and
  `...ARM64.Spectre`.

WDK 10.0.26100 is the last for Visual Studio 2022 (10.0.28000 wants 2026).
Then in MSYS2:

```sh
scripts/build-viogpudo.sh build      # build/viogpudo/{arm64,x64}/viogpudo.{sys,inf}, ~30 s
scripts/windows-drivers.sh publish viogpudo   # for the Air and Linux ("Prebuilt drivers")
```

The first run fetches upstream's tree at the pin into
`build/viogpudo/src` and the packages (~2 GB). It builds `viogpu.sln`'s
`viogpudo` target, which links upstream's `VirtioLib`. The drivers are
unsigned; the guest test signs them
(`guest-tools/viogpudo/viogpudo-install.ps1`, which writes its own
catalog; upstream's `inf2cat` step only has to not fail). That
installer and `dwm-pace.ps1` are not part of the build: `build-viogpudo.sh
iso` takes them from the source tree, and the published build's hash
leaves them out, so editing one needs no new build from this PC.

## Prebuilt drivers

Four of our guest binaries are built on this PC and published for the
hosts and packages that do not build them, through
`scripts/windows-drivers.sh` (user, 2026-10-09: "so they can just
fetch"): Windows 7's WDDM driver (M18, the EWDK 10.0.19041) and our
viogpudo (M24, the WDK from NuGet), which build only here, and the Win98
display driver (`driver9x`, Open Watcom) and the guest agent (`agent`,
Rust's `x86_64-pc-windows-gnu`), which the Flatpak takes rather than
carry a toolchain for each (2026-12-09, user). A host with Open Watcom
or that Rust target builds its own; `build-wrappers.sh` and
`build-virtio-win.sh` fetch only when it has neither.

```sh
scripts/windows-drivers.sh publish          # the PC: build what is stale, upload all four
scripts/windows-drivers.sh fetch wddm       # elsewhere (build.sh's guest stage fetches wddm, viogpudo)
scripts/windows-drivers.sh key viogpudo     # one driver's source hash
```

`scripts\win.ps1 drivers` is `publish` from PowerShell. Each build is
`<driver>-<hash>.tar.gz` in the repository's
`windows-drivers` release (a prerelease that holds nothing else; `gh`,
logged in; the script finds GitHub CLI's install folder when MSYS2's
PATH lacks it), the hash over the committed sources the driver is built
from. `publish` refuses sources with uncommitted changes, so a name
always means committed sources, and builds a driver whose `.key` is not
the checkout's (`build-windows.sh wddm`, `build-viogpudo.sh build`,
`build-driver9x.sh`, cargo in `guest-agent/`) before uploading it.
`fetch` downloads the asset for its own hash (and
removes one fetched for other sources). The `wddm` asset holds both
pairs, `x86/` (Windows 7) and `x64/` (Windows 11, track M20, with
`d3dptumd32.dll`); the older `wddm-prebuilt` release, the x86 files alone,
is no longer read. `WINDOWS_DRIVERS_PREBUILT=0`
(or the old `WDDM_PREBUILT=0`) never fetches, and
`WINDOWS_DRIVERS_REPO=owner/name` uses another repository. **After a
commit that changes any of their sources, publish from the PC**: the
Flatpak's manifest names each asset by its hash, and
`package-flatpak.sh` refuses a manifest whose hashes are not the
checkout's.

## The WDDM driver

Windows 7's WDDM display driver (track M18 step 2, ADR-022) builds on
the PC with Microsoft's toolchain and the WDK's own headers, read from
the kit and never committed. It is `build-windows.sh`'s `wddm` stage
(since 2026-10-04), which runs `guest-tools/build-wddm.cmd` below when
an EWDK is mounted (or named by `EWDK` / `EWDK_ISO`) and is skipped with
a note otherwise; the `guest` stage after it puts the result on the
guest-tools ISO, in `WDDM\`.

**Linux and macOS ISOs get the PC's build** (2026-10-04, user), through
`scripts/windows-drivers.sh` ("Prebuilt drivers" below; until
2026-10-09 `wddm-prebuilt.sh`). The hash covers
`guest-tools/src/d3dptvid/wddm/`, the shared `core/`, `d3dpt_fb.h`,
`d3dpt_enc.h`, `d3dpt_proto.h` and `build-wddm.cmd` (`windows-drivers.sh
key wddm`); the `wddm` stage writes it to `build/wddm/.key`, and
`build-windows.sh wddm --publish` uploads the build. `scripts/build.sh`'s
`guest` stage on Linux or a Mac fetches first, so the ISO's stamp sees
the driver. Nothing published for the hash means an ISO with no `WDDM\`
and a note, so **after a commit that changes the driver's sources,
publish from the PC** or the other hosts' ISOs lose it. On the PC with
no EWDK mounted, the `wddm` stage fetches too.

**The kit: the Enterprise WDK for Windows 10, version 2004**
(10.0.19041, with VS 2019 Build Tools 16.7). It is the last WDK that
targets Windows 7 (Microsoft lists the 2004 kit as "supported for Windows
7/Windows 8/Windows 8.1 driver development only"), and the 22000 kits
also dropped 32-bit kernel drivers. Newer Visual Studio versions do not
replace it. The EWDK is one self-contained ISO, mounted rather than
installed, so it sits beside any other Visual Studio without touching
it: `EWDK_vb_release_svc_prod1_19041_201201-2105.iso`, 13.2 GB, from
Microsoft's "Supported and other WDK download versions" page (the EWDK
link under Windows 10 2004, accepting the license). On the user's PC it
lives in `D:\stuff\downloads\`.

```sh
scripts/build-windows.sh wddm           # the stage alone (MINGW64)
scripts/build-windows.sh wddm --publish # ... then publish it for Linux and macOS
cmd //c guest-tools\\build-wddm.cmd     # or the script itself, from MSYS2, Git Bash or cmd
```

The script finds a mounted EWDK on any drive (or `EWDK=E:`; or
`EWDK_ISO=<path>` mounts it first), sets up its x86 environment and runs
MSBuild on `guest-tools/src/d3dptvid/wddm/km/d3dptkmd.vcxproj`
(`WindowsKernelModeDriver10.0`, `TargetVersion=Windows7`, Win32, `/W4
/WX`, `displib.lib` for `DxgkInitialize`) and on
`wddm/um/d3dptumd.vcxproj`, Direct3D 9's user-mode driver (the kit's
`v142` user-mode toolset, Win32, `/W4 /WX`, `/arch:IA32` for guest
code's Pentium III floor, the C runtime linked in statically because
Windows 7 has none of VS 2019's (its own SSE2 routines are picked by a
CPU check at run time, so the ISO stages the DLL after its pentium3
check), subsystem 6.01; the
shared core's `core_caps.c` / `core_surf.c` compiled in), and on
`wddm/um11/d3dpt11.vcxproj`, Direct3D 10 and 11's user-mode driver (track
M25; the same toolset and settings, compiled as C++), into
`build/wddm/x86/`: `d3dptkmd.sys`, `d3dptumd.dll`, `d3dpt11.dll` and
`d3dptkmd.inf`. The drivers are unsigned; 32-bit Windows 7 loads them after
a prompt (its INF section installs Direct3D 9's alone so far). The same
three projects build `build/wddm/x64/` for Windows 11, and
`build/wddm/arm64/` for Windows 11 on Arm (track M25): the kernel driver
ARM64, and the two user-mode drivers **ARM64X**, an ARM64
half for Arm processes and an ARM64EC half for the x64 programs Windows
emulates, in one DLL. VS 2019 has no ARM64EC, so the script builds those
two first, in the environment of a VS 2022 17.8 or later that vswhere
finds with the ARM64EC build tools (`v143`, `BuildAsX`, its newest
Windows SDK), with the EWDK's display headers (`d3d10umddi.h`,
`d3dumddi.h` and what they include, which the SDK lacks) copied to
`build/wddm/arm64/wdkinc` rather than the EWDK's whole include path,
which predates ARM64EC; without that Visual Studio it skips the Arm set
with a note. The x86 user-mode drivers go beside them for the x86
programs Windows on Arm emulates. `dumpbin -headers` says `AA64 machine
(ARM64) (ARM64X)` for the two DLLs. The Arm kernel driver is built as
our viogpudo is ("Our viogpudo"; `scripts/nuget-wdk.sh`, which both
share): `build-windows.sh` runs `build-wddm.cmd` with
`D3DPT_KM_ARM64=nuget`, which leaves it out, then builds it with that
Visual Studio 2022's MSBuild on NuGet's WDK 10.0.26100, the project
importing `build/wddm/arm64/wdk.props` (`D3DPT_WDK_PROPS`; its objects in
`obj-km`; user, 2026-10-20: the Arm kernel drivers on one kit). The
newer kit deprecates `ExAllocatePoolWithTag` (C4996),
which the Windows 7 build needs, so that build turns the warning off.
Notes:

- The kernel-mode include path has no `<stdint.h>`, which
  `d3dpt/d3dpt_fb.h` includes, and MSVC's own pulls in the user-mode CRT:
  `wddm/km/kinc/stdint.h` is the typedefs alone.
- `dumpbin -headers -imports` (from the EWDK's MSVC `bin\Hostx86\x86`)
  is the check that a build still loads on Windows 7: machine `x86`,
  subsystem version 6.01, imports from `ntoskrnl.exe` only (the DLL:
  `KERNEL32.dll` and `GDI32.dll`'s two `D3DKMT*` calls, nothing
  `api-ms-win-*`).
- The shared core's `d3dpt_ddi.h` marks a nameless union with mingw's
  `__GNU_EXTENSION`, which the DLL's project defines empty, and the core's
  sources include `<windef.h>` first, which MSVC's SDK takes only after
  `<windows.h>` (forced in for those two files).
- MSBuild's "'pwsh.exe' is not recognized" after the link is a WDK
  post-build step looking for PowerShell 7; it changes nothing. (VS
  2022's vcpkg integration printed the same for the Arm user-mode
  drivers, whose projects turn it off.)
- `build-wddm.cmd` is committed with CRLF line ends: with LF alone,
  `cmd` loses labels in a script that long ("The system cannot find the
  batch label specified").
- `d3dpt11.dll` is C compiled as C++ (`CompileAs`): `d3d10umddi.h` defines
  its constants at file scope (`const UINT D3D10_...`), which C links as
  one symbol per file, and the link then finds each one defined in every
  file (LNK2005).

## Running it there

Unzip anywhere and run `2ksbox.exe`; machines, `discs.toml`, shader
profiles and downloaded presets live in `%APPDATA%\2ksbox\data` (a Store
install keeps its machines in `%USERPROFILE%\2ksbox` and the rest in
its package's storage instead). When
something misbehaves, run `2ksbox-debug.bat` and send
`2ksbox-debug.log`.
