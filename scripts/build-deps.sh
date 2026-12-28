#!/usr/bin/env bash
# Build the libraries the macOS app carries from their upstream sources,
# ourselves, into build/deps/<arch>. For QEMU: glib (with pcre2, and the
# libffi and stub libintl its own tarball carries as subprojects, pinned
# by its wrap files), pixman, libslirp, zstd, and libtpms with its
# libcrypto, static, so libqemu-embed and qemu-img carry them and the app ships no
# dependency dylib for QEMU's side; and spice-protocol's headers, for the
# clipboard's `qemu-vdagent` (nothing of it is linked). The launcher needs nothing here: it
# is AppKit (launcher-mitsuami, ADR-023). Every version is pinned with its
# checksum below, and nothing is fetched after the tarballs.
#
#   scripts/build-deps.sh                 this Mac's architecture, the floor
#   scripts/build-deps.sh --arch x86_64   the Intel build's (build/deps/x86_64)
#   scripts/build-deps.sh --clean         from scratch (a recipe changed for
#                                         the same version: the stamps are
#                                         name, version, patch set and floor)
#
# patches/deps/<name>/*.patch are applied to a package's unpacked tree
# (patches/deps/README.md); a changed set rebuilds that package alone.
#
# Why not Homebrew's (docs/build-macos.md, "The libraries", user decision
# 2026-09-23): Homebrew builds every library for the macOS it runs on and
# publishes bottles for three releases back, so the app's floor was
# Homebrew's floor, its Intel build ended when Homebrew's installer
# refused Intel Macs, and one `brew upgrade` changed what shipped. These
# builds target MACOSX_DEPLOYMENT_TARGET (scripts/build.sh exports the
# floor), for the architecture named, from tarballs whose checksums are
# here, and nothing of the Mac's package manager is in the app.
#
# meson, ninja, pkg-config and a C compiler are still needed to *build*;
# they ship nothing. Under Rosetta (scripts/build.sh --x86_64) the arch
# defaults to x86_64, as everywhere else in that build.
#
# On Linux it builds QEMU's glib (pcre2, glib, and libslirp, the one
# other library QEMU links that links glib) and libtpms with its
# libcrypto (the TPM 2.0 of a Windows 11 box), static, and
# spice-protocol's headers (the clipboard), into
# build/deps/<arch>, which scripts/configure-qemu.sh links by default
# there. QEMU's main loop iterates glib's global default GMainContext on
# QEMU's thread; with one glib shared with its process, that is the
# context a toolkit's own loop runs on (docs/tracks/m22-mitsuami-player.md, "Why QEMU links a GLib of its own").
# Everything else stays the distribution's. The Flatpak runs this script
# in its SDK, offline, with the tarballs as declared sources.
#
# On Windows, in MSYS2's MINGW64 shell, it builds what QEMU links when it
# is built against MSVC's runtime (docs/build-windows.md
# "QEMU under MSVC"): zlib, pcre2, glib, pixman, libslirp and libepoxy,
# static, with MSYS2's clang targeting x86_64-pc-windows-msvc against
# Visual Studio's headers and the UCRT (scripts/msvc-env.sh), into
# build/deps/x86_64-msvc. MSYS2's own libraries are mingw's and cannot link
# there.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OS="$(uname -s)"
case "$OS" in
  Darwin|Linux) ;;
  MINGW64_NT*) OS=Windows ;;
  *) echo "build-deps.sh: macOS, Linux, or Windows in MSYS2's MINGW64 shell" >&2; exit 1 ;;
esac

# Native Windows programs (meson, clang, pkgconf) read these paths: C:/...
[ "$OS" != Windows ] || ROOT="$(cygpath -m "$ROOT")"

ARCH="$(uname -m)"; CLEAN=""
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH=$2; shift 2 ;;
    --clean) CLEAN=1; shift ;;
    -h|--help) sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "build-deps.sh: unknown argument: $1" >&2; exit 2 ;;
  esac
done
if [ "$OS" = Windows ]; then
  # The one Windows set: x86_64 for MSVC's ABI, beside nothing else.
  ARCH=x86_64-msvc; T=msvc; FOR="Windows (MSVC)"
elif [ "$OS" = Linux ]; then
  [ "$ARCH" = "$(uname -m)" ] || { echo "build-deps.sh: Linux builds this machine's architecture only" >&2; exit 2; }
  # The stamps' target part: nothing here targets an OS version.
  T=linux; FOR="Linux"
else
  case "$ARCH" in arm64|x86_64) ;; *) echo "build-deps.sh: --arch arm64|x86_64" >&2; exit 2 ;; esac
  T="${MACOSX_DEPLOYMENT_TARGET:-$("$ROOT/scripts/macos-floor.sh")}"
  case "$T" in *.*) ;; *) T="$T.0" ;; esac
  export MACOSX_DEPLOYMENT_TARGET="$T"
  SDK="$(xcrun --show-sdk-path)"
  FOR="macOS $T"
fi
SRC="$ROOT/build/deps/src"
PREFIX="$ROOT/build/deps/$ARCH"
WORK="$ROOT/build/deps/work-$ARCH"
[ -z "$CLEAN" ] || rm -rf "$PREFIX" "$WORK"
mkdir -p "$SRC" "$PREFIX" "$WORK"

TOOLS="meson ninja pkg-config cc"
if [ "$OS" = Windows ]; then
  . "$ROOT/scripts/msvc-env.sh" || exit 1
  TOOLS="meson ninja pkg-config clang-cl lld-link lib nmake"
  # OpenSSL's Configure for MSVC wants a Windows perl (MINGW64's,
  # build-windows.sh --msys2-deps), not MSYS2's own
  WINPERL="$(cygpath -u "${MSYSTEM_PREFIX:-/mingw64}")/bin/perl.exe"
  # MSYS2 has sha256sum, not Perl's shasum
  shasum() { shift 2; sha256sum "$@"; }
fi
# MSYS2's tar takes the C: of a C:/... path for a remote host, and fails
# on a symlink unpacked before its target (glib's COPYING) unless it may
# copy instead
TARFLAGS=""
[ "$OS" != Windows ] || { TARFLAGS=--force-local; export MSYS=winsymlinks:lnk; }
for t in $TOOLS; do
  command -v "$t" >/dev/null || { echo "build-deps.sh: no $t (meson, ninja and pkg-config build these; they ship nothing)" >&2; exit 1; }
done

# name  version  tarball  sha256  url
# libslirp: the tarball uploaded to its GitLab release (the link is in the
# release's notes), not GitLab's /-/archive/, which can answer with another
# compression than the URL names and then fails the hash.
PKGS='
zlib 1.4 zlib-1.4.tar.gz 02dd159783677a749c04adbdd02b55b8a2bcc7e054f51b76b549199a916ad584 https://zlib.net/fossils/zlib-1.4.tar.gz
pcre2 10.50 pcre2-10.50.tar.bz2 7fab184d17d8f24f52deb4eb3782af7484541913cbc75295c5d292b1cf9e1a1d https://github.com/PCRE2Project/pcre2/releases/download/pcre2-10.50/pcre2-10.50.tar.bz2
glib 2.90.3 glib-2.90.3.tar.xz 03210c169b2e5f122fd7e12070c7423f4fbf9139cecdeb9c6a11ef4d46773574 https://download.gnome.org/sources/glib/2.90/glib-2.90.3.tar.xz
pixman 0.46.4 pixman-0.46.4.tar.gz d09c44ebc3bd5bee7021c79f922fe8fb2fb57f7320f55e97ff9914d2346a591c https://cairographics.org/releases/pixman-0.46.4.tar.gz
libslirp 4.9.9 libslirp-4.9.9.tar.xz 61629f1bb2b19472a00bcc3be07989b5e7147a914ef59abfc8f22248865584e2 https://gitlab.freedesktop.org/-/project/2767/uploads/f16d03f5d0aa51c3cd8eeb7c0b180a45/libslirp-4.9.9.tar.xz
openssl 3.5.10 openssl-3.5.10.tar.gz 809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03 https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz
libtpms 0.10.3 libtpms-0.10.3.tar.gz 624b1bb12f0c491c1bcad7ea5255997a3b2620a05daae3d6ad0f803891cb4723 https://github.com/stefanberger/libtpms/archive/refs/tags/v0.10.3.tar.gz
spice-protocol 0.14.5 spice-protocol-0.14.5.tar.xz baf58449f6e89d19f475899ad5fb9196fdc46c03cc53233f4e39cf2978f9cff7 https://www.spice-space.org/download/releases/spice-protocol-0.14.5.tar.xz
libepoxy 1.5.10 libepoxy-1.5.10.tar.gz a7ced37f4102b745ac86d6a70a9da399cc139ff168ba6b8002b4d8d43c900c15 https://github.com/anholt/libepoxy/archive/refs/tags/1.5.10.tar.gz
zstd 1.6.0 zstd-1.6.0.tar.gz 2ba599ae2a257976278e7e71e998433a387bfd18aa7b78678229fd5d84f5e9b8 https://github.com/facebook/zstd/releases/download/v1.6.0/zstd-1.6.0.tar.gz
'
case "$OS" in
  Darwin) PKGS=$(printf '%s\n' "$PKGS" | grep -Ev '^(zlib|libepoxy) ') ;;
  Linux) PKGS=$(printf '%s\n' "$PKGS" | grep -E '^(pcre2|glib|libslirp|openssl|libtpms|spice-protocol) ') ;;
  Windows) PKGS=$(printf '%s\n' "$PKGS" | grep -E '^(zlib|pcre2|glib|pixman|libslirp|openssl|libtpms|spice-protocol|libepoxy) ') ;;
esac

# Our patches on a package: patches/deps/<name>/*.patch (git-format
# diffs, filename order; patches/deps/README.md). The set is named by a
# hash of the files, in the unpacked tree (`.patches`) and in the build
# stamp, so a changed set unpacks the tarball again and rebuilds that
# package alone. Empty when the package has none.
patchset() { # name -> hash or ""
  ls "$ROOT/patches/deps/$1"/*.patch >/dev/null 2>&1 || return 0
  cat "$ROOT/patches/deps/$1"/*.patch | shasum -a 256 | cut -c1-8
}

fetch() { # name tarball sha256 url -> the unpacked, patched source directory
  local name=$1 tar=$2 sha=$3 url=$4 dir set p
  if [ ! -f "$SRC/$tar" ]; then
    echo "==> fetch $url" >&2
    curl -fsSL -o "$SRC/$tar.part" "$url" && mv "$SRC/$tar.part" "$SRC/$tar"
  fi
  [ "$(shasum -a 256 "$SRC/$tar" | cut -d' ' -f1)" = "$sha" ] || {
    echo "build-deps.sh: $tar does not match its pinned sha256 ($sha); delete it to fetch again" >&2; exit 1; }
  dir=$(tar $TARFLAGS -tf "$SRC/$tar" 2>/dev/null | head -1 | cut -d/ -f1 || true)
  set=$(patchset "$name")
  if [ -d "$SRC/$dir" ] && [ "$(cat "$SRC/$dir/.patches" 2>/dev/null)" != "$set" ]; then
    echo "==> $name: the patch set changed; unpacking $tar again" >&2
    rm -rf "$SRC/$dir"
  fi
  if [ ! -d "$SRC/$dir" ]; then
    tar $TARFLAGS -xf "$SRC/$tar" -C "$SRC"
    for p in "$ROOT/patches/deps/$name"/*.patch; do
      [ -f "$p" ] || continue
      echo "==> $name: patch ${p##*/}" >&2
      patch -p1 -s -N --no-backup-if-mismatch -d "$SRC/$dir" < "$p" >&2 || {
        echo "build-deps.sh: $name: ${p##*/} does not apply to $dir" >&2; exit 1; }
    done
    printf '%s\n' "$set" > "$SRC/$dir/.patches"
  fi
  echo "$SRC/$dir"
}

# Every build sees only our prefix and the SDK's own .pc files (libffi,
# for gio); never Homebrew's, or glib would take its gettext and QEMU its
# libpng. The compiler flags name the architecture and the floor, so a
# meson build of the other architecture gets a cross file saying the same
# in meson's terms (pixman picks its SIMD paths by host_machine.cpu_family).
# On Linux the distribution's own .pc files come after ours (zlib and
# libffi for gio and gobject, shared: neither links glib).
if [ "$OS" = Windows ]; then
  # Only our prefix: MSYS2's .pc files are mingw's libraries. The static
  # C runtime, as every other MSVC binary of ours (ADR-026).
  export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
  FLAGS="-D_CRT_SECURE_NO_WARNINGS -D_CRT_NONSTDC_NO_DEPRECATE"
elif [ "$OS" = Linux ]; then
  export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig:$(pkg-config --variable pc_path pkg-config)"
  FLAGS="-fPIC"
else
  export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig:$SDK/usr/lib/pkgconfig"
  # -Werror=unguarded-availability-new as in QEMU's own build
  # (configure-qemu.sh): an SDK declares functions for a later macOS than
  # the floor, and one used without an @available check is a weak import
  # that is NULL on the floor's macOS, a crash at the first call (glib's
  # pipe2() under Xcode 27's SDK, 2026-12-10). The flag reaches the
  # configure probes too, so a function probed through its declaration
  # is only found when the floor has it; glib's bare probe for pipe2()
  # goes through its declaration on macOS (patches/deps/glib).
  FLAGS="-arch $ARCH -mmacosx-version-min=$T -Werror=unguarded-availability-new"
fi
unset PKG_CONFIG_PATH
export CFLAGS="$FLAGS -O2 -I$PREFIX/include" CXXFLAGS="$FLAGS -O2" LDFLAGS="$FLAGS -L$PREFIX/lib"
export CC=cc CXX=c++
# lld-link takes no -L (meson passes the archives by path)
[ "$OS" != Windows ] || LDFLAGS=""
CRT=""
MESON=(meson setup --prefix="$PREFIX" --libdir=lib --buildtype=release --default-library=static -Db_staticpic=true)
if [ "$OS" = Windows ]; then
  # MSYS2's clang for MSVC's ABI, the compiler of the QEMU build these
  # libraries link into (configure-qemu.sh on Windows), with
  # lld-link and Visual Studio's lib for archives. Here as clang-cl, its
  # MSVC-syntax driver: glib's meson takes only that kind for MSVC (with
  # clang's GNU driver it looks for mingw's ssize_t). Meson takes it for
  # a native build.
  export CC=clang-cl CXX=clang-cl
  cat > "$WORK/native.ini" <<INI
[binaries]
c = 'clang-cl'
cpp = 'clang-cl'
ar = 'lib'
c_ld = 'lld-link'
cpp_ld = 'lld-link'
pkg-config = 'pkg-config'
INI
  # meson's name for the static C runtime, which it also hands the
  # linker; the two recipes that are not meson's say it themselves
  MESON+=(--native-file "$WORK/native.ini" -Db_vscrt=mt)
  CRT=-MT
fi
if [ "$OS" = Darwin ] && { [ "$ARCH" != "$(uname -m)" ] || [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; }; then
  cat > "$WORK/cross.ini" <<INI
[binaries]
c = 'cc'
cpp = 'c++'
objc = 'cc'
objcpp = 'c++'
ar = 'ar'
strip = 'strip'
pkg-config = 'pkg-config'
[built-in options]
c_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T', '-Werror=unguarded-availability-new', '-I$PREFIX/include']
c_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T', '-L$PREFIX/lib']
cpp_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T', '-Werror=unguarded-availability-new']
cpp_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T']
objc_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T', '-Werror=unguarded-availability-new', '-I$PREFIX/include']
objc_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T', '-L$PREFIX/lib']
objcpp_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T', '-Werror=unguarded-availability-new']
objcpp_link_args = ['-arch', '$ARCH', '-mmacosx-version-min=$T']
[host_machine]
system = 'darwin'
subsystem = 'macos'
kernel = 'xnu'
cpu_family = '$ARCH'
cpu = '$ARCH'
endian = 'little'
[properties]
needs_exe_wrapper = false
INI
  MESON+=(--cross-file "$WORK/cross.ini")
fi
say() { printf '\n\033[1m==> deps: %s\033[0m\n' "$*"; }
# A step's output goes to $WORK/<name>.log; a failure shows the log's
# tail and stops, so a configure that died is never a mystery.
run() {
  "$@" >> "$WORK/$name.log" 2>&1 || {
    echo "build-deps.sh: $name: '$1' failed; the last lines of $WORK/$name.log:" >&2
    tail -40 "$WORK/$name.log" >&2; exit 1; }
}

# A .pc file for a library built without one (Windows' zlib and pcre2)
write_pc() { # name description libs cflags
  mkdir -p "$PREFIX/lib/pkgconfig"
  printf '%s\n' "prefix=$PREFIX" 'libdir=${prefix}/lib' 'includedir=${prefix}/include' '' \
    "Name: $1" "Description: $2" "Version: $ver" \
    "Libs: -L\${libdir} $3" "Cflags: -I\${includedir}${4:+ $4}" > "$PREFIX/lib/pkgconfig/$1.pc"
}

built=()
while read -r name ver tar sha url; do
  [ -n "$name" ] || continue
  set=$(patchset "$name")
  stamp="$PREFIX/.built-$name-$ver${set:+-p$set}-$T"
  if [ -f "$stamp" ]; then echo "    $name $ver${set:+ (patched $set)} built for $FOR $ARCH"; continue; fi
  src=$(fetch "$name" "$tar" "$sha" "$url")
  b="$WORK/$name"; : > "$WORK/$name.log"
  rm -rf "$b"
  # CFLAGS carries -I$PREFIX/include ahead of the source's own include/:
  # an earlier OpenSSL's installed headers would shadow the new release's
  # (3.5.9's proverr.h under 3.5.10: undeclared PROV_R_* in provider_err.c).
  # install_dev puts them back.
  [ "$name" != openssl ] || rm -rf "$PREFIX/include/openssl"
  say "$name $ver ($ARCH, $FOR)"
  case "$OS-$name" in
    Windows-zlib)
      # No build system worth its weight for one archive: zlib's own
      # sources, compiled as its win32 makefile does.
      ( cd "$src" && rm -f *.obj \
        && for f in adler32 compress crc32 deflate gzclose gzlib gzread gzwrite \
                    infback inffast inflate inftrees trees uncompr zutil; do
             run $CC $CRT $CFLAGS -c $f.c -Fo$f.obj
           done \
        && mkdir -p "$PREFIX/include" "$PREFIX/lib" \
        && run lib -nologo -out:"$PREFIX/lib/z.lib" *.obj && rm -f *.obj \
        && cp zlib.h zconf.h "$PREFIX/include/" )
      write_pc zlib "zlib compression library" -lz "" ;;
    Windows-pcre2)
      # NON-AUTOTOOLS-BUILD's recipe: the generic config.h and pcre2.h,
      # the default character tables, 8-bit, Unicode, no JIT (glib's
      # regexes are not hot in QEMU; without SUPPORT_JIT the JIT's file
      # only has the stubs glib links).
      ( cd "$src/src" && cp config.h.generic config.h && cp pcre2.h.generic pcre2.h \
        && cp pcre2_chartables.c.dist pcre2_chartables.c && rm -f *.obj \
        && for f in pcre2_*.c; do
             case $f in pcre2_dftables.c|pcre2_fuzzsupport.c|pcre2_jit_test.c) continue ;; esac
             run $CC $CRT $CFLAGS -DHAVE_CONFIG_H -DPCRE2_CODE_UNIT_WIDTH=8 -DPCRE2_STATIC \
               -DSUPPORT_UNICODE -DHAVE_STDINT_H -DHAVE_INTTYPES_H -DHAVE_STRING_H \
               -DHAVE_LIMITS_H -DHAVE_ASSERT_H -c $f -Fo${f%.c}.obj
           done \
        && mkdir -p "$PREFIX/include" "$PREFIX/lib" \
        && run lib -nologo -out:"$PREFIX/lib/pcre2-8.lib" *.obj && rm -f *.obj \
        && cp pcre2.h "$PREFIX/include/" )
      write_pc libpcre2-8 "PCRE2 with 8 bit character support" -lpcre2-8 -DPCRE2_STATIC ;;
    Windows-openssl)
      # libcrypto for libtpms, as on the other hosts (track M20): static,
      # no programs, engines or modules, and no assembler (it would want
      # NASM). VC-WIN64A with clang-cl, built by nmake; a static OpenSSL
      # takes the static C runtime itself (/MT). install_dev copies the
      # .pdb MSVC's compiler writes beside the archive, which clang-cl
      # does not: an empty one, deleted again. OpenSSL refuses MSYS2's own
      # perl for a VC target (its paths are Unix ones): MINGW64's.
      ( cd "$src" && run "$WINPERL" Configure VC-WIN64A no-asm --prefix="$PREFIX" --libdir=lib \
          --openssldir="$PREFIX/ssl" no-shared no-tests no-docs no-apps no-engine no-module no-dso \
          CC=clang-cl \
          && run nmake -nologo build_libs \
          && : > ossl_static.pdb && run nmake -nologo install_dev && rm -f "$PREFIX/lib/ossl_static.pdb" \
          && run nmake -nologo distclean )
      write_pc libcrypto "OpenSSL's libcrypto" "-llibcrypto -lws2_32 -lcrypt32 -ladvapi32 -luser32" "" ;;
    Windows-libtpms)
      # The TPM 2.0 behind `-tpmdev libtpms` (patch 88 builds QEMU's TPM
      # on Windows with it). Its autotools cannot drive clang-cl, so its
      # sources are compiled here as src/Makefile.am lists them, TPM 2.0
      # only, with configure's answers for OpenSSL 3.5 and our
      # patches/deps/libtpms/02-windows (src/win32: the clocks, unistd.h,
      # config.h, regex.h). Object names carry the path: tpm2/ and
      # crypto/openssl/ share file names.
      #
      # Its runtime profiles match JSON with POSIX regexes: PCRE2's POSIX
      # wrapper (pcre2posix.c, the pcre2 recipe's sources), built here
      # into the prefix when it is not there, so a set whose pcre2 was
      # built before this needs no rebuild of it.
      if [ ! -f "$PREFIX/lib/pcre2-posix.lib" ]; then
        read -r _ pver ptar psha purl <<< "$(printf '%s\n' "$PKGS" | grep '^pcre2 ')"
        psrc=$(fetch pcre2 "$ptar" "$psha" "$purl")
        # (a relative -Fo: MSYS2 rewrites a C:/ path glued to the flag)
        # (and the pcre2 recipe's generic config.h and flags)
        ( cd "$psrc/src" && { [ -f pcre2.h ] || cp pcre2.h.generic pcre2.h; } \
          && { [ -f config.h ] || cp config.h.generic config.h; } \
          && run $CC $CRT $CFLAGS -DHAVE_CONFIG_H -DPCRE2_CODE_UNIT_WIDTH=8 -DPCRE2_STATIC \
               -DSUPPORT_UNICODE -DHAVE_STDINT_H -DHAVE_INTTYPES_H -DHAVE_STRING_H \
               -DHAVE_LIMITS_H -DHAVE_ASSERT_H -c pcre2posix.c -Fopcre2posix.obj \
          && run lib -nologo -out:"$PREFIX/lib/pcre2-posix.lib" pcre2posix.obj \
          && cp pcre2posix.h "$PREFIX/include/" && rm -f pcre2posix.obj )
      fi
      ( cd "$src/src" && rm -rf obj && mkdir obj \
        && tpm2=$(awk '/^libtpms_tpm2_la_SOURCES *\+?=/ { on = 1 }
                       on { for (i = 1; i <= NF; i++) if ($i ~ /\.c$/) print $i; if ($NF != "\\") on = 0 }' Makefile.am) \
        && for f in disabled_interface.c tpm_debug.c tpm_library.c tpm_memory.c tpm_nvfile.c $tpm2; do
             o=obj/$(printf '%s' "${f%.c}" | tr / _).obj
             run $CC $CRT $CFLAGS -I. -Iwin32 -FIwin32/compat.h -FItpm_library_conf.h \
               -I../include/libtpms -Itpm2 -Itpm2/crypto -Itpm2/crypto/openssl \
               -DTPM_LIBTPMS_CALLBACKS -DTPM_NV_DISK -D_POSIX_ -DTPM_POSIX -DOPENSSL_SUPPRESS_DEPRECATED \
               -DUSE_OPENSSL_FUNCTIONS_SYMMETRIC=1 -DUSE_OPENSSL_FUNCTIONS_EC=1 \
               -DUSE_OPENSSL_FUNCTIONS_ECDSA=1 -DUSE_OPENSSL_FUNCTIONS_RSA=1 \
               -DUSE_OPENSSL_FUNCTIONS_SSKDF=1 -DUSE_EC_POINT_GET_AFFINE_COORDINATES_API=1 \
               -Wno-everything -c "$f" -Fo"$o"
           done \
        && mkdir -p "$PREFIX/include/libtpms" "$PREFIX/lib" \
        && run lib -nologo -out:"$PREFIX/lib/tpms.lib" obj/*.obj && rm -rf obj \
        && cp ../include/libtpms/*.h "$PREFIX/include/libtpms/" )
      write_pc libtpms "libtpms, TPM 2.0" "-ltpms -lpcre2-posix -lpcre2-8" -DPCRE2_STATIC ;;
    Windows-libepoxy)
      # The GL dispatch QEMU's OpenGL code and the embed backend call
      # (WGL here). EGL's dispatch too, as MSYS2's has it: QEMU takes
      # OpenGL only with epoxy/egl.h, though nothing here opens libEGL.
      # Khronos's EGL headers are ours (third_party/khronos).
      # epoxy/common.h declares the API dllimport for every MSVC compiler
      # unless EPOXY_PUBLIC is set, and a static build does not set it:
      # for the library's own objects, and in the .pc file for QEMU's.
      CFLAGS="$CFLAGS -I$ROOT/third_party/khronos -DEPOXY_PUBLIC=extern" \
        run "${MESON[@]}" "$b" "$src" -Dtests=false -Ddocs=false -Degl=yes -Dglx=no -Dx11=false
      run ninja -C "$b" install
      sed -i 's|^Cflags: .*|& -DEPOXY_PUBLIC=extern|' "$PREFIX/lib/pkgconfig/epoxy.pc" ;;
    *-pcre2)
      ( cd "$src" && run ./configure --prefix="$PREFIX" --disable-shared --enable-static \
          --disable-pcre2grep-libz --disable-pcre2grep-libbz2 --disable-pcre2test-libreadline \
          --enable-jit --quiet && run make -j8 && run make install && run make distclean ) ;;
    *-glib)
      # What QEMU uses and nothing that would need more of the system.
      # libffi (gobject) and libintl (a libc without ngettext) come from
      # the subprojects in glib's own tarball (subprojects/packagecache):
      # a stub libintl, since nothing here has a translation to load, and
      # both installed into the prefix as archives beside glib's. On
      # Windows and macOS always the subproject's libffi: an earlier
      # glib's in the prefix would be found instead, and the notices would
      # miss its LICENSE (2.90.2 over 2.90.0 on Windows, 2026-12-11;
      # 2.90.3 over 2.90.2 on a Mac, 2026-12-27). Linux links the
      # distribution's.
      local_ffi=(); [ "$OS" = Linux ] || local_ffi=(--force-fallback-for=libffi)
      run "${MESON[@]}" ${local_ffi[@]+"${local_ffi[@]}"} "$b" "$src" -Dtests=false -Dintrospection=disabled -Dglib_debug=disabled \
        -Dman-pages=disabled -Ddtrace=disabled -Dsystemtap=disabled -Dsysprof=disabled \
        -Dselinux=disabled -Dlibmount=disabled -Dlibelf=disabled -Dnls=disabled \
        -Dxattr=false -Dglib_assert=false -Dglib_checks=false
      run ninja -C "$b" install ;;
    *-pixman)
      run "${MESON[@]}" "$b" "$src" -Dtests=disabled -Ddemos=disabled -Dgtk=disabled -Dlibpng=disabled \
        -Dopenmp=disabled
      run ninja -C "$b" install ;;
    *-libslirp)
      run "${MESON[@]}" "$b" "$src"
      run ninja -C "$b" install
      # On Windows libslirp.h declares its API dllimport unless told the
      # library is static, and its .pc file does not say so
      [ "$OS" != Windows ] || sed -i 's|^Cflags: .*|& -DLIBSLIRP_STATIC|' "$PREFIX/lib/pkgconfig/slirp.pc" ;;
    *-openssl)
      # libcrypto for libtpms (the TPM 2.0 behind `-tpmdev libtpms`, track
      # M20). Static, no programs, no engines or loadable providers: the
      # default provider is compiled in. The LTS line (3.5).
      case "$OS-$ARCH" in
        Darwin-arm64) target=darwin64-arm64-cc ;;
        Darwin-x86_64) target=darwin64-x86_64-cc ;;
        *) target="" ;;
      esac
      ( cd "$src" && run ./Configure $target --prefix="$PREFIX" --libdir=lib \
          no-shared no-tests no-docs no-apps no-engine no-module no-dso \
          && run make -j8 build_libs && run make install_dev && run make distclean ) ;;
    *-libtpms)
      # The TPM 2.0 itself (IBM's, from the TCG reference code), linked
      # into QEMU by our backend (tpm/qemu/tpm_libtpms.c). The GitHub
      # tarball has no configure; autogen.sh makes it and runs it.
      ( cd "$src" && run ./autogen.sh --prefix="$PREFIX" --libdir="$PREFIX/lib" \
          --disable-shared --enable-static --with-openssl --with-tpm2 \
          && run make -j8 && run make install && run make distclean ) ;;
    *-spice-protocol)
      # Headers only, nothing linked: QEMU's `qemu-vdagent` chardev (the
      # clipboard, track M23) builds when they are there. The .pc goes to
      # share/pkgconfig, outside the prefix's search path, so it moves.
      run "${MESON[@]}" "$b" "$src"
      run ninja -C "$b" install
      mkdir -p "$PREFIX/lib/pkgconfig"
      mv -f "$PREFIX/share/pkgconfig/spice-protocol.pc" "$PREFIX/lib/pkgconfig/" ;;
    *-zstd)
      # The library alone: no programs, no shared build.
      run make -C "$src/lib" -j8 libzstd.a CFLAGS="$CFLAGS"
      run make -C "$src/lib" install-static install-includes install-pc PREFIX="$PREFIX" LIBDIR="$PREFIX/lib"
      run make -C "$src/lib" clean ;;
  esac
  rm -f "$PREFIX/.built-$name-$ver"*"-$T"   # the version's stamp with another patch set
  touch "$stamp"
  built+=("$name")
done <<< "$PKGS"

# Nothing shared may be left for a link to prefer over the archives.
rm -f "$PREFIX"/lib/*.dylib "$PREFIX"/lib/*.so "$PREFIX"/lib/*.so.*
# An archive-only prefix: every .pc file's private link line (what a
# static glib needs: pcre2, intl, iconv, ffi, the frameworks) becomes
# public, so `pkg-config --libs` answers the whole static link and no
# consumer has to ask for `--static`. QEMU's meson cannot be asked to
# (its prefer_static means `-static`, fatal on macOS).
python3 - "$PREFIX"/lib/pkgconfig/*.pc <<'PY'
import re, sys
for p in sys.argv[1:]:
    s = open(p).read()
    pub = {}
    for key in ("Libs", "Requires"):
        priv = re.search(r"^%s\.private:[ \t]*(.*)$" % key, s, re.M)
        if not priv or not priv.group(1).strip():
            continue
        m = re.search(r"^%s:[ \t]*(.*)$" % key, s, re.M)
        merged = ((m.group(1).strip() + " ") if m else "") + priv.group(1).strip()
        s = re.sub(r"^%s\.private:.*$\n?" % key, "", s, flags=re.M)
        if m:
            s = re.sub(r"^%s:.*$" % key, lambda _: "%s: %s" % (key, merged), s, count=1, flags=re.M)
        else:
            s = s.rstrip("\n") + "\n%s: %s\n" % (key, merged)
    open(p, "w").write(s)
PY
echo
echo "deps ($ARCH, $FOR): $PREFIX"
ls "$PREFIX/lib"/*.a "$PREFIX/lib"/*.lib 2>/dev/null | sed 's|.*/|    |' || true
[ ${#built[@]} -eq 0 ] || echo "    built now: ${built[*]}"
