# Releasing 2ksbox

A release is a version in the root `Cargo.toml`, store packages built
from one commit of `main`, and a `v<version>` tag on that commit. The
project publishes binaries only through the app stores (ADR-028): the
tag and the source are what GitHub gets. The store listings, the
submission steps and the store business notes are in the private store
repository, not here.

## The version

The root `Cargo.toml`'s `[workspace.package] version` is the app's
version. These carry it too, and `scripts/release.sh check` fails until
they agree:

| Where | What |
|---|---|
| `launcher-mitsuami/Cargo.toml`, `player-mitsuami/Cargo.toml` | their own workspaces, so their own `version` |
| `packaging/windows/app.manifest` | `assemblyIdentity version="A.B.C.0"` |
| `packaging/linux/com._2ksbox._2ksbox.metainfo.xml` | the first `<release>`, newest first, with the release's date |
| `manual/src/content/docs/release-notes.mdx` | a `## A.B.C` section |

The macOS `Info.plist` and the MSIX take the version from `Cargo.toml`
when they are packed. The Store refuses a first number of 0, and App
Store Connect a `CFBundleVersion` it has seen before, so every upload
needs a higher version than the last.

The guest-tools ISO's display drivers take it when they are built
(`guest-tools/version.sh`, since 2026-12-16; user): a VERSIONINFO
`FileVersion` in Win98's `d3dpt9x.drv` and `d3dpt9hl.dll`, XP's
`d3dptdisp.dll` and `d3dptvid.sys`, and the WDDM driver's
`d3dptkmd.sys`, `d3dptumd.dll` and `d3dpt11.dll` (what dxdiag's
Display tab and Device Manager show), and every INF's `DriverVer`
(`A.B.C.0`, the commit's date). The WDDM installer
(`wddm-install.ps1`) keeps `A.B.C` and sets the fourth number itself, so
a new build of one release still replaces the last. A bump rebuilds the
ISO (`build.sh`'s guest stamp; `test.sh`'s `driver-version` checks it)
and changes the prebuilt drivers' keys, so after it the PC publishes
`wddm` and `driver9x` again (`scripts/windows-drivers.sh publish wddm
driver9x`), or the hosts that fetch them (Linux, the Mac, Flathub) have
none.

## Steps

1. **Land everything on `main`** and push it. Bump the version in the
   files above, write the release notes in the manual (short and
   plain; the stores' *What's New* is taken from them). An item that
   came from a contributor's pull request ends with its credit, the
   pull request and the author's GitHub name, both linked (user,
   2026-12-27): `([#15](…/pull/15) by [@name](https://github.com/name))`;
   the metainfo keeps the text without the links. Copy the notes into
   the metainfo with `scripts/metainfo-notes.py write`, and set the
   metainfo release's date to the day you tag.
2. **Run the gate on Linux** from that commit: `scripts/build.sh`,
   `scripts/test.sh all`, `scripts/package-linux.sh` and
   `scripts/package-flatpak.sh`. Compare failures against the known
   ones in `docs/00-status.md` "Open threads" before calling one new.
   After any dependency change, `scripts/gen-flatpak-cargo-sources.sh`
   first.
3. **Run the gate on the PC**: `scripts\win.ps1 build` and
   `scripts\win.ps1 test` from PowerShell, then the Store MSIX
   (`build-windows.md` "The Store package") with Partner Center's
   identity, through the certification kit.
4. **Run the gate on the Air**: `scripts/build.sh`, `scripts/test.sh
   all`, then the App Store package (`build-macos.md` "The App Store
   package") and TestFlight on it.
5. **Tag**: `scripts/release.sh check`, then `scripts/release.sh tag`.
   Besides the version table above, `check` wants `main` checked out,
   no uncommitted change to a tracked file (a submodule's patched tree
   does not count), HEAD level with `origin/main` and no `v<version>`
   tag yet; `tag` runs the same checks, makes a signed tag on HEAD
   (`git tag -s`, with git's configured signing key) and pushes it to
   `origin`. Every package uploaded must come from the
   tagged commit; if a fix lands after the tag, it is the next version.
6. **Upload** both packages from the store repository's submission
   steps. **Flathub**: with the tag checked out,
   `scripts/package-flatpak.sh --flathub v<version>` writes the two
   Flathub repositories' contents (`flathub/com._2ksbox._2ksbox`, and
   `.Wine`, under `FLATPAK_BUILD_DIR`), this repository's source in
   each a git `url` + `tag` + `commit`, and runs Flathub's linter on
   them and on the last build. Copy each folder into its repository: a
   commit to `flathub/com._2ksbox._2ksbox` (and the add-on's when it
   changed), which Flathub builds and publishes. The first time, a pull
   request to `flathub/flathub` on a branch from its `new-pr`. The
   `windows-drivers` release assets a manifest names must stay
   published: every release's build downloads them.
7. **When the listings are live**, put the store links in the manual's
   `install.mdx` (it says neither listing is up yet) and in `README.md`,
   and update `docs/00-status.md`.
