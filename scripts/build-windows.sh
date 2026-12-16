#!/usr/bin/env bash
# Build the Windows artefacts on Windows, in MSYS2's MINGW64 shell, in
# dependency order (ADR-026). This is the Windows counterpart of
# scripts/build.sh, which builds for the host it runs on. Everything the
# package ships is MSVC: QEMU (against MSVC's runtime),
# the launcher, player-mitsuami, the Direct3D executor, DXVK and the
# tools. The guest-tools ISO is MSYS2's i686 toolchain
# (guest-tools/msys2-i686.sh). The mingw QEMU and the winit player built
# on it were removed on 2026-10-11 (deprecated since 2026-10-09).
# The cross build from Linux (scripts/win-cross.sh and its container) was
# retired on 2026-10-03. The package comes from here too
# (scripts/package-windows.sh, checked on Windows itself). Run what was
# built with scripts/win-run.sh.
#
#   scripts/build-windows.sh                everything this host can build
#   scripts/build-windows.sh qemu-msvc rust only those stages
#   scripts/build-windows.sh --package      ... and then roll the zip
#   scripts/build-windows.sh wddm --publish the WDDM driver, then publish it for
#                                           Linux and macOS (gh, logged in)
#   scripts/build-windows.sh -f qemu-msvc   prepare QEMU's tree even if its stamp
#                                           says nothing changed
#   scripts/build-windows.sh --msys2-deps   (Windows) install what the build needs
#
# Stages, in the order they must run:
#
#   qemu-msvc QEMU against MSVC's runtime (build-deps.sh's libraries,
#           then configure-qemu.sh) into
#           build/win/qemu-msvc: the QEMU the package ships and test.sh
#           and win-run.sh run, importing
#           only Windows' own DLLs; with libqemu-embed-x86_64.dll, the
#           Windows 11 player's (track M20; under WHPX, with patch
#           88's libtpms TPM)
#   rust   the tools launcherx, discx and synthx with MSVC
#           (scripts/cargo-msvc.sh, into target/x86_64-pc-windows-msvc).
#   mitsuami (Windows only) cargo build --release in launcher-mitsuami/
#           (its own workspace): the launcher every package ships
#           (ADR-023), on WinUI 3, then player-mitsuami/ the same way
#           (track M22), and that player a second time with
#           --features qemu-x86_64 into player-mitsuami/target/qemu-x86_64,
#           Windows 11's (track M20; a player links one QEMU, patch 63).
#           All MSVC (cargo
#           +stable-x86_64-pc-windows-msvc, Visual Studio's C++ tools),
#           linked with a static C runtime so they need no vcruntime DLL,
#           and run on the Windows App Runtime 2.4+, which a PC installs
#           once. The launcher talks to the rest only through the
#           player's command line; the player imports the embed DLL by
#           name.
#   exec    (Windows only) DXVK's d3d9.dll into build/win/dxvk
#           (configure-dxvk.sh --windows), then build-d3dpt-exec.sh
#           --windows: d3dpt_exec.dll, the Direct3D executor (doc 14). Both
#           MSVC with a static C runtime, in Visual Studio's environment
#           (scripts/msvc-env.sh): DXVK throws C++ exceptions the executor
#           must catch, so they share a compiler (ADR-026's amendment). The
#           package ships DXVK as dxvk_d3d9.dll, the executor's default.
#           D3DPT_D3D9=system (or auto, when DXVK opens no adapter) runs it
#           on Windows' own system32\d3d9.dll instead.
#   wddm    (Windows only) guest-tools/build-wddm.cmd: the WDDM display
#           driver for Windows 7 (track M18, ADR-022), d3dptkmd.sys and
#           d3dptumd.dll into build/wddm/x86. MSVC through the Enterprise
#           WDK for Windows 10 2004 (10.0.19041), the last kit that builds
#           32-bit kernel drivers for Windows 7: one ISO, mounted (or
#           EWDK_ISO=<iso> to mount it, EWDK=<drive:> to name it),
#           nothing installed. With none mounted it fetches the driver
#           the PC published for these sources (scripts/windows-drivers.sh),
#           or is skipped with a note. --publish then uploads the build
#           for Linux and macOS ISOs. The guest stage puts the result on
#           the ISO, in WDDM\.
#   edk2    build-edk2.sh x86_64: Windows 11's firmware (track M20),
#           OvmfPkgX64 with Secure Boot and no SMM, which WHPX lacks, into
#           qemu/pc-bios/2ksbox-x86_64-{code,vars}.fd. Visual Studio's C++
#           tools, MINGW64's nasm, MSYS2's bison and flex (iasl's build) and
#           the Python launcher's 3.12. Its own stamp; the first run fetches
#           EDK2 (~400 MB) and ACPICA.
#   virtio  build-virtio-win.sh x64: Windows 11's drivers disc, as on
#           Linux. Its own stamps; the first run downloads virtio-win's ISO.
#   guest   guest-tools/build-wrappers.sh: the guest-tools ISO. It is
#           32-bit guest code, the same file the Linux package ships, so
#           a default run rebuilds it when its sources move, by
#           scripts/build.sh's stamp (build/.stamp-guest-tools). Naming
#           the stage rebuilds it regardless.
#
# docs/build-windows.md is the prose; docs/tracks/m11-windows-host.md is
# the track. Nothing here writes to build/qemu or target/release, so a
# checkout holds a Linux build and a Windows build side by side.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# MSYS2's MINGW64 shell only: the stages expect this shell's tools
# (clang, nasm, perl, windres, the i686 toolchain).
case "${MSYSTEM:-}" in
  MINGW64) ;;
  "") echo "build-windows.sh: Windows builds are made on Windows, in MSYS2's MINGW64 shell (ADR-026; docs/build-windows.md)" >&2; exit 1 ;;
  *) echo "build-windows.sh: this is MSYS2's $MSYSTEM shell; open the MINGW64 one" >&2; exit 1 ;;
esac

# Everything the build needs from MSYS2, in one place: the toolchain, gdb,
# and diffutils, which a bare MSYS2
# lacks: QEMU's meson requires `diff` (tests/qapi-schema) and prepare-qemu.sh
# keeps meson files' mtimes with `cmp`. The second half is the guest-tools
# ISO's: the i686 toolchain, gendef, and what qemu-3dfx's build calls
# (make, which, xxd from vim, shasum from perl, nasm), plus
# xorriso. The third is scripts/test.sh's (docs/testing.md "On Windows"):
# mtools for the guests' scratch disks, bsdtar, and ImageMagick for the
# icon check. The fourth is Windows 11's: MINGW64's perl for OpenSSL's
# Configure for MSVC (build-deps.sh; it refuses MSYS2's own), and nasm,
# bison and flex for its firmware (build-edk2.sh). Not here: Rust, which
# is rustup's own installer (the MSVC and GNU toolchains, either one the
# default), and Open Watcom, which is a snapshot to unpack (both in
# docs/build-windows.md).
MSYS2_PACKAGES=(git rsync diffutils patch
  mingw-w64-x86_64-{gcc,clang,lld,gdb,ninja,meson,pkgconf,python,python-distlib}
  mingw-w64-x86_64-glslang
  mingw-w64-i686-gcc mingw-w64-x86_64-tools make which vim perl nasm xorriso zstd
  mingw-w64-x86_64-{mtools,imagemagick} libarchive
  mingw-w64-x86_64-{perl,nasm} bison flex)

JOBS=(); PACKAGE=""; PUBLISH=""; STAGES=(); EXPLICIT=""; FORCE=""
while [ $# -gt 0 ]; do
  case "$1" in
    -j) JOBS=(-j "$2"); shift 2 ;;
    -j*) JOBS=(-j "${1#-j}"); shift ;;
    -p|--package) PACKAGE=1; shift ;;
    --publish) PUBLISH=1; shift ;;
    -f|--force) FORCE=1; shift ;;
    --msys2-deps)
      pacman -S --needed "${MSYS2_PACKAGES[@]}"
      exit ;;
    -h|--help) awk 'NR > 1 && !/^#/ { exit } NR > 1' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    qemu-msvc|rust|mitsuami|exec|wddm|edk2|virtio|guest) STAGES+=("$1"); shift ;;
    *) echo "build-windows.sh: unknown argument '$1' (try --help)" >&2; exit 2 ;;
  esac
done
if [ ${#STAGES[@]} -eq 0 ]; then STAGES=(qemu-msvc rust mitsuami exec wddm edk2 virtio guest); else EXPLICIT=1; fi

BUILT=(); SKIPPED=(); T0=$SECONDS
want() { local s; for s in "${STAGES[@]}"; do [ "$s" = "$1" ] && return 0; done; return 1; }
say()  { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
skip() { # stage, reason
  if [ -n "$EXPLICIT" ]; then echo "build-windows.sh: cannot build '$1': $2" >&2; exit 1; fi
  echo "    SKIP $1 - $2"; SKIPPED+=("$1 ($2)"); return 1
}
# MSYS2's compilers carry no target prefix: the host is the target.
WCC=gcc WCXX=g++

# CRLF fails far from here: every patch of the queue "does not apply".
# Git for Windows sets core.autocrlf=true system-wide, so a clone or a
# worktree made outside MSYS2's own git converts. .gitattributes keeps
# this repository's files as committed; submodules have their own
# attributes, so every git this build runs (submodule init, prepare's
# restores, DXVK's nested submodules) is told not to convert.
if grep -q $'\r' scripts/prepare-qemu.sh; then
  echo "build-windows.sh: the checkout has CRLF line endings; check it out again with core.autocrlf=false (docs/build-windows.md)" >&2
  exit 1
fi
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=false
missing=()
for t in git rsync diff cmp cygpath gcc g++ clang ld.lld ninja meson pkg-config windres glslangValidator cargo rustc; do
  command -v "$t" >/dev/null || missing+=("$t")
done
if [ ${#missing[@]} -gt 0 ]; then
  echo "build-windows.sh: not found: ${missing[*]} -- run scripts/build-windows.sh --msys2-deps" >&2
  exit 1
fi
# Every cargo here names its toolchain, so rustup's default (either one)
# is left alone: MSVC through scripts/cargo-msvc.sh and `cargo +…-msvc`,
# and the GNU one only for the virtio stage's guest agent
# (build-virtio-win.sh), whose build scripts then link with MSYS2's gcc.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-gcc}"

if [ ! -f qemu/VERSION ] || [ ! -f third_party/qemu-3dfx/qemu-1/hw/mesa/meson.build ]; then
  say "git submodule update --init (qemu, qemu-3dfx)"
  git submodule update --init --depth 1 qemu third_party/qemu-3dfx
fi
# A submodule already checked out with CRLF is checked out again as
# committed. Only pinned upstream trees live there, and prepare restores
# and re-patches qemu/ and DXVK anyway.
git submodule --quiet foreach --recursive 'echo "$displaypath"' | while read -r s; do
  git -C "$s" ls-files --eol | grep -q '^i/lf[[:space:]]*w/crlf' || continue
  echo "    $s: checked out with CRLF line endings; checking it out again"
  # files only: a nested submodule (mode 160000, DXVK's) is a directory
  (cd "$s" && git ls-files -z --stage | grep -zv '^160000' | cut -z -f2- | xargs -0 rm -f && git checkout -- .)
done

# The patch queue is applied to the one qemu/ tree both builds compile
# from, so it is prepared here as scripts/build.sh does it, skipped by the
# same stamp (build/.stamp-qemu-prepare: same inputs, same file). A prepare
# rewrites every patched file, and ninja then rebuilt all of QEMU (~1400
# steps, 4 minutes) on every run. A tree left half-prepared by an
# interrupted build is the failure that costs an hour, so the stamp is
# removed before prepare starts and written only once it has finished:
# the skip is taken only over a tree a prepare completed. -f prepares
# regardless.
if want qemu-msvc; then
  qemu_stamp=$( { for g in qemu third_party/qemu-3dfx; do git -C "$g" rev-parse HEAD 2>/dev/null || echo none; done
                  find patches/qemu embed d3dpt/hw d3dpt/d3dpt_proto.h \
                       d3dpt/d3dpt_fb.h d3dpt/exec/d3dpt_exec.h libdisc/qemu libdisc/libdisc.h \
                       libsynth/qemu libsynth/libsynth.h gamepad/qemu tpm/qemu voodoo firmware \
                       scripts/prepare-qemu.sh patches/qemu-3dfx \
                       -type f 2>/dev/null | LC_ALL=C sort | tr '\n' '\0' | xargs -0 cat 2>/dev/null || true
                } | sha256sum | cut -d' ' -f1)
  if [ -z "$FORCE" ] && [ "$(cat build/.stamp-qemu-prepare 2>/dev/null || true)" = "$qemu_stamp" ]; then
    say "qemu: prepare"
    echo "    patch queue, overlays and submodules unchanged - skipping prepare"
  else
    say "qemu: prepare (overlay + patch queue)"
    rm -f build/.stamp-qemu-prepare
    scripts/prepare-qemu.sh
    mkdir -p build && printf '%s\n' "$qemu_stamp" > build/.stamp-qemu-prepare
  fi
fi

# The QEMU the package ships: the prepared tree against MSVC's runtime,
# into build/win/qemu-msvc (docs/build-windows.md "QEMU under MSVC"). Its
# libraries come first, from build-deps.sh (each skipped by its own stamp
# once built), and it configures when it never has or its inputs moved
# (meson replays an old release's command line, so a directory from
# another QEMU release configures afresh); its regeneration needs no
# msvc-env.sh.
if want qemu-msvc; then
  if [ ! -f qemu/VERSION ] || [ ! -f build/.stamp-qemu-prepare ]; then
    skip qemu-msvc "QEMU's tree is not prepared (its prepare failed above)" || true
  else
    say "qemu-msvc: build-deps.sh (QEMU's libraries for MSVC)"
    scripts/build-deps.sh
    QM=build/win/qemu-msvc
    want_qemu="$(cat qemu/VERSION)"
    if [ -f $QM/build.ninja ] && [ "$(cat $QM/.2ksbox-qemu 2>/dev/null || echo none)" != "$want_qemu" ]; then
      echo "    $QM was built from QEMU $(cat $QM/.2ksbox-qemu 2>/dev/null || echo another release), the tree is $want_qemu - configuring afresh"
      rm -rf $QM
    fi
    needs_configure=""
    [ -f $QM/build.ninja ] || needs_configure=1
    # ... and when build-deps.sh added a library (spice-protocol's headers
    # turn on qemu-vdagent, the clipboard's channel): its .pc directory
    for f in qemu/meson.build qemu/hw/mesa/meson.build scripts/configure-qemu.sh \
             build/deps/x86_64-msvc/lib/pkgconfig; do
      if [ -f $QM/build.ninja ] && [ "$f" -nt $QM/build.ninja ]; then
        needs_configure=1
      fi
    done
    if [ -n "$needs_configure" ]; then
      say "qemu-msvc: configure (clang for MSVC's ABI, static C runtime)"
      scripts/configure-qemu.sh
      echo "$want_qemu" > $QM/.2ksbox-qemu
    else
      echo "    $QM is configured - skipping configure"
    fi
    # block/cdimage.c and hw/audio link libdisc's and libsynth's Rust
    # staticlibs from target/x86_64-pc-windows-msvc/release, which only
    # configure-qemu.sh builds and ninja does not track (cc.find_library),
    # so a change under libdisc/src that skips configure linked the old
    # .lib ("undefined symbol: libdisc_read_raw_nowait"). Rebuilt on every
    # run, as build.sh does; a no-op when nothing changed.
    say "qemu-msvc: cargo build --release -p libdisc -p libsynth (linked into qemu)"
    scripts/cargo-msvc.sh build --release ${JOBS[@]+"${JOBS[@]}"} -p libdisc -p libsynth
    say "qemu-msvc: ninja"
    ninja -C $QM ${JOBS[@]+"${JOBS[@]}"} \
      qemu-system-i386.exe qemu-img.exe qemu-io.exe libqemu-embed-i386.dll \
      libqemu-embed-x86_64.dll
    BUILT+=(qemu-msvc)
  fi
fi

if want rust; then
  # The tools are MSVC, as everything that does not link into QEMU
  # (scripts/cargo-msvc.sh, target/x86_64-pc-windows-msvc).
  if ! rustup run stable-x86_64-pc-windows-msvc rustc -V >/dev/null 2>&1; then
    skip rust "no stable-x86_64-pc-windows-msvc toolchain for launcherx, discx and synthx (rustup toolchain install stable-x86_64-pc-windows-msvc; needs Visual Studio's C++ tools)" || true
  else
    say "rust: scripts/cargo-msvc.sh build --release (launcherx, discx, synthx)"
    scripts/cargo-msvc.sh build --release ${JOBS[@]+"${JOBS[@]}"} \
      -p launcher-core -p libdisc -p libsynth --bin launcherx --bin discx --bin synthx
  fi
  BUILT+=(rust)
fi

# --- mitsuami ---------------------------------------------------------
# The launcher (ADR-023), WinUI 3 through mitsuami: MSVC, into launcher-mitsuami/target/release, where package-windows.sh and
# win-run.sh look. `+crt-static` keeps vcruntime140.dll out of its import
# table: that DLL is not part of Windows, and a PC without Visual C++'s
# redistributable would get a loader dialog before any code of ours ran.
if want mitsuami; then
  MSVC=stable-x86_64-pc-windows-msvc
  if ! rustup run "$MSVC" rustc -V >/dev/null 2>&1; then
    skip mitsuami "no $MSVC toolchain (rustup toolchain install $MSVC; needs Visual Studio's C++ tools)" || true
  else
    say "mitsuami: cargo +$MSVC build --release (launcher-mitsuami)"
    # Without MSYS2's /usr/bin (and /bin, the same directory) on PATH:
    # its `link` is coreutils' and is found before Microsoft's link.exe
    # ("link: extra operand"). /mingw64/bin stays, for windres.
    nolink=""; IFS=: read -ra dirs <<< "$PATH"
    for d in "${dirs[@]}"; do case "$d" in /usr/bin|/bin) ;; *) nolink="${nolink:+$nolink:}$d" ;; esac; done
    cargo=$(command -v cargo)
    ( cd launcher-mitsuami && PATH="$nolink" CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
        "$cargo" "+$MSVC" build --release )
    # ... and the player on mitsuami (track M22), the same way. It links
    # QEMU's DLL by name. A launcher in a
    # checkout starts it whenever it is built (launcher_core::player).
    say "mitsuami: cargo +$MSVC build --release (player-mitsuami)"
    ( cd player-mitsuami && PATH="$nolink" CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
        "$cargo" "+$MSVC" build --release )
    # ... and again for Windows 11, on libqemu-embed-x86_64.dll: a player
    # links one QEMU (patch 63), so another target is another binary, in
    # its own target directory where launcher_core::player looks.
    say "mitsuami: cargo +$MSVC build --release --features qemu-x86_64 (player-mitsuami, Windows 11)"
    ( cd player-mitsuami && PATH="$nolink" CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
        "$cargo" "+$MSVC" build --release --features qemu-x86_64 --target-dir target/qemu-x86_64 )
    BUILT+=(mitsuami)
  fi
fi

if want exec; then
  # The queue is applied on the host, like qemu's above. The DXVK tree is
  # shared with the native build, so this keeps scripts/build.sh's own
  # stamp (same file, same hash). A prepare hands both builds fresh
  # mtimes, so one that changed nothing would cost the native DXVK a full
  # rebuild.
  say "exec: DXVK d3d9.dll (prepare + MSVC)"
  dxvk_stamp=$( { git -C third_party/dxvk rev-parse HEAD 2>/dev/null || echo none
                  find patches/dxvk scripts/prepare-dxvk.sh -type f | LC_ALL=C sort | tr '\n' '\0' | xargs -0 cat
                } | sha256sum | cut -d' ' -f1)
  if [ "$(cat build/.stamp-dxvk-prepare 2>/dev/null || true)" != "$dxvk_stamp" ]; then
    scripts/prepare-dxvk.sh
    mkdir -p build && printf '%s\n' "$dxvk_stamp" > build/.stamp-dxvk-prepare
  else
    echo "    patch queue and submodule unchanged - skipping prepare"
  fi
  # DXVK and the executor are MSVC, together (ADR-026's amendment: DXVK
  # throws C++ exceptions the executor must catch). ninja runs in Visual
  # Studio's environment too (scripts/msvc-env.sh), since cl finds its
  # headers and libraries through it. A directory configured before the
  # move (mingw's gcc) is configured afresh by configure-dxvk.sh.
  if ! ( . scripts/msvc-env.sh ) >/dev/null 2>&1; then
    skip exec "no Visual Studio with the x64 C++ tools (DXVK and the executor are MSVC; docs/build-windows.md)" || true
  else
    if [ ! -f build/win/dxvk/build.ninja ] || [ "$(cat build/win/dxvk/.2ksbox-cc 2>/dev/null)" != msvc ]; then
      scripts/configure-dxvk.sh --windows
    fi
    ( . scripts/msvc-env.sh && ninja -C build/win/dxvk ${JOBS[@]+"${JOBS[@]}"} src/d3d9/d3d9.dll src/d3d11/d3d11.dll src/dxgi/dxgi.dll )
    # beside the executor under the package's names (never Windows' own
    # d3d9.dll / d3d11.dll / dxgi.dll): the Direct3D 10 / 11 side (track
    # M25) looks for its pair beside dxvk_d3d9.dll
    for n in d3d9 d3d11 dxgi; do
      cmp -s "build/win/dxvk/src/$n/$n.dll" "build/win/d3dpt/dxvk_$n.dll" 2>/dev/null ||
        { mkdir -p build/win/d3dpt && cp "build/win/dxvk/src/$n/$n.dll" "build/win/d3dpt/dxvk_$n.dll"; }
    done
    say "exec: d3dpt_exec.dll (the Direct3D decoder + executor, MSVC)"
    scripts/build-d3dpt-exec.sh --windows
    # The WGL probe (tools/wgl-probe.c) rides along as one more compile,
    # MSVC like every shipped tool (static C runtime). It is the first
    # thing to run on a Windows machine whose Win98 guest gets no OpenGL.
    # Options with '-', not '/', which MSYS2 would take for paths.
    say "exec: wgl-probe.exe (the embed backend's WGL sequence, without QEMU)"
    ( . scripts/msvc-env.sh && cd build/win && cl -nologo -O1 -MT -W3 -D_CRT_SECURE_NO_WARNINGS \
        -Fewgl-probe.exe "$(cygpath -w "$ROOT/tools/wgl-probe.c")" opengl32.lib gdi32.lib user32.lib )
    BUILT+=(exec)
  fi
  # ... and the display driver's host test, which package-windows.sh runs
  # against the staged pair: a frame through the Windows DLLs. It stays
  # mingw, as QEMU is: it loads the MSVC executor as QEMU does, so it
  # proves the boundary between the two (doc 11, "The C runtime boundary").
  "$WCXX" -std=c++17 -O2 -static -o build/win/d3dpt-dp2-test.exe tools/d3dpt-dp2-test.cpp
  # the GDI records (protocol v27 and v29) against this PC's own GDI (M25)
  "$WCXX" -std=c++17 -O2 -static -o build/win/d3dpt-gdi-test.exe tools/d3dpt-gdi-test.cpp -lmsimg32 -lgdi32
fi

# The WDDM driver (track M18): MSVC through the EWDK, whose own
# environment build-wddm.cmd sets up (SetupBuildEnv), so no Visual Studio
# install is involved. msbuild builds what changed, so the stage always
# runs; it is skipped, with a note, when no EWDK 10.0.19041 is mounted
# and none is named. The guest stage stages build/wddm/x86 on the ISO.
if want wddm; then
  ewdk="${EWDK:-}${EWDK_ISO:-}"
  if [ -z "$ewdk" ]; then
    for d in /{d..z}; do
      if [ -f "$d/BuildEnv/SetupBuildEnv.cmd" ] &&
         [ -f "$d/Program Files/Windows Kits/10/Include/10.0.19041.0/km/dispmprt.h" ]; then ewdk="$d"; fi
    done
  fi
  if [ -z "$ewdk" ] && [ -z "$PUBLISH" ] && scripts/windows-drivers.sh fetch wddm; then
    echo "    no EWDK mounted; the published driver for these sources is in build/wddm"
  elif [ -z "$ewdk" ]; then
    skip wddm "no EWDK 10.0.19041 mounted (mount it, or EWDK_ISO=<iso>; docs/build-windows.md \"The WDDM driver\")" || true
  else
    say "wddm: d3dptkmd.sys + d3dptumd.dll (MSVC, the EWDK)"
    # The release's version in every binary (a VERSIONINFO each project
    # compiles when D3DPT_VERSION_DIR names its .rc) and in the INFs'
    # DriverVer, as on the Win98 and XP drivers (guest-tools/version.sh)
    ( . guest-tools/version.sh
      mkdir -p build/wddm/version
      gt_version_rc build/wddm/version/d3dptkmd.rc "2ksbox WDDM display driver" d3dptkmd.sys 0x40004 3 4
      gt_version_rc build/wddm/version/d3dptumd.rc "2ksbox Direct3D 9 user-mode driver" d3dptumd.dll 0x40004 2 0
      gt_version_rc build/wddm/version/d3dpt11.rc "2ksbox Direct3D 10 and 11 user-mode driver" d3dpt11.dll 0x40004 2 0 )
    D3DPT_VERSION_DIR="$(cygpath -w "$ROOT/build/wddm/version")"
    export D3DPT_VERSION_DIR
    # the Arm kernel driver is not the EWDK's (below)
    D3DPT_KM_ARM64=nuget cmd //c "$(cygpath -w guest-tools/build-wddm.cmd)"
    # ... but viogpudo's toolchain: Visual Studio 2022 and NuGet's WDK
    # 10.0.26100 (scripts/nuget-wdk.sh), the kit of every Arm kernel
    # driver of ours (user, 2026-10-20; track M25).
    if [ -f build/wddm/arm64/d3dptumd.dll ]; then
      say "wddm: d3dptkmd.sys ARM64 (Visual Studio 2022, NuGet's WDK $(. scripts/nuget-wdk.sh; echo $WDK_VER))"
      ( . scripts/nuget-wdk.sh
        vs=$(find_vs)
        restore_wdk
        wdk_props build/wddm/arm64/wdk.props "$(cygpath -m "$ROOT/$WDK_PKGS")"
        "$vs/MSBuild/Current/Bin/amd64/MSBuild.exe" \
          "$(cygpath -w guest-tools/src/d3dptvid/wddm/km/d3dptkmd.vcxproj)" -nologo -v:minimal \
          -p:Configuration=Release -p:Platform=ARM64 \
          "-p:D3DPT_OUT=$(cygpath -w "$ROOT/build/wddm/arm64")" \
          "-p:IntDir=$(cygpath -w "$ROOT/build/wddm/arm64/obj-km")\\" \
          "-p:D3DPT_WDK_PROPS=$(cygpath -w "$ROOT/build/wddm/arm64/wdk.props")" )
    fi
    ( . guest-tools/version.sh
      for f in build/wddm/x86/d3dptkmd.inf build/wddm/x64/d3dptkmd.inf build/wddm/arm64/d3dptkmd.inf; do
        [ -f "$f" ] || continue
        gt_stamp_inf < "$f" > "$f.new" && mv "$f.new" "$f"
      done )
    # the sources it was built from, which a publish checks
    scripts/windows-drivers.sh key wddm > build/wddm/.key
    rm -f build/wddm/x86/.key   # where it was before the x64 pair joined it
    BUILT+=(wddm)
    if [ -n "$PUBLISH" ]; then
      say "wddm: publish for Linux and macOS (scripts/windows-drivers.sh)"
      scripts/windows-drivers.sh publish wddm
    fi
  fi
fi

# The ISO is guest code and identical whatever host built it, so it is
# rebuilt when its sources move, by scripts/build.sh's stamp (same file,
# same hash): a protocol bump or a driver change makes it stale, and a
# stale one reads as a guest that will not attach. Only its presence was
# checked before, and an ISO from before M16 failed the XP checks.
if want guest; then
  guest_stamp=$( { git -C third_party/qemu-3dfx rev-parse HEAD 2>/dev/null || echo none
                   grep -m1 '^version = ' Cargo.toml   # the drivers carry it (guest-tools/version.sh)
                   find guest-tools/src d3dpt/d3dpt_proto.h d3dpt/d3dpt_fb.h \
                        cdshelf/cdshelf_proto.h guest-tools/build-wrappers.sh \
                        guest-tools/build-driver.sh guest-tools/build-driver9x.sh guest-tools/version.sh \
                        build/wddm/x86/d3dptkmd.sys build/wddm/x86/d3dptumd.dll build/wddm/x86/d3dpt11.dll build/wddm/x86/d3dptkmd.inf \
                        build/wddm/x64/d3dptkmd.sys build/wddm/x64/d3dptumd.dll build/wddm/x64/d3dptumd32.dll \
                        build/wddm/x64/d3dpt11.dll build/wddm/x64/d3dpt11_32.dll build/wddm/arm64/d3dptkmd.sys build/wddm/arm64/d3dptumd.dll build/wddm/arm64/d3dpt11.dll \
                        -type f 2>/dev/null | LC_ALL=C sort | tr '\n' '\0' | xargs -0 cat 2>/dev/null
                 } | sha256sum | cut -d' ' -f1)
  guest_current=""
  [ "$(cat build/.stamp-guest-tools 2>/dev/null || true)" = "$guest_stamp" ] \
    && [ -e guest-tools/out/d3dpt-driver.iso ] \
    && ls guest-tools/out/guest-tools-*.iso >/dev/null 2>&1 && guest_current=1
  if [ -z "$EXPLICIT" ] && [ -n "$guest_current" ]; then
    say "guest"
    echo "    guest sources, protocol headers and qemu-3dfx unchanged - skipping"
  else
    # msys2-i686.sh, sourced by the script, switches it to MSYS2's i686
    # toolchain and says what is missing
    say "guest: guest-tools ISO (MSYS2 i686)"
    guest-tools/build-wrappers.sh
    mkdir -p build && printf '%s\n' "$guest_stamp" > build/.stamp-guest-tools
    BUILT+=(guest)
  fi
fi

# --- edk2 -------------------------------------------------------------
if want edk2; then
  if [ ! -x "${MINGW_PREFIX:-/mingw64}/bin/nasm.exe" ] || ! command -v bison >/dev/null || ! command -v flex >/dev/null; then
    skip edk2 "no MINGW64 nasm, bison or flex (scripts/build-windows.sh --msys2-deps)" || true
  else
    say "edk2: build-edk2.sh x86_64"
    scripts/build-edk2.sh x86_64
    BUILT+=(edk2)
  fi
fi

# --- virtio -----------------------------------------------------------
if want virtio; then
  if ! command -v xorriso >/dev/null; then
    skip virtio "no xorriso (scripts/build-windows.sh --msys2-deps)" || true
  elif ! rustup run stable-x86_64-pc-windows-gnu rustc -V >/dev/null 2>&1; then
    skip virtio "no stable-x86_64-pc-windows-gnu toolchain for the guest agent (rustup toolchain install stable-x86_64-pc-windows-gnu)" || true
  else
    say "virtio: build-virtio-win.sh x64"
    scripts/build-virtio-win.sh x64
    BUILT+=(virtio)
  fi
fi

say "summary after $((SECONDS - T0)) s"
[ ${#BUILT[@]} -gt 0 ] && printf '    built: %s\n' "${BUILT[*]}"
if [ ${#SKIPPED[@]} -gt 0 ]; then printf '    skipped:\n'; printf '      %s\n' "${SKIPPED[@]}"; fi

if [ -n "$PACKAGE" ]; then
  say "scripts/package-windows.sh"
  exec scripts/package-windows.sh
fi
echo
echo "    next: scripts/win-run.sh launcher   (or player / qemu; GDB=1 runs it under gdb)"
echo "          scripts/package-windows.sh    (the zip, checked on this PC)"
