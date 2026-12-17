#!/usr/bin/env bash
# Build and install the Flatpak (manifest in packaging/flatpak/).
# Everything is compiled inside the SDK, because the host's glibc is newer
# than the runtime's and host-built binaries cannot run in it, and from
# declared sources only, as Flathub builds it: this checkout's HEAD (not
# its uncommitted changes, which this warns about), the submodules at
# their gitlinks, every tarball by checksum. Nothing built on the host is
# used, so the checkout needs no `scripts/build.sh` first.
#
# Never run this at the same time as `scripts/build-windows.sh`. Both use
# the one `qemu/` tree. The Windows build re-applies the patch queue while
# flatpak-builder copies the tree into its sandbox, the copy comes out half
# patched, and QEMU's compile fails deep inside on a header neither build
# uses (`hw/core/sysbus.h: No such file`). Run one, then the other.
#
# The runtime is `org.gnome.Platform`, because the launcher is mitsuami
# on GTK 4 (ADR-023) and GNOME's runtime carries GTK 4. The first build
# downloads the runtime + SDK pair.
#
#   scripts/package-flatpak.sh              build, install --user, smoke check
#   scripts/package-flatpak.sh --no-install just build into the repo
#   scripts/package-flatpak.sh --no-wine    skip the Wine add-on (below)
#   scripts/package-flatpak.sh --wine-only  only the Wine add-on, onto the installed app
#   scripts/package-flatpak.sh --check      only re-run the smoke check
#   scripts/package-flatpak.sh --local-remote
#                                           ... then offer the build to your
#                                           own installation as a store would
#   scripts/package-flatpak.sh --flathub <tag>
#                                           write the two Flathub repositories'
#                                           contents for release <tag>, and
#                                           lint them; builds nothing
#
# --flathub <tag> wants HEAD at <tag>, the tag signed and on origin (as
# `scripts/release.sh tag` leaves it), and the checks below passing. It
# writes $FLATPAK_BUILD_DIR/flathub/com._2ksbox._2ksbox/ (the manifest,
# cargo-sources.json, flathub.json) and .../com._2ksbox._2ksbox.Wine/ (its
# manifest, flathub.json), this repository's source in each a git `url`,
# `tag` and `commit` instead of the local checkout, and runs Flathub's
# linter (org.flatpak.Builder's flatpak-builder-lint) on both manifests
# and on $FLATPAK_BUILD_DIR/repo, the last build's export (the same
# content but for where the source came from). Copy each folder into its
# Flathub repository: the first time, a pull request to flathub/flathub
# on a branch made from its `new-pr` branch; after that, a commit to
# flathub/com._2ksbox._2ksbox (docs/release.md).
#
# Every build is also exported to an OSTree repository,
# $FLATPAK_BUILD_DIR/repo. --local-remote adds it to your own (default,
# per-user) installation as the remote `2ksbox-local`, with Flathub beside
# it for the runtime, and refreshes its store data: install from it as a
# user installs from Flathub (GNOME Software or KDE Discover, or
# `flatpak install --user 2ksbox-local com._2ksbox._2ksbox`, the Wine
# add-on offered as the app's add-on), and later builds arrive through
# `flatpak update`. It ignores FLATPAK_USER_DIR, which stays the build's.
#
# One add-on, the Wine (M15 step 7), `com._2ksbox._2ksbox.Wine.yml`: a
# manifest of its own built after the app, because the app is its
# runtime. Building Wine from source takes about half an hour more. The
# smoke check expects it unless --no-wine was given. (The KDE add-on, the
# Kirigami launcher for a Plasma session, was removed on 2026-12-04, user.)
#
# Before building, the manifest's pins are checked against this checkout
# (each submodule's commit, QEMU's EDK2, the hash of the Windows-only
# drivers' sources), and the manifests are written to $FLATPAK_BUILD_DIR/
# manifests with HEAD as this repository's commit.
#
# Environment:
#   FLATPAK_USER_DIR    which `--user` installation to use (flatpak's own
#                       variable). Set it if ~/.local/share/flatpak is on
#                       a full filesystem.
#   FLATPAK_BUILD_DIR   where flatpak-builder works, default build/flatpak.
#                       The build tree is several GB (a whole QEMU and a
#                       release Rust workspace), so point it at a disk
#                       with room.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

APPID=com._2ksbox._2ksbox
WINEID=$APPID.Wine
# Both manifests leave the branch to the builder, so the local build is
# `stable` like Flathub's and the add-on's `runtime-version: stable`
# resolves to this app. Every ref below names the branch, because an
# older `master` build may still be installed beside it.
BRANCH=stable
MANIFEST="packaging/flatpak/$APPID.yml"
WINE_MANIFEST="packaging/flatpak/$WINEID.yml"
BUILD_DIR="${FLATPAK_BUILD_DIR:-$ROOT/build/flatpak}"
INSTALL=1 ONLY_CHECK=0 WINE=1 APP=1 LOCAL_REMOTE=0 FLATHUB_TAG=
while [ $# -gt 0 ]; do
  case "$1" in
    --no-install) INSTALL=0; shift ;;
    --no-wine) WINE=0; shift ;;
    --wine-only) APP=0; shift ;;
    --check) ONLY_CHECK=1; shift ;;
    --local-remote) LOCAL_REMOTE=1; shift ;;
    --flathub) FLATHUB_TAG="${2:?package-flatpak.sh: --flathub <tag>}"; shift 2 ;;
    -h|--help) sed -n '2,73p' "$0"; exit 0 ;;
    *) echo "package-flatpak.sh: unknown argument: $1" >&2; exit 2 ;;
  esac
done

smoke() {
  # The app answering from inside its own sandbox. Every companion has to
  # resolve under /app, the same property the tarball's check tests
  # against a different prefix.
  echo "==> flatpak run $APPID --paths"
  local out
  out=$(flatpak run --user --command=2ksbox "$APPID//$BRANCH" --paths) || return 1
  echo "$out"
  local fail=0
  while read -r what path; do
    case "$what" in player|player-x86_64|qemu-img|pc-bios|guest-tools|drivers|prefix) ;; *) continue ;; esac
    case "$what $path" in "drivers ("*|"guest-tools ("*)
      echo "package-flatpak.sh: the app ships no $what disc" >&2; fail=1 ;;
    esac
    case "$path" in "("*) continue ;; /app*) ;; *)
      echo "package-flatpak.sh: $what resolved outside /app: $path" >&2; fail=1 ;;
    esac
  done <<< "$out"
  # The Wine add-on (M15 step 7). With it installed the launcher must
  # find the add-on's Wine and the PE pair under the mount point, and
  # nothing else: a `wine` line outside /app is the host's, which the
  # sandbox cannot run. Without it both lines say so, and that is a
  # failure only when the add-on was expected.
  if flatpak info --user "$WINEID//$BRANCH" >/dev/null 2>&1; then
    echo "==> the Wine add-on is installed: wine and wine-host must be under /app/lib/2ksbox/wine"
    while read -r what path rest; do
      case "$what" in wine|wine-host) ;; *) continue ;; esac
      case "$path" in /app/lib/2ksbox/wine/*) ;; *)
        echo "package-flatpak.sh: $what is $path $rest, not the add-on's" >&2; fail=1 ;;
      esac
    done <<< "$out"
    # And the pair under that Wine, in the sandbox, the way QEMU's remote
    # library starts it (doc 14 "The child's Wine": the same prefix and
    # overrides). With a shared file that does not exist the program
    # loads the executor DLL, says so, and exits 4; exit 3 is a DLL it
    # could not load, anything else a Wine that did not run it. The
    # first run makes the prefix (a few seconds).
    echo "==> the pair under the add-on's Wine"
    local pair
    pair=$(flatpak run --user --command=/app/lib/2ksbox/wine/bin/wine \
      --env=WINEPREFIX="$HOME/.var/app/$APPID/data/2ksbox/wine" \
      --env=WINEDLLOVERRIDES="mscoree,mshtml=" --env=WINEDEBUG=-all \
      "$APPID//$BRANCH" /app/lib/2ksbox/wine/d3dpt-exec-host.exe /nonexistent </dev/null 2>&1) && rc=0 || rc=$?
    printf '%s\n' "$pair" | grep -E '^d3dpt-exec-host' || true
    if [ "$rc" != 4 ] || ! printf '%s\n' "$pair" | grep -q 'd3dpt-exec-host: executor'; then
      echo "package-flatpak.sh: the pair did not start under the add-on's Wine (exit $rc)" >&2; fail=1
    fi
    # and speaks this checkout's protocol: an add-on left from an older
    # build starts as well, and every guest's Direct3D then fails with
    # "protocol mismatch"
    local want got
    want=$(sed -n 's/^#define D3DPT_PROTO_VERSION *\([0-9]*\)u.*/\1/p' d3dpt/d3dpt_proto.h)
    got=$(printf '%s\n' "$pair" | sed -n 's/.*executor .*, protocol \([0-9]*\).*/\1/p' | head -1)
    if [ "$got" != "$want" ]; then
      echo "package-flatpak.sh: the Wine add-on's executor speaks protocol ${got:-?}, this checkout $want: rebuild it (--wine-only)" >&2; fail=1
    fi
  elif [ "$WINE" = 1 ]; then
    echo "package-flatpak.sh: the Wine add-on $WINEID//$BRANCH is not installed" >&2; fail=1
  else
    echo "==> no Wine add-on installed (--no-wine): Direct3D below the Vulkan floor is off in this app"
  fi
  # The companions QEMU dlopens by name: the Direct3D executor, the DXVK
  # it runs on and the remote library. They are in no import table,
  # so nothing above would notice their absence. The packaged *player*
  # knows where they should be (`player-core/src/companions.rs`), and
  # `--companions` prints what it resolved. Inside the sandbox the answer
  # has to be under /app. "(not shipped)" means the build made one and did
  # not stage it, or did not make it at all.
  echo "==> flatpak run $APPID --companions"
  local comp
  comp=$(flatpak run --user --command=2ksbox-player "$APPID//$BRANCH" --companions) || return 1
  echo "$comp"
  while read -r what path; do
    case "$what" in d3dpt-exec|dxvk|dxvk-d3d11|dxvk-dxgi|d3dpt-remote) ;; *) continue ;; esac
    case "$path" in
      /app/*) ;;
      "(not"*) echo "package-flatpak.sh: the app ships no $what (its build step failed, or staged nothing)" >&2; fail=1 ;;
      *) echo "package-flatpak.sh: $what is $path, outside /app" >&2; fail=1 ;;
    esac
  done <<< "$comp"
  # The user's files reach the app only through the document portal
  # (no `--filesystem`, `launcher_core::grants`). A file picked in the
  # portal's dialog arrives as a document under $XDG_RUNTIME_DIR/doc; the
  # launcher must know it is that Flatpak, keep the document as it is,
  # and QEMU must open it, which its filesystem's refused lock test broke
  # until patch 108. A disk image made by the sandbox's qemu-img in the
  # app's own directory, then moved where the app cannot reach it (the
  # build directory: a file the app could open is kept by its own path),
  # and exported the way the dialog would.
  echo "==> the portal: a disk image picked through the document portal"
  local own="$HOME/.var/app/$APPID" made img doc kept qimg="/app/libexec/2ksbox/qemu-img"
  made="$own/portal-check.qcow2" img="$BUILD_DIR/portal-check.qcow2"
  mkdir -p "$own"; rm -f "$made" "$img"
  case "$(flatpak run --user --command=2ksbox "$APPID//$BRANCH" --reach / 2>/dev/null | tail -1)" in
    "portal true") echo "portal         the app reaches files through the document portal only" ;;
    *) echo "package-flatpak.sh: the app does not see itself as the portal Flatpak (grants::portal)" >&2; fail=1 ;;
  esac
  if flatpak run --user --command="$qimg" "$APPID//$BRANCH" create -q -f qcow2 "$made" 16M 2>/dev/null \
     && mv "$made" "$img" && doc=$(flatpak document-export --app="$APPID" -r -w "$img" 2>/dev/null) && [ -n "$doc" ]; then
    kept=$(flatpak run --user --command=2ksbox "$APPID//$BRANCH" --picked "$doc" 2>/dev/null || true)
    echo "picked         $doc -> $kept"
    [ "$kept" = "$doc" ] || {
      echo "package-flatpak.sh: a portal document was kept as '$kept', not as itself" >&2; fail=1; }
    if flatpak run --user --command="$qimg" "$APPID//$BRANCH" snapshot -c check "$doc" >/dev/null 2>&1 \
       && flatpak run --user --command="$qimg" "$APPID//$BRANCH" info "$doc" 2>/dev/null | grep -q "^file format: qcow2"; then
      echo "qemu-img       a snapshot made and the image read through the portal (patch 108)"
    else
      echo "package-flatpak.sh: qemu-img cannot use a portal document (patch 108?)" >&2; fail=1
    fi
    flatpak document-unexport "$img" >/dev/null 2>&1 || true
  else
    echo "package-flatpak.sh: no disk image to export (qemu-img create in the sandbox, or flatpak document-export, failed)" >&2; fail=1
  fi
  rm -f "$img"
  # The devices (KVM, the CD/DVD drive, gamepads): the app asks for all
  # of them (`--device=all`), so the new-machine form warns about none
  # and the drive row can be used. A user can take them away (Flatseal,
  # `flatpak override --nodevice=all`); then the form's acceleration
  # note, its disabled drive row and its controller row say, in the
  # warning colour, how to allow them again. `--kvm` prints what the
  # form shows, for a new XP machine.
  echo "==> the devices (the new-machine form)"
  local opened closed
  opened=$(flatpak run --user --command=2ksbox "$APPID//$BRANCH" --kvm 2>/dev/null || true)
  printf '%s\n' "$opened" | grep -E '^(accel note|drive row|pad note)' | sed 's/^/granted        /'
  if printf '%s\n' "$opened" | grep -q "cannot reach"; then
    echo "package-flatpak.sh: with the app's own devices the form still says it cannot reach one" >&2; fail=1
  fi
  closed=$(flatpak run --user --nodevice=all --command=2ksbox "$APPID//$BRANCH" --kvm 2>/dev/null || true)
  printf '%s\n' "$closed" | grep -E '^(accel note|drive row|pad note)' | sed 's/^/--nodevice=all /'
  printf '%s\n' "$closed" | grep -q "^accel note (warning): The app cannot reach this computer's hardware virtualization" || {
    echo "package-flatpak.sh: without KVM the acceleration note does not warn how to allow it" >&2; fail=1; }
  printf '%s\n' "$closed" | grep -q "^drive row: shown, disabled; note (warning): The app cannot reach this computer's CD/DVD drive" || {
    echo "package-flatpak.sh: without devices the drive row is not shown disabled with its warning" >&2; fail=1; }
  printf '%s\n' "$closed" | grep -q "^pad note (warning): The app cannot reach this computer's gamepads" || {
    echo "package-flatpak.sh: without devices the controller row does not warn how to allow gamepads" >&2; fail=1; }
  # The data directory is the one thing a Flatpak deliberately moves: it
  # lands under ~/.var/app/<app-id>, not ~/.local/share.
  case "$out" in *"/.var/app/$APPID/"*) ;; *)
    echo "package-flatpak.sh: the library is not under ~/.var/app/$APPID" >&2; fail=1 ;;
  esac
  # And the window, which `--paths` never reaches. The launcher is GTK 4
  # (ADR-023), out of the runtime rather than /app, so a wrong `runtime:`
  # line would break it while every check above stayed green. So ask for a
  # real window: the launcher's own headless grab (`LAUNCHER_SHOT`), on a
  # private Broadway display started inside the sandbox (the runtime's
  # `gtk4-broadwayd`), so nothing opens on the desktop, and a PNG out of
  # it.
  # In the app's own directory, not /tmp: the sandbox has a /tmp of its
  # own, so a grab written there is invisible to this shell, and the app
  # reaches nothing else of the host's. ~/.var/app/<id> is the same path
  # on both sides.
  local shot="$own/window-check.png"
  rm -f "$shot"
  echo "==> flatpak run $APPID (window grab on Broadway)"
  flatpak run --user --command=sh --env=LAUNCHER_SHOT="$shot" "$APPID//$BRANCH" -c '
      gtk4-broadwayd :37 >/dev/null 2>&1 & b=$!
      sleep 1
      GDK_BACKEND=broadway BROADWAY_DISPLAY=:37 GTK_USE_PORTAL=0 timeout 60 2ksbox
      kill $b' >/dev/null 2>&1 || true
  if [ -s "$shot" ]; then
    echo "window         $(du -h "$shot" | cut -f1) grabbed on Broadway: GTK 4 from the runtime"
    rm -f "$shot"
  else
    echo "package-flatpak.sh: the app drew no window (LAUNCHER_SHOT on Broadway) — is GTK 4 in the runtime?" >&2
    fail=1
  fi
  return $fail
}

if [ "$ONLY_CHECK" = 1 ]; then smoke; exit $?; fi

command -v flatpak-builder >/dev/null || { echo "flatpak-builder not installed" >&2; exit 1; }

# --- the manifest's pins against this checkout --------------------------
# Flathub reads the commits and hashes literally, so they are written in
# the manifests and checked here rather than filled in.
pin_fail=0
pin() {  # <manifest> <url> <commit>: the source with that url has that commit
  local got
  got=$(awk -v u="$2" '$0 ~ "url: "u"$" {f=1; next} f && /commit:/ {print $2; exit}' "$1")
  if [ "$got" != "$3" ]; then
    echo "package-flatpak.sh: $(basename "$1") pins $2 at ${got:-nothing}, the checkout at $3" >&2; pin_fail=1
  fi
}
gitlink() { git ls-tree HEAD "$1" | awk '{print $3}'; }
pin "$MANIFEST" https://gitlab.com/qemu-project/qemu.git "$(gitlink qemu)"
pin "$MANIFEST" https://github.com/kjliew/qemu-3dfx.git "$(gitlink third_party/qemu-3dfx)"
pin "$MANIFEST" https://github.com/doitsujin/dxvk "$(gitlink third_party/dxvk)"
pin "$WINE_MANIFEST" https://github.com/doitsujin/dxvk "$(gitlink third_party/dxvk)"
edk2=$(git -C qemu ls-tree "$(gitlink qemu)" roms/edk2 2>/dev/null | awk '{print $3}')
[ -n "$edk2" ] || { echo "package-flatpak.sh: no qemu/ objects to read QEMU's EDK2 pin from (git submodule update --init qemu)" >&2; exit 1; }
pin "$MANIFEST" https://github.com/tianocore/edk2.git "$edk2"
for w in berkeley-softfloat-3 berkeley-testfloat-3 keycodemapdb; do
  rev=$(git -C qemu show "$(gitlink qemu):subprojects/$w.wrap" | sed -n 's/^revision = //p')
  pin "$MANIFEST" "https://gitlab.com/qemu-project/$w.git" "$rev"
done
for d in wddm viogpudo driver9x agent; do
  k=$(scripts/windows-drivers.sh key "$d")
  grep -q "/windows-drivers/$d-$k.tar.gz\$" "$MANIFEST" || {
    echo "package-flatpak.sh: the manifest's $d is not the build of these sources ($d-$k.tar.gz):" >&2
    echo "  publish it on the PC (scripts/windows-drivers.sh publish $d), then put its url and sha256 in the manifest" >&2
    pin_fail=1; }
done
# every crates.io package of the four lock files vendored (a lock moved
# on without scripts/gen-flatpak-cargo-sources.sh fails offline, late)
missing=$(python3 - packaging/flatpak/cargo-sources.json Cargo.lock launcher-mitsuami/Cargo.lock \
    player-mitsuami/Cargo.lock guest-agent/Cargo.lock <<'EOF'
import re, sys
have = set(re.findall(r'"dest": "cargo/vendor/([^"]+)"', open(sys.argv[1]).read()))
for lock in sys.argv[2:]:
    for name, ver, src in re.findall(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"\nsource = "([^"]+)"', open(lock).read()):
        if src.startswith("registry+") and f"{name}-{ver}" not in have:
            print(f"{lock}: {name} {ver}")
EOF
)
if [ -n "$missing" ]; then
  printf 'package-flatpak.sh: crates not in packaging/flatpak/cargo-sources.json (scripts/gen-flatpak-cargo-sources.sh):\n%s\n' "$missing" >&2
  pin_fail=1
fi
[ "$pin_fail" = 0 ] || exit 1

# --- Flathub's repositories, for a release tag ---------------------------
flathub() {
  local tag=$FLATHUB_TAG url=https://github.com/Roboport-Tecnologia/2ksbox.git out="$BUILD_DIR/flathub" commit fail=0
  commit=$(git rev-parse -q --verify "refs/tags/$tag^{commit}") || {
    echo "package-flatpak.sh: no tag $tag here (scripts/release.sh tag)" >&2; return 1; }
  [ "$(git rev-parse HEAD)" = "$commit" ] || {
    echo "package-flatpak.sh: HEAD is not $tag; check it out first, so the checks above are the tag's" >&2; return 1; }
  git cat-file -p "refs/tags/$tag" | grep -q -- '-----BEGIN [A-Z ]*SIGNATURE-----' || {
    echo "package-flatpak.sh: $tag is not a signed tag (scripts/release.sh tag signs it)" >&2; return 1; }
  [ "$(git ls-remote origin "refs/tags/$tag^{}" | cut -f1)" = "$commit" ] || {
    echo "package-flatpak.sh: $tag is not on origin at $commit; push it first" >&2; return 1; }
  rm -rf "$out" && mkdir -p "$out/$APPID" "$out/$WINEID"
  cp "packaging/flatpak/$APPID.yml" packaging/flatpak/cargo-sources.json packaging/flatpak/flathub.json "$out/$APPID/"
  cp "packaging/flatpak/$WINEID.yml" packaging/flatpak/flathub.json "$out/$WINEID/"
  local m
  for m in "$out/$APPID/$APPID.yml" "$out/$WINEID/$WINEID.yml"; do
    python3 scripts/flathub-source.py "$m" "$url" "$tag" "$commit" || return 1
  done
  echo "==> $out"
  find "$out" -type f | sed "s|^$out/|    |" | sort
  # Flathub's linter, as its builders run it
  if ! flatpak info --user org.flatpak.Builder >/dev/null 2>&1; then
    echo "==> installing org.flatpak.Builder (Flathub's linter)"
    flatpak install --user -y --noninteractive flathub org.flatpak.Builder >/dev/null
  fi
  local lint=(flatpak run --user --command=flatpak-builder-lint org.flatpak.Builder)
  for m in "$out/$APPID/$APPID.yml" "$out/$WINEID/$WINEID.yml"; do
    echo "==> flatpak-builder-lint manifest $(basename "$m")"
    "${lint[@]}" manifest "$m" || fail=1
  done
  if [ -d "$REPO" ]; then
    echo "==> flatpak-builder-lint repo $REPO (the last build)"
    "${lint[@]}" repo "$REPO" || fail=1
  else
    echo "==> no $REPO yet: build once, then lint again for the repository's checks"
  fi
  if [ "$fail" = 0 ]; then echo "==> ready for Flathub: $out"; else echo "package-flatpak.sh: Flathub's linter has complaints (above)" >&2; fi
  return $fail
}
REPO="$BUILD_DIR/repo"
if [ -n "$FLATHUB_TAG" ]; then flathub; exit $?; fi

# --- the manifests, with this commit -------------------------------------
# The app and the Wine add-on build this repository from git at HEAD.
HEAD_COMMIT=$(git rev-parse HEAD)
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  echo "package-flatpak.sh: WARNING: uncommitted changes are not in this build; it builds HEAD ($(git rev-parse --short HEAD))" >&2
fi
GEN="$BUILD_DIR/manifests"
rm -rf "$GEN" && mkdir -p "$GEN"
cp packaging/flatpak/*.yml packaging/flatpak/*.json packaging/flatpak/*.xml "$GEN/"
for m in "$APPID.yml" "$WINEID.yml"; do
  grep -q '# @2KSBOX-COMMIT@' "$GEN/$m" || { echo "package-flatpak.sh: $m has no @2KSBOX-COMMIT@ marker" >&2; exit 1; }
  sed -i -e "s|^\( *\)path: \.\./\.\.\$|\1path: $ROOT|" -e "s|# @2KSBOX-COMMIT@|commit: $HEAD_COMMIT|" "$GEN/$m"
done
MANIFEST="$GEN/$APPID.yml"
WINE_MANIFEST="$GEN/$WINEID.yml"
echo "==> building $(git rev-parse --short HEAD) from git"

mkdir -p "$BUILD_DIR"
avail=$(df -Pk "$BUILD_DIR" | awk 'NR==2 {print int($4/1048576)}')
[ "$avail" -ge 12 ] || {
  echo "package-flatpak.sh: only ${avail} GB free at $BUILD_DIR; a QEMU + Rust build needs ~12 GB." >&2
  echo "Set FLATPAK_BUILD_DIR to somewhere with room." >&2; exit 1; }
echo "==> installation: ${FLATPAK_USER_DIR:-$HOME/.local/share/flatpak}"
echo "==> build dir:    $BUILD_DIR (${avail} GB free)"

args=(--user --force-clean --default-branch="$BRANCH" --state-dir "$BUILD_DIR/state" --repo "$REPO")
[ "$INSTALL" = 1 ] && args+=(--install)
if [ "$APP" = 1 ]; then
  flatpak-builder "${args[@]}" --install-deps-from=flathub "$BUILD_DIR/build" "$MANIFEST"
fi
if [ "$WINE" = 1 ]; then
  # The add-on builds against the *installed* app (its runtime), so it
  # needs --install above, and the mingw SDK extension the manifest names.
  [ "$INSTALL" = 1 ] || { echo "package-flatpak.sh: the Wine add-on builds against the installed app; drop --no-install or pass --no-wine" >&2; exit 2; }
  flatpak info --user "$APPID//$BRANCH" >/dev/null 2>&1 || { echo "package-flatpak.sh: $APPID//$BRANCH is not installed; build the app first" >&2; exit 1; }
  flatpak-builder "${args[@]}" --install-deps-from=flathub "$BUILD_DIR/build-wine" "$WINE_MANIFEST"
fi

# the repository's store data (AppStream, icons) for whoever adds it
flatpak build-update-repo --prune --title="2ksbox (local build)" "$REPO" >/dev/null

local_remote() {
  # the user's own installation, not the build's
  local u=(env -u FLATPAK_USER_DIR flatpak)
  "${u[@]}" remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
  # unsigned: the repository is this machine's own build output
  "${u[@]}" remote-add --user --if-not-exists --no-gpg-verify --title="2ksbox (local build)" 2ksbox-local "file://$REPO"
  "${u[@]}" remote-modify --user --url="file://$REPO" 2ksbox-local
  "${u[@]}" update --user --appstream 2ksbox-local >/dev/null
  echo "==> remote 2ksbox-local in your own installation: $REPO"
  if "${u[@]}" info --user "$APPID//$BRANCH" >/dev/null 2>&1; then
    echo "    installed there already; this build arrives with: flatpak update --user"
  else
    echo "    install it from GNOME Software / KDE Discover, or:"
    echo "      flatpak install --user 2ksbox-local $APPID"
  fi
}

[ "$INSTALL" = 1 ] || { echo "built (not installed): $BUILD_DIR/build, exported to $REPO"; [ "$LOCAL_REMOTE" = 0 ] || local_remote; exit 0; }
smoke
echo "installed: flatpak run $APPID//$BRANCH"
[ "$LOCAL_REMOTE" = 0 ] || local_remote
