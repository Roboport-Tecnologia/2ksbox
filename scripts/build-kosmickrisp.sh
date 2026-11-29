#!/usr/bin/env bash
# Build KosmicKrisp, Mesa's Vulkan driver on Metal, from a pinned Mesa
# release with our patches (patches/mesa/), into build/kosmickrisp/out:
#
#   out/lib/libvulkan_kosmickrisp_2ksbox.dylib
#   out/share/vulkan/icd.d/kosmickrisp.json   (library_path relative)
#
# The leaf name is our own: dyld matches a library already loaded, or one
# on DYLD_LIBRARY_PATH, by its leaf name even when the loader names a full
# path, so a run with the SDK's lib/ on that path loaded the SDK's driver
# in place of ours under the same name.
#
# It is the Vulkan driver the Direct3D executor runs DXVK on (doc 14,
# ADR-019): the player in a checkout names it (player-core's
# companions.rs), scripts/test.sh runs on it, and scripts/package-macos.sh
# copies it into the app. The LunarG SDK's own build stays only as the
# Vulkan loader's source and a fallback when this one is missing. Ours
# because the SDK's has bugs we fix before upstream ships them (a
# dual-source blend that corrupted its compiler's heap: Heaven and every
# game with such a shader froze the player; patches/mesa/README.md), and
# nothing the app carries comes from a binary we cannot rebuild.
#
#   scripts/build-kosmickrisp.sh            build (skipped when up to date)
#   scripts/build-kosmickrisp.sh --clean    from scratch
#
# Apple Silicon only (KosmicKrisp has no Intel path; the Intel app has no
# Vulkan, ADR-019). Two meson builds of the same tree:
#
#   1. tools/  Mesa's precompile tools (mesa_clc, vtn_bindgen2, kk_clc),
#              which compile the driver's OpenCL C kernels at build time.
#              They need LLVM, clang, SPIRV-LLVM-Translator and
#              SPIRV-Tools: Homebrew's (brew install llvm
#              spirv-llvm-translator spirv-tools), build tools only.
#   2. build/  the driver alone with those tools (-Dmesa-clc=system,
#              -Dprecomp-compiler=system), seeing no Homebrew .pc file, so
#              it links only the system's libraries: no SPIRV-Tools, zstd
#              or expat, as the SDK's build links none. The result's
#              otool -L is checked.
#
# Mesa's Python (mako, PyYAML, packaging) is a uv venv in
# build/kosmickrisp/venv, versions pinned here.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
[ "$(uname -s)" = Darwin ] || { echo "build-kosmickrisp.sh: macOS only" >&2; exit 1; }
[ "$(uname -m)" = arm64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" != 1 ] || {
  echo "build-kosmickrisp.sh: Apple Silicon only (no Vulkan in the Intel build, ADR-019)" >&2; exit 1; }

CLEAN=""
case "${1:-}" in
  '') ;;
  --clean) CLEAN=1 ;;
  -h|--help) sed -n '2,36p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) echo "build-kosmickrisp.sh: unknown argument: $1" >&2; exit 2 ;;
esac

MESA_VERSION=26.3.1
MESA_TAR=mesa-$MESA_VERSION.tar.xz
# docs/relnotes/26.3.1.rst on Mesa's main
MESA_SHA512=9d56fe98a0b3199f671363c1e3c195eaf5a7465cff6b4fddf6663ca2272537f950b666c466468f5e94318d660f6ef503c4e523feda42c0d1ef89b31392a26272
MESA_URL=https://archive.mesa3d.org/$MESA_TAR
PY_PKGS=(mako==1.4.3 pyyaml==6.0.4 packaging==26.4)

K="$ROOT/build/kosmickrisp"
LIB=libvulkan_kosmickrisp_2ksbox.dylib
SRC="$K/src"; OUT="$K/out"; HOST="$K/host"
T="${MACOSX_DEPLOYMENT_TARGET:-$("$ROOT/scripts/macos-floor.sh")}"
case "$T" in *.*) ;; *) T="$T.0" ;; esac
export MACOSX_DEPLOYMENT_TARGET="$T"
[ -z "$CLEAN" ] || rm -rf "$K/tools" "$K/build" "$OUT" "$HOST" "$K/.stamp"
mkdir -p "$SRC"

say() { printf '\n\033[1m==> kosmickrisp: %s\033[0m\n' "$*"; }
die() { echo "build-kosmickrisp.sh: $*" >&2; exit 1; }
for t in meson ninja pkg-config cc uv; do
  command -v "$t" >/dev/null || die "no $t (build tools; they ship nothing)"
done
BREW="$(brew --prefix 2>/dev/null || echo /opt/homebrew)"
LLVM_BIN="$BREW/opt/llvm/bin"
[ -x "$LLVM_BIN/llvm-config" ] || die "no $LLVM_BIN/llvm-config (brew install llvm spirv-llvm-translator spirv-tools: build tools for Mesa's kernel compiler)"

set_hash=""
if ls "$ROOT"/patches/mesa/*.patch >/dev/null 2>&1; then
  set_hash=$(cat "$ROOT"/patches/mesa/*.patch | shasum -a 256 | cut -c1-8)
fi
stamp="$MESA_VERSION $set_hash $T $(shasum -a 256 "$0" | cut -c1-8)"
if [ -f "$OUT/lib/$LIB" ] && [ "$(cat "$K/.stamp" 2>/dev/null)" = "$stamp" ]; then
  echo "    KosmicKrisp $MESA_VERSION (patches $set_hash) is built: $OUT"
  exit 0
fi

# The tarball, checked, unpacked and patched afresh whenever the patch set
# changed (as build-deps.sh does for its packages)
if [ ! -f "$SRC/$MESA_TAR" ]; then
  say "fetch $MESA_URL"
  curl -fsSL -o "$SRC/$MESA_TAR.part" "$MESA_URL" && mv "$SRC/$MESA_TAR.part" "$SRC/$MESA_TAR"
fi
[ "$(shasum -a 512 "$SRC/$MESA_TAR" | cut -d' ' -f1)" = "$MESA_SHA512" ] || \
  die "$MESA_TAR does not match its pinned sha512; delete it to fetch again"
TREE="$SRC/mesa-$MESA_VERSION"
if [ -d "$TREE" ] && [ "$(cat "$TREE/.patches" 2>/dev/null)" != "$set_hash" ]; then
  echo "    the patch set changed: unpacking again"
  rm -rf "$TREE" "$K/tools" "$K/build"
fi
if [ ! -d "$TREE" ]; then
  say "unpack $MESA_TAR"
  tar -xf "$SRC/$MESA_TAR" -C "$SRC"
  for p in "$ROOT"/patches/mesa/*.patch; do
    [ -f "$p" ] || continue
    echo "    patch ${p##*/}"
    patch -p1 -s -N --no-backup-if-mismatch -d "$TREE" < "$p" || die "${p##*/} does not apply to mesa-$MESA_VERSION"
  done
  printf '%s\n' "$set_hash" > "$TREE/.patches"
fi

# Mesa's Python modules
VENV="$K/venv"
if [ ! -x "$VENV/bin/python" ] || [ "$(cat "$VENV/.pkgs" 2>/dev/null)" != "${PY_PKGS[*]}" ]; then
  say "python venv (${PY_PKGS[*]})"
  rm -rf "$VENV"
  uv venv -q --python 3.12 "$VENV"
  uv pip install -q --python "$VENV/bin/python" "${PY_PKGS[@]}"
  printf '%s\n' "${PY_PKGS[*]}" > "$VENV/.pkgs"
fi
export PATH="$VENV/bin:$PATH"

COMMON=(-Dbuildtype=release -Db_ndebug=true -Dvulkan-drivers=kosmickrisp -Dgallium-drivers=
        -Dopengl=false -Dgles1=disabled -Dgles2=disabled -Degl=disabled -Dglx=disabled
        -Dvulkan-layers= -Dtools= -Dzstd=disabled -Dxmlconfig=disabled -Dvalgrind=disabled
        -Dlibunwind=disabled)

# 1. The precompile tools, on Homebrew's LLVM
if [ ! -x "$HOST/bin/kk_clc" ] || [ ! -x "$HOST/bin/mesa_clc" ] || [ ! -x "$HOST/bin/vtn_bindgen2" ]; then
  say "tools (mesa_clc, vtn_bindgen2, kk_clc)"
  rm -rf "$K/tools"
  (
    export PATH="$LLVM_BIN:$PATH"
    meson setup "$K/tools" "$TREE" --prefix="$HOST" "${COMMON[@]}" -Dplatforms= -Dllvm=enabled \
      -Dmesa-clc=enabled -Dinstall-mesa-clc=true -Dprecomp-compiler=enabled -Dinstall-precomp-compiler=true \
      > "$K/tools.log" 2>&1 || { tail -30 "$K/tools.log"; exit 1; }
    ninja -C "$K/tools" src/compiler/clc/mesa_clc src/compiler/spirv/vtn_bindgen2 src/kosmickrisp/clc/kk_clc \
      >> "$K/tools.log" 2>&1 || { tail -30 "$K/tools.log"; exit 1; }
  ) || die "the tools failed to build ($K/tools.log)"
  mkdir -p "$HOST/bin"
  cp "$K/tools/src/compiler/clc/mesa_clc" "$K/tools/src/compiler/spirv/vtn_bindgen2" \
     "$K/tools/src/kosmickrisp/clc/kk_clc" "$HOST/bin/"
fi

# 2. The driver, on the system's libraries only
say "driver (macOS $T)"
rm -rf "$K/build" "$OUT"
(
  export PATH="$HOST/bin:$PATH"
  export PKG_CONFIG_LIBDIR="$K/no-pkgconfig"; unset PKG_CONFIG_PATH
  meson setup "$K/build" "$TREE" --prefix="$OUT" --libdir=lib "${COMMON[@]}" -Dplatforms=macos -Dllvm=disabled \
    -Dmesa-clc=system -Dprecomp-compiler=system -Dspirv-tools=disabled \
    > "$K/build.log" 2>&1 || { tail -30 "$K/build.log"; exit 1; }
  ninja -C "$K/build" src/kosmickrisp/vulkan/libvulkan_kosmickrisp.dylib \
    src/kosmickrisp/vulkan/kosmickrisp_mesa_icd.aarch64.json >> "$K/build.log" 2>&1 || { tail -30 "$K/build.log"; exit 1; }
) || die "the driver failed to build ($K/build.log)"

mkdir -p "$OUT/lib" "$OUT/share/vulkan/icd.d"
install -m755 "$K/build/src/kosmickrisp/vulkan/libvulkan_kosmickrisp.dylib" "$OUT/lib/$LIB"
install_name_tool -id "@rpath/$LIB" "$OUT/lib/$LIB"
codesign -f -s - "$OUT/lib/$LIB" 2>/dev/null
api=$(sed -n 's/.*"api_version": *"\([^"]*\)".*/\1/p' "$K/build/src/kosmickrisp/vulkan/kosmickrisp_mesa_icd.aarch64.json" | head -1)
cat > "$OUT/share/vulkan/icd.d/kosmickrisp.json" <<JSON
{
    "ICD": {
        "api_version": "${api:-1.4.0}",
        "library_path": "../../../lib/$LIB"
    },
    "file_format_version": "1.0.1"
}
JSON

# Only the system's libraries and frameworks
bad=$(otool -L "$OUT/lib/$LIB" | tail -n +2 | awk '{print $1}' \
  | grep -Ev "^(/usr/lib/|/System/Library/|@rpath/$LIB\$)" || true)
[ -z "$bad" ] || die "the driver links outside the system: $bad"

printf '%s\n' "$stamp" > "$K/.stamp"
echo "    KosmicKrisp $MESA_VERSION (patches $set_hash): $OUT"
