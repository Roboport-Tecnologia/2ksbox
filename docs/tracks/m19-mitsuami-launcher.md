# Track M19: the launcher on mitsuami

Opened 2026-09-27 (user: "start the new mitsuami launcher"). ADR-023: a
front end on mitsuami, the user's own toolkit (platform widgets: AppKit,
WinUI 3, GTK 4, Kirigami). It ran beside the Qt launcher until it had
every window, and since 2026-10-02 (step 7) it is the only launcher:
every package ships it as `2ksbox`, and `launcher-qt/` is deleted
(user: "remove the other launchers code completely. only mitsuami
launcher will be used now"). Read `docs/00-status.md` first
for the track rules, doc 07 for what the launcher does, and M6's track
doc for the rules on working on the launcher (scratch libraries).

## Scope and files

`launcher-mitsuami/` (its own cargo workspace, so the root build never
needs GTK). The core stays M6's and ADR-014's: a sentence or a rule a
window needs goes into `launcher-core`, never here. The packagers are
M6's too; each stages this launcher as `2ksbox` and opens its window
with `LAUNCHER_SHOT`.

## Building

```sh
scripts/build.sh mitsuami                        # release; GTK 4 (4.10+) on Linux
cd launcher-mitsuami && cargo build              # a debug build
cargo build --no-default-features --features kde # Kirigami
```

mitsuami comes from crates.io, its release pinned exact
(`version = "=2.5.4"` in `Cargo.toml`; ADR-023's 2026-10-16
amendment, before that a git `rev`). To work on both
repositories at once, override it in an uncommitted
`launcher-mitsuami/.cargo/config.toml`:

```toml
[patch.crates-io]
mitsuami = { path = "/path/to/mitsuami/crates/mitsuami" }
```

and bump the version to the published mitsuami release before
committing here (the launcher and the player together). A dependency
change, a new mitsuami version included, means regenerating
`packaging/flatpak/cargo-sources.json`
with `scripts/gen-flatpak-cargo-sources.sh` (it runs on macOS too).
The pin is mitsuami 2.7.0 from crates.io since 2026-12-27 (below; 2.6.0 from 2026-12-20, 2.5.4 from 2026-12-10, 2.5.3 from 2026-12-07, 2.5.2 from 2026-12-05, 2.5.1 from 2026-11-24, 2.5.0 from 2026-11-20, 1.3.6 from 2026-10-20): 1.0.0 (`0e21f20`, pinned
2026-10-04, 53 commits past `48e4801`: 1.0.0 and three security and
performance passes) plus three, of which one is code: an AppKit surface
that grabs the keyboard turns the system's shortcuts off for the grab
(`CGSSetGlobalHotKeyOperatingMode`), so Control-arrows, Command-Space and
Command-Tab reach the guest; and `e8ac083` (2026-10-08) hides a WinUI
window's surfaces while an alert is up on it, which XAML drew under the
player's picture (the close question: a darkened window, the dialog
hidden, nothing to answer); then 1.1.0 (a version bump and the macOS
disk images) and `c885ca8`, `winui::set_menu_bar_place`, which the
player uses to put its menus in the title bar, and `a2a8f36`, which
gives a tall WinUI title bar its 48 epx before the window is sized (the
player reopened 16 epx short, a scale smaller), then `1fc1b37` and
`89926f0`: a WinUI window opens where Windows puts it, moved back inside
the work area if it would run past it, or centred with
`winui::set_window_placement(WindowPlacement::Centred)`, which the player
uses; and `2c5a9ce`, `winui::set_full_screen_menu_bar`, a menu bar in
the title bar dropping over the content at the top edge in full screen,
which the player uses too, and `04b6ac2`, a WinUI surface kept above
XAML's title bar input window, which a pointer lock raised over the top
of the picture in full screen, and `9621205`, a WinUI menu bar built
again after a menu closes, as XAML's menus widened from their second
opening and left a checked item's shortcut out of line, and `c40691b`,
a WinUI window's menus closed by a click on a surface or a pointer
lock, which the surface's window kept from XAML's light dismiss, then
`466413f`, an AppKit window drawing its own background (the host painted
`windowBackgroundColor` over it for offscreen captures, which on macOS 26
matched neither the title bar nor Finder's content side; now only while
captured), and `28d93aa`, a scroll view at the top of an AppKit sidebar
window running up under the title bar and toolbar, as AppKit's split
views do, and `252c7f0` with `6602f81`, the same for lists and tables, and
`f15e59f`, sidebar items with a subtitle, a context menu and activation
(`children_with` for items that come and go), for the machine sidebar,
and `18f83ac`, an icon-only button in an AppKit toolbar group as its
image alone (its segment took the title too, cut to the icon's width),
and `222865c`, GTK's primary menu at the end of a sidebar's header bar
(GNOME's place for it beside a sidebar) and a GTK window that follows a
change to its sidebar's width, with `0ad1aa0`, a GTK capture that waits
for that resize (Broadway draws it frames later), and `f080d19`, a
window with a toolbar and no sidebar full size on AppKit too, so a table
at its top runs under the bar (the snapshots window), and `46ee64e`,
`MenuBarPlace::InTitleBarStart`, a WinUI menu bar in the title bar
before the title (the `TitleBar`'s `LeftHeader`), which the player uses.
Both crates built with no change. Then `4dce09e` (2026-10-11), with
`1c4b6ad` and `295b8e2` (a capture leaves out the scroll edge effect,
which blanked one under the bar): `Container::header`, a window's header
in the AppKit title bar (a bottom titlebar accessory, the scroll view
under it running up under it), with `Container::header_edge`, its soft
or hard edge (macOS 26.1), for the disc shelf and About. The player's pin
moved with it, since the Flatpak vendors one mitsuami for both.
Then `457be7f` (2026-10-11), for the player: a GTK cursor image at
another scale goes to GDK whole through `gdk_cursor_new_from_callback`
(GTK 4.16, looked up at run time) instead of resampled to points, which
blurred the guest's cursor on a 2x screen and drew a 3x one unevenly. It
brings `DocumentTabs` (AppKit's in the title bar), which neither crate
uses. Both crates built with no change. Then `a08b7c8` (2026-10-12),
for the player: `Cursor::System`, a platform cursor by meaning (text,
busy, link, resize…), which shows Windows 98's standard cursors as the
host's own; with it two AppKit tab fixes. Both crates built with no
change. Then `f464309` (2026-10-16), for the player: a WinUI window's
size applied again after a menu closes only when the menu bar's height
changed (each click on a menu shrank a resized player back to the
picture), past mitsuami 1.2's text input on surfaces, which the player's
takes none of. Then `fad2cb5` (2026-10-16): WinUI windows on Mica (Mica
Alt with tabs in the title bar), as Windows 11's own apps; captures stay
on Mica's solid colour, so `LAUNCHER_SHOT` looks as before. Both crates
built with no change. Then `73361cb` and `1217508` (2026-10-16): a GTK
GPU surface sized by the fractional scale on Wayland, and the fractional
monitor scale in the platform metrics (doc 03). Then, the same day, the
crates.io release 1.3.1 (`67c22cc`, those two and a version bump), the
first pin that is not a git `rev`. Both crates built with no change.
Then 1.3.3 (2026-10-18, with 1.3.2): a WinUI GPU surface gives Tab its
scan code, and an AppKit panel that opens folders has New Folder
(`canCreateDirectories`), which "Choose Machines Folder…" needed to make
the folder it asks for. Both crates built with no change.
Then 1.3.4 (2026-10-18, `a01be2a`): GTK reports a window size the app
sets before the window is shown (it opened at the size with the content
laid out at the old one), and a sidebar added or removed keeps a size an
app's resize is taking the content to. The launcher's empty library
needed both (below). Then 1.3.5 (2026-10-18, `77a7784`): on AppKit an
alert or file panel asked for on a window not yet shown waits for the
window to be shown. The machines folder question, asked as the launcher
starts, had ordered the window in at the screen's bottom-left corner,
which it went back to once answered (user report from TestFlight).
Then 1.3.6 (2026-10-20, `4b13971`): WinUI's late `GotFocus` reports
what has focus then (`da71060`, the disc shelf's rename field below),
and on AppKit Escape closes a dialog when nothing has focus or a
field's `on_key` takes it (`13c1767`). The Flatpak's sources were
regenerated with it, which also brought in the player's `notify`
(track M22).
Then 2.5.0 (2026-11-20, user: "do all the direct replacements"), with
the player (M22). What it let us stop doing by hand:
- the player's window frame (2.5's `Window::frame`, `maximized`,
  `Placement::Centred`; track M22), and then the machines window's
  (2026-11-26, user: "it saves the player position, but the launcher it
  doesn't"): `main_window` opens it through `App::open` as a `Window`
  with both signals, and `launcher_core::window_state::Keeper` writes
  `launcher-window.toml` in the data directory as the player's keeper
  writes its machine's `window.toml`. A headless shot neither reads nor
  writes it, and on macOS and GTK a window opened at its remembered
  frame skips the empty library's widening (`OPENED_REMEMBERED`), which
  that frame already has;
- the Windows message box in `launcher_core::fatal`: the front end hands
  `fatal::install` mitsuami's `fatal_error` (2.2), DPI aware and with
  current controls; Unix still shows none, since a toolkit dialog there
  runs a nested loop inside the launcher that just panicked;
- the delete questions' Delete (shader profiles, snapshots) and the
  player's Close are `Alert::destructive_button` (2.0), red in AppKit;
- the machine form's field errors: `Form::field_error` names the field
  a failed save is about (name, MT-32 ROMs, extra QEMU arguments, disk
  path), which shows itself invalid the platform's way (2.0's `error` on
  a text input, `PathField`'s `error`), beside the form's error line,
  which stays because the field may be on another page;
- a sandboxed file dialog AppKit won't show is a cancel, not a panic
  (2.0).
On Windows, 2.5.0 reported a new window's creation rect as its frame
(so the player, maximized, kept the cascade's); mitsuami `4183ec2`
fixes it, released in 2.5.1, the pin from 2026-11-24.
2.5.2 (the pin since 2026-12-05) changes only GTK's `GpuSurface`: on
Wayland the subsurface is placed in the frame clock's `layout`, before
the paint commits the window surface, as well as after it. Placed only
after, a move waited for a later commit, so a frame that damaged
nothing left the surface where the widget had been (M22's tiled-window
offset, `tracks/m22-mitsuami-player.md` step 2; fixed, user).
2.7.0 (the pin since 2026-12-27) brings, of what we use: on macOS a
`Group` (the machine's details, the disc shelf) is a filled card under a
heading, as System Settings has, and a window that isn't resizable takes
its content's height; on Windows the right Shift reaches the player's
grabbed surface with its own `KeyCode` (it came as `Unidentified`), and a
WinUI sidebar shows its titles in a window that starts narrow; on
Kirigami, versions down to 6.13 work. It also takes the Win32 controls by
itself for an unpackaged start before Windows 11 24H2. What we had for
the two went with it (user): the padding inside the groups, whose inset
is the platform's on all of them, and `toolkit.rs`'s own test for 24H2.
2.6.0 (the pin from 2026-12-20) adds a Win32 backend (the classic
controls, no Windows App Runtime needed) and chooses toolkits as the
app starts. The launcher and the player turn on its `win32-fallback`
feature by default (their own `win32-fallback`, which does nothing
off Windows): WinUI 3 where the Windows App Runtime can be had, Win32
where it can't, `MITSUAMI_BACKEND=winui` or `=win32` to pick one.
mitsuami only asks whether the runtime is installed, so a PC where it is
and crashes needs ours, `launcher-core/src/toolkit.rs` (2026-12-26).
Issue #13, unpackaged on Windows 11 22H2: fail-fast `0xC0000409` right
after `[start] the event loop`, in `Microsoft.InputStateManager.dll`
2.7.2 at `0xf214`, which its symbols name as `OnMITRegistered` failing
to activate `DispatcherQueueController` on the runtime's input thread.
Microsoft's bootstrapper uses Windows' own dynamic dependency calls,
which mitsuami always uses, only where `TryCreatePackageDependency2`
exists (24H2); that they are the cause is inferred, not reproduced. So
an unpackaged start without that export goes straight to Win32 (user:
no bootstrapper in mitsuami for Windows that old), by mitsuami's own
test since 2.7.0. For any other crash `toolkit.rs` marks each start in
`winui-start` in the data directory and clears it once the window has
been up for 3 s; a start that finds the mark takes Win32 until the next
version. The player inherits the launcher's choice, and only reads the
mark when started without it. `launcher.log` names the toolkit. A
launcher killed in its first 3 s reads as a crash too:
`MITSUAMI_BACKEND=winui` once clears it. Run on the PC (2026-12-26, a
Windows that has the export): the launcher killed 1.2 s after its start
came back on Win32 and stayed there until `MITSUAMI_BACKEND=winui`; a
window closed at 1.5 s, two launchers at once and an older version's mark
all kept WinUI; the player followed the mark. The path before 24H2 ran in
a throwaway build that asked for an export no Windows has, launcher and
player. Not run: Windows 11 22H2 itself (issue #13's reporter). Found
on the way and fixed before the release (user, 2026-12-20): a Win32
list jumped back to its first row when clicked (the click's empty
selection reached the launcher, which chose the first machine),
Seamless Mouse crashed the player (a re-entrant borrow in the cursor
code), and the machine rows' context menus never opened.
2.5.4 (from 2026-12-10) changes only WinUI's check boxes: one
with no label is just the box, where the template's `MinWidth` of 120
had left a wide gap before each shader parameter's name and slider in
the shader editor, on Windows only (user).
2.5.3 (from 2026-12-07) changes only WinUI's dialogs: a
`Modality::Window` dialog now really disables its owner (the
presenter's `IsModal` is set once the dialog is shown, where before it
read back true but left the window behind usable), and a window that
was just activated no longer takes the activation back from a dialog
that opened in the meantime.
Not taken: 2.0's `Tree` for the snapshots, because it has no columns
and the snapshots are a `Table` with Taken and VM state (user,
2026-10-01). Clone's and the shader editor's errors are I/O failures
about no field, so they stay lines.

Windows builds natively with MSVC (WinUI 3) and needs the Windows App
Runtime 2.4+, so the launcher is built only on a PC:
`scripts/build-windows.sh mitsuami` in MSYS2's MINGW64 shell. The
root `rust-toolchain.toml` says `stable`, which on a PC whose rustup
host is `x86_64-pc-windows-gnu` (the MSYS2 setup, `docs/build-windows.md`)
is the GNU toolchain, so the script names the MSVC one (Visual Studio's
C++ tools must be installed; no developer prompt needed). It drops
MSYS2's `/usr/bin` from `PATH` for that cargo run, because coreutils'
`link` would be found before Microsoft's `link.exe` ("link: extra
operand"), and links with `+crt-static`, so the binary needs no C
runtime beside it.

To play from it, start it with `scripts/win-run.sh launcher` in MSYS2's
MINGW64 shell (a release build). The launcher finds the mitsuami player
itself once `build-windows.sh mitsuami` has built it (M22); the script
points it at the winit player only when that one is missing, and puts the
embed DLL, `qemu-img` and the executor on its path (its header has the
list).

On Windows the toolbar sits in the title bar beside the caption buttons,
as in Windows 11's own apps (user, 2026-10-01): `main` calls mitsuami's
`winui::set_toolbar_place(ToolbarPlace::InTitleBar(ToolbarAlign::End))`,
a WinUI-only choice (`Start` and `Center` are the others), before the app
runs. Since 2026-10-11 it holds only the first-run download's bar: the
user disliked its buttons, so Windows has macOS's and GTK's menus (File,
Machine, Help; `command_menus`, `about::app_menu`) as a menu bar in the
title bar before the title
(`set_menu_bar_place(MenuBarPlace::InTitleBarStart)`, as the player's),
which carries the commands' keys. Kirigami has the same menus since
2026-10-11 (user), as the submenus of the global drawer's menu, whose
button Kirigami puts at the toolbar's start, and keeps New, Shelf and
Shaders as buttons at its end; the "?" and "i" buttons went, and the
drawer's actions carry the keys the window used to take itself. The machine window starts 50 wider and taller there (820 × 610,
user), and on GTK too (user, 2026-10-01); 770 × 560 on KDE. On macOS the
machines are the window's sidebar since 2026-10-08 (user: the system's
sidebar glass, not the list's solid colour): `MachineList` is a
`Sidebar` there, each machine's name, its family and state as the
subtitle, the list's right-click menu and a double-click to start, and
the details' scroll view, at the content's top, runs under the toolbar.
The sidebar is 250 wide (a minimum set on the split view item through
`Sidebar::native`, from AppKit's 140, user) and the details 540, so the
window is about 790 (user). Elsewhere the list stays. With the sidebar
the macOS window felt wrong (user, 2026-10-08), so there the toolbar is
Start (titled) and then Settings, Discs, Snapshots and Clone as one
capsule of icons named by their tooltips, all on the chosen machine; the
details lose their Start and More; New Machine, Disc Shelf and Shader
Profiles are the File menu's (the Window menu has none of ours now).
Checked on the Air by the user. GTK has the same since 2026-10-08
(user): the sidebar (libadwaita's split view), 250 wide (the split
view's `min-sidebar-width`, set when the list is mapped, which mitsuami
grows the window by) with roomier rows than GNOME's (a 32 px icon, the
name bold and a size up, more padding; CSS on the list), the same
toolbar, and New, Shelf, Shaders and About in the primary menu, which
mitsuami puts at the end of the sidebar's header bar; the content is
620 × 610 (user), and narrower than half that the split view collapses
into its two pages (user; a breakpoint on the window's breakpoint bin,
through the `adw` crate, the libadwaita mitsuami's GTK backend already
links, before libadwaita's own 400sp). The breakpoint is never below what
the split view needs, the sidebar and the details' minimum (602 px, the
header bar's buttons), measured again as the window is resized: below
that libadwaita warns "exceeds AdwBreakpointBin width" until it
collapses (user). `cfg(sidebar)` (`build.rs`) is macOS or GTK. Windows and
Kirigami keep the list, New, Shelf, Shaders, the "i" and the details'
buttons. On KDE the About window's project names sit at the start of
their column (user): Breeze gives a button an 80 px minimum and centres
its label, and draws the label itself, so `about::hug` measures the name
in the button's font (a `TextMetrics` in an invisible item: it has no
parent of its own) and makes the button that wide
plus a grid unit. On Windows its details are a shade apart from the
list beside them (user), a tweak on the details' `ScrollView`: since
mitsuami put windows on Mica (2026-10-16) Fluent's translucent
`LayerFillColorDefaultBrush` over it, as Settings' content area, which
keeps Mica's tint (the opaque `SolidBackgroundFillColorSecondaryBrush`
before it hid Mica there), and the machine form's
sidebar is half WinUI's default width (160, user), open from an 800-wide
window rather than 1008, by a tweak in `Sections`. `LAUNCHER_SHOT` doesn't show the title bar; `PrintWindow`
with `PW_RENDERFULLCONTENT` on the window's handle does, even behind
other windows.

Two more found on Windows the same day, each fixed where it belongs:
`PathField`'s input needs `min_width=0` (WinUI's text box asks for its
whole text, so a long path pushed Browse… out of the window), and the
shelf's rows no longer stat a disc image to tell it from a folder
(`disc_library::is_folder`: its extension says so). A stat on an idle
network share blocks for seconds, so the shelf was slow to appear.

## Test loop

The scratch variables of M6's track doc ("Rules for working on the
launcher"), then a shot on a private Broadway display, so nothing opens
on the desktop:

```sh
gtk4-broadwayd :7 &
LAUNCHER_LIBRARY_DIR=/tmp/lib LAUNCHER_DISC_LIBRARY=/tmp/discs.toml \
LAUNCHER_SHADER_PROFILES_DIR=/tmp/profiles \
GDK_BACKEND=broadway BROADWAY_DISPLAY=:7 GTK_USE_PORTAL=0 \
LAUNCHER_SHOT=/tmp/main.png ./target/debug/launcher-mitsuami
```

`LAUNCHER_SHOT_TREE=1` also prints every node's kind and frame, which is
how a layout that comes out wrong is found. One such: **a container that
must fit its window needs `min_height=0`** (on the window's column and on
any row between it and a scroll view), because a flex item is at least as
tall as its content, as in CSS. Without it the form's long System page
pushed Cancel and Create out of the window instead of scrolling.

`LAUNCHER_SHOT` captures the window's content (not its title, toolbar
or sidebar) after `LAUNCHER_SHOT_DELAY_MS` (800) and exits. To see a
whole window, sidebar and all, keep it open instead (no `LAUNCHER_SHOT`)
and photograph the screen it is on:

- GTK: Broadway serves its screen as a web page, `http://127.0.0.1:8080`
  plus the display number (`:18` is port 8098); open it in a browser and
  take a screenshot.
- KDE: Qt's VNC platform, `QT_QPA_PLATFORM=vnc:port=5917:size=1200x800`,
  then `tools/rfb-shot.py 5917 <out.png>`.

`LAUNCHER_SCREEN` picks the window and what it opens on:

| `LAUNCHER_SCREEN` | Shows |
|---|---|
| (unset) | the machine window |
| `select:<machine.toml>` | the machine window with that machine chosen, as a click on its row |
| `wizard[:<family>[:<page>[:open]]]` | a fresh form, on `win98` / `xp` / `win7` / `dos` / `other` / `win11` and a page by its sidebar index; `:open` opens the optimizations list |
| `edit:<machine.toml>[:<page>]` | the form on a machine, as Settings opens it |
| `clone:<machine.toml>[:same]` | the clone dialog on a machine, or sharing its disk |
| `clonego:<machine.toml>` | presses Clone, and shows the machine window once the copy has landed (writes into the library) |
| `snapshots:<machine.toml>` | the snapshot tree |
| `takesnapshot:<machine.toml>` | the snapshot tree with Take snapshot's name sheet open |
| `shelf[:<disc>]` | the shared shelf, with a disc added as the Add menu would (writes the shelf) |
| `discs:<machine.toml>[:insert=<disc>]` | the shelf for a machine, with a disc's ▶ pressed (writes the bundle) |
| `profiles` | the shader profile list |
| `about` | About 2ksbox, with the credits |
| `licenses` | the Licences window, on 2ksbox's own licence |
| `saveprofile:<preset>` | a new profile "Probe profile" on a preset, saved through the core, and the list; prints `saveprofile: saved …` (writes into the profile directory) |
| `editor:<preset>[;<image>[;<param>=<value>]]` | the editor on a preset and a picture, the preview rendered, with one parameter overridden as its box and slider would, or `scale=<n>` the preview's scale slider at `n` (`LAUNCHER_SHOT_DELAY_MS=2500`: the first render makes a device) |
| `firstrun[:<answers>]` | the first-run offer with scripted answers (`yes`, `no`, `retry`, `cancel`, `ok`, comma-separated) in place of the platform's alerts: each prints `firstrun <Step>: <headline> \| <detail> [<buttons>]`, and a run ends with `firstrun settled: open=…`. With `LAUNCHER_SHADERS_DIR` on an empty folder it asks; `/proc/nowhere/shaders` makes the download fail at once, with no network |
| `play:<machine.toml>` | starts the machine as Start does; a player that ends badly prints the notification's words, `stopped: <title> \| <text>`, once the poll reaps it (give it `LAUNCHER_SHOT_DELAY_MS`), and posts nothing, only prints (M19, 2026-11-20) |
| `invalid[:<family>]` | a fresh form saved with no name: prints `invalid: name field error Some(…)`, and photographs the form open on General with its Name field marked invalid (`Form::field_error`, mitsuami's `error`; M19, 2026-11-20) |
| `create:<family>:<name>` | fills a fresh form on an existing disk (`/dev/null`), submits it, prints `create: saved …`, and shows the machine window with the new row; writes into the library, so point `LAUNCHER_LIBRARY_DIR` at a scratch one |

The machine window starts 820 × 610 on Windows and GTK, 770 × 560 on
macOS and KDE (user, 2026-10-01; 1060, 920 and 820 wide before). The debug verbs are
`launcher_core::cli`'s, as in every front end.

## Steps

1. **The machine window (done 2026-09-27).** The library as a platform
   list keyed by bundle directory (name, family, shader, Running / Play),
   the status line in the window's toolbar with its tooltip, the empty
   state, the 500 ms reap. Written with `view!`, `#[component]` and a
   `Store` (user: the easy macros). The buttons for windows not ported
   yet are there, disabled.
   **Reworked 2026-10-01 (user: "more like UTM / VirtualBox"):** a
   platform list of machines down the leading side (an icon, the name,
   and the core's `subtitle`, "Windows XP · Stopped"), selection by bundle
   directory with the first machine chosen until one is, and beside it a
   details pane: the name, with Start (the window's default button) and
   a More menu button (Settings, Discs, Snapshots, Clone) at its right on
   the same row since 2026-10-01 (user), and the core's `details` (a
   file's row is its name, the hard disk's its name and two folders,
   `.../machines/winxp/disk.qcow2`, its whole path the tooltip, user
   2026-10-01; one line, cut in the middle if it must be), one
   `Group` per page of
   the form (its rows padded inside the box past the platform's inset,
   user 2026-10-01: they were cramped), rebuilt per group by a keyed `For`. Activating a row starts
   its machine; a right click on it offers Start and the More menu's
   items (`machine_actions`, shared by both; user, 2026-10-01; clicked
   through on Broadway, Discs opened on the row's machine). The toolbar keeps New, Shelf, Shaders (named so since
   2026-10-01, user; an empty library's button stays New machine),
   with platform icons. On macOS only, Shelf and Shaders are one item,
   a `Row`, so on macOS 26 they share one glass capsule (mitsuami's
   segmented group; titled buttons each get their own otherwise);
   elsewhere they are two items, spaced as the platform spaces its
   toolbar's, since the other backends draw a `Row` as buttons touching
   (user, 2026-10-01). Then the first-run
   download's progress bar ahead of them while it runs, with no capsule
   (user, 2026-10-01). The status line is gone (user: "we won't have
   status text"; it said only that a machine started, or that a clone
   landed, which the list shows): a start that fails is the platform's alert
   since 2026-10-01 (user), the core's `Machines::start_failed` headline
   over its error (checked on Broadway with `LAUNCHER_PLAYER_BIN` on a
   missing file; an alert's text can't be selected, mitsuami has no
   option for it); an empty library
   is a title, its folder and New machine, with no sidebar. On macOS and
   GTK the window's size is the details' and the sidebar adds its own,
   so an empty library opens the sidebar's width wider (it opened only
   as wide as the details; user, 2026-10-18, who wants no empty
   sidebar) and gives that width back to the sidebar when the first
   machine comes; the last one gone, the window keeps its width.
   Checked on Broadway: 870 wide empty, and still 870 with the first
   machine (a create probe delayed by hand). These buttons have no "…"
   (user): toolbar and action buttons go without it on every platform
   today, as UTM's and VirtualBox's do. `Sidebar` was not used: its
   items are fixed when it is built and have no second line. Checked
   headless on GTK and KDE with three machines (`select:` on the XP one
   shows its Direct3D row; DOS has none). On KDE Breeze's scroll bar is
   drawn over the details' right edge, as mitsuami leaves it no room.
2. **The machine form (done 2026-09-27).** `src/wizard.rs`: one
   `Signal<Form>` in a `Wizard` store; every control reads it and every
   edit is `Form`'s own method, so what a field does to the ones under it
   stays the core's. An application-modal `Window` opened by New machine
   and Edit…, the window's `Sidebar` for the pages (since 2026-10-01,
   user; a platform list before), each with the platform's icon (the
   window's 650 × 440 is its content's, the sidebar added to it;
   560 × 330 on macOS since 2026-10-01, user: shorter and narrower; on KDE the
   column is narrowed to 10 grid units through `Sidebar::native`, from
   Kirigami's 20), one page per section, the
   core's lists, notes and warnings, the platform file dialog for the
   four path fields (the MT-32 ROMs pick a folder), `browse::picked` and
   `remember` on what it returns. Reopening the same machine returns to
   its page. The page's scroll view is the content's top edge, its
   padding inside it (2026-10-08, user: the title bar wants the glass),
   so on macOS 26 it runs under the title bar and what scrolls blurs
   through it, as mitsuami `28d93aa` does only for a scroll view at the
   top; checked by the user on the Air. Since then the headless shot
   (`LAUNCHER_SHOT`) of a page draws blank but for the buttons:
   mitsuami's offscreen capture misses a scroll view running above the
   host. Checked headless: every page, a DOS machine created (the
   core's DOS defaults in its `machine.toml`) and one opened for editing.
   Not yet driven by hand on a desktop. What mitsuami lacks for it:
   - Text colour: done in step 6 (mitsuami 0e474a9, `Color::Warning`).
   - A dialog's start folder: done in step 6 (mitsuami 6beec2e).
   - The optimizations disclosure closes when the page changes (each page
     is rebuilt by its `Show`); the Qt window kept it open.
3. **Clone, snapshots and the disc shelf (done 2026-09-27).** `clone.rs`,
   `snaps.rs`, `discs.rs`, each a store over its core model. Clone is a
   dialog 480 wide (560 until 2026-10-01, user) whose height follows its content (`FollowHeight`, as the Qt
   one's was bound to it: the warning and the progress bar grow it) that
   polls the copy's thread and puts the new row in the list. Snapshots is the tree, rows keyed by snapshot id (qcow2
   reuses an id once its snapshot is deleted, so a row reads its fields
   by key), Restore asking once, a poll while a live job runs. Since
   2026-10-01 (user) the tree is a `Table` (name indented under its
   parent with the "current" mark, taken, VM state, Restore and a trash
   button, tooltip "Delete") and Take snapshot is on the window's
   toolbar: it opens a sheet (`Modality::Window`) asking for the name,
   empty at each opening, Take snapshot its default button. Restore and
   Delete ask in the platform's alert, Cancel the default (the questions
   are the core's `Snapshots::restore_question` / `delete_question`), so
   the actions column is only as wide as Restore and the trash button,
   plus a margin after the trash button (user, 2026-10-01), and padded
   above and below so a row is 32 pt and its buttons don't fill it (user,
   2026-10-01: "too cramped"; the shader list's actions too);
   the Qt window asked on Restore's button and deleted without
   asking. Checked by clicks through Broadway's page on a scratch tree: a
   snapshot taken from the sheet landed under the current one, Cancel
   took none; in each alert Cancel changed nothing, Restore moved the
   current snapshot, Delete removed the row. Since 2026-10-08 (user) the
   table is the window's top edge to edge (`ListStyle::Plain`, no inset),
   the running note, status and error in an inset footer under it, on
   every platform; on macOS it scrolls under the glass title bar and
   toolbar as Finder's does (mitsuami `f080d19`, a toolbar window's
   content full size). The shelf's
   rows are keyed by path (it is kept in label order).
   **The shelf redone 2026-10-01 (user's design):** opened on a machine
   it has the drive as a card on top, with no heading (user: it is
   plain what it is) (the disc's kind icon, its label, the
   core's detail line, Eject, with room after it since 2026-10-01, user; or "Tray empty"), then "Library" with the
   core's count and an Add menu button (Disc image…, Folder as disc…,
   Guest tools ISO, checked once it is on the shelf), then the rows, and
   under them a `Group` of its own that takes dropped images and folders.
   The rows are a plain column in a `ScrollView`, not a `List`, so they
   sit on the window's background with no frame (user); the scroll view
   runs to the window's edges with the side padding inside it, so the
   scroll bar stays clear of the buttons (user). A row is its
   kind's icon, the label, which a double click turns into the field
   (mitsuami's `on_double_click`; user 2026-10-01, as Finder renames),
   with off macOS a pencil floating past its end too (absolute,
   taking no room; shown only while the row is hovered, mitsuami
   637772f's `on_hover`, with the row's context menu, Rename, Insert,
   Remove from shelf, as the keyboard's way in; clicked through on
   Broadway) that turns it into a field, focused with the label selected
   (written on Enter or focus leaving; Escape drops the edit, taken by
   a container's `on_key` round the field ahead of the dialog's
   Escape-closes, so only a second Escape closes the window, user
   2026-10-19). On Windows the field opened from the pencil or the
   menu's Rename closed at once (user 2026-10-19, 20): XAML's late
   `GotFocus` for a move it made itself (the clicked pencil going away,
   the menu giving focus back as it closed) read as the new field's
   blur, which wrote the label. Fixed in mitsuami (`da71060`, in
   1.3.6: its late `GotFocus` reports what has focus then), pinned here
   2026-10-20; the rename works on Windows with it (the user on the PC,
   same day). Checked against that checkout with real clicks
   through UI Automation, three runs each way. After the label come the
   core's "Disc image · ~/path" line, ▶ (Insert) or "In drive", and the
   trash button. The rules are doc 07's "One drive": Insert sets the boot
   disc, and on a running machine swaps the disc now too; the card polls
   the running drive every 2 s and only touches the window when it
   changed (`probe_live` / `live_changed`). The typed-path field is gone.
   Since 2026-10-11 (user: the same design, the fixed header glass) the
   card and the Library row are the window's header (mitsuami 4dce09e's
   `Container::header`): on macOS it goes in the title bar, in its glass,
   and the rows scroll up under it, blurred, the glass's hard edge
   (`header_edge=HeaderEdge::Hard`, user: not the soft fade) in place of
   the separator above them; the other platforms keep it at the top as
   it was, separator included. About's icon, name and thanks are its
   header the same way.
   Checked headless on Broadway: the card with a disc and empty, five
   rows of the three kinds. Not driven: the pencil, a drop, the menu.
   Checked headless on a scratch machine with a real qcow2: a clone copied
   byte for byte, a three-snapshot tree built with `--snapshots` shown
   with its branch, discs added and one set to boot with. Not driven: a
   running machine's Insert / Eject and live snapshots, and typing a
   label. What mitsuami lacks for these:
   - A text input's focus leaving: done in step 6 (`@blur`).
   - An elide mode: done in step 6 (mitsuami 4cdac37, `Truncation`).
4. **Shader profiles and the editor with the live preview (done
   2026-09-27).** `shaders.rs`: the profile list (a `Table` since
   2026-10-01, user: name, preset, a `Switch` for the default, Edit, and
   a trash button, tooltip "Delete", that asks first in the platform's
   alert, Cancel the default (the question is the core's
   `shader_library::delete_question`); a row opens in the editor when
   activated; checked by clicks through Broadway's page: the switch moved
   the default, Cancel kept the file, Delete removed it; New and a clear
   icon, tooltip "No default", in the window's toolbar (user); the
   preset collection's download
   row; since 2026-10-09, user, the table is the window's top edge to
   edge, `ListStyle::Plain`, scrolling under the macOS glass bar as the
   snapshots table does, and the download row an inset footer under it
   only while the presets aren't ready) and the editor
   (name, preset, the parameters as box + slider + description, the
   preview image). The preview is the core's render path
   (`launcher_core::preview`) and its frame goes into an `Image` as
   pixels, with no BMP on disk as Qt had. Checked headless: the CRT
   Aperture preset over an XP screenshot, the same with BRIGHTNESS
   overridden to 0.3 (the preview renders again, darker), and a profile
   saved and listed. Not driven: dragging a slider, the download, an
   animated preset. Two things learned:
   - **The preview follows its area's size** (`use_size` on a
     `node_ref`, since step 6; a 30 ms tick before). One effect renders
     when the size changes or the inputs are stale; an animated preset
     sleeps one frame interval and marks the preview stale, so a still
     one runs no timer. That wake-up is spawned with `Ui::spawn_local`:
     the free `spawn_local` belongs to the effect's scope, which each
     run disposes, so the effect's own `stale = false` cancelled it and
     the animation stopped after one frame. The effect also reads
     `stale` before any `||`, or it stops following it.
   - **A picture bigger than the area is cut, never scaled down.** The
     core renders it at scale 1, larger than the area, and the caller
     shows its centre (the player crops the same way; the Qt window
     clipped its rectangle). mitsuami has no clip, so `render` crops the
     frame's pixels to the area before they become the `Image`, which
     never pushes the layout. Checked headless: a 1600x900 picture shows
     its centre filling the preview on KDE. CRT Aperture on a 440-line
     picture at exactly 1x is black in the core too (`--preview-shader`):
     its `floor(OutputSize.y * SourceSize.w)` is 0 there, a float that
     falls just short of 1.0; the preset's, not ours.
   - **The preview's wgpu device must not be dropped at exit.** The
     reactive runtime is torn down with the main thread's thread-locals,
     and wgpu's queue, dropped then, touched a wgpu thread-local already
     gone: the process aborted after a shot was written. The device is
     dropped when the editor closes and held in a `ManuallyDrop`, so one
     still alive at exit is never dropped.
5. **First run (done 2026-09-27).** `firstrun.rs`: on a start with no
   preset collection and no `first-run.txt`, the core's question in the
   platform's alert (Yes / No); a yes shows the download in the machine
   window's toolbar (since 2026-10-01 only a small indeterminate progress
   bar, user; the core's headline is its label), then the outcome in
   another alert (OK, or Retry / Cancel on a failure); a collection that
   landed refreshes the profile manager and the Shader column. Every
   other headless screen runs without it. Checked headless with scripted
   answers, the Qt check's sequence then: declining writes the marker, the
   next start asks nothing, a yes onto a download that can't succeed
   comes back as Retry / Cancel with the core's failure line. Not seen:
   the real alerts on a desktop. A download that runs was seen on
   Broadway on 2026-10-01 (the bar, ~3 s for the collection). The core's `firstrun::TITLE` has no place: a platform alert
   has a headline and a message, not a window title.
   - **Fixed after a report from the user: the KDE build never offered.**
     The offer asked while the machine window was still being built.
     Kirigami's alert lives in a window's overlay, and with no window it
     answers its last button at once, here "No", which the core recorded
     as the user's answer (GTK's alert needs no window, so GTK asked).
     The offer now waits on a 1 ms timer, which resumes only after a
     tick has committed the window, and names that window as the alert's
     parent. Checked on Qt's offscreen platform: the question shows over
     the window and no marker is written. A mitsuami issue too: an alert
     with no window to go in should wait for one, not answer.
6. **What Qt does that mitsuami has no call for yet**. The app ID, name
   and icon came with mitsuami cf35de4 (`App::id`, `name`, `icon` in
   `main.rs`: `paths::APP_ID` and the 256 px PNG `launcher-qt` used);
   under Sway the window's `app_id` is `com._2ksbox.Launcher`. GTK shows
   only the theme's icon by that name, so a run from the build has none,
   as with Qt on Wayland. mitsuami 0e474a9 (2026-10-01) gave `Text` a
   colour, the platform's own where Qt fixed one: warnings are
   `Color::Warning` (amber on GTK, Breeze's orange on KDE), every error
   line `Color::Error` (they were the Callout style), the preview's
   placeholder `SecondaryLabel`, and since 2026-10-01 every note under a
   form control `SecondaryLabel` too (user), each at its note's size as
   Qt did
   (checked headless on `clone:<machine>:same`, which shows both). A disc label is now also written when its field loses
   focus (`@blur`, as Qt's `editingFinished` did; not driven headless).
   mitsuami 4cdac37 closed the last two: `Truncation::Start` cuts a
   disc's folder and a profile's preset path at their start, as Qt's
   `ElideLeft` (checked headless on GTK and KDE with a long folder), and
   the shader preview follows its area through `use_size` (step 4;
   checked headless: a still preset renders once per size, CRT Beans VGA
   about 11 times a second, BRIGHTNESS 0.3 renders darker). What step 6
   asked of mitsuami is done.
   Widgets mitsuami won't have are ours, as `#[component]`s in their own
   module. The first is `src/path_field.rs`, `PathField` (the caption,
   the text input and Browse…, as `PathField.qml` was): the form, the shader
   editor use it (the shelf's Add disc field until 2026-10-01). `@edit`
   gets a typed or picked path. What its dialog needed went into mitsuami 6beec2e
   (`OpenFile::start_folder`, `FileFilter::all`), so it does what the Qt
   field did: it opens at `browse::browse_start` (the field's folder,
   else `empty_dir`, which the preset field sets to the preset
   collection, else the last folder browsed), and "All files" follows the
   field's filter. The shelf's Add menu starts at the last folder too.
   `LAUNCHER_PICK=<label>=<path>` is the probe, as `pickdisc` was for Qt:
   the field with that caption prints the dialog it would open
   (`pick <label>: start …, filters […]`) and takes `<path>` as its
   answer.
7. **The flip (done 2026-10-02, user: "remove the other launchers code
   completely").** `launcher-qt/` and `tools/qtmin/` are deleted, and
   ADR-023 supersedes ADR-015. What changed with it:
   - `scripts/build.sh` has a `mitsuami` stage (`cargo build --release`
     in `launcher-mitsuami/`; GTK 4.10+ development files on Linux,
     nothing on macOS) in place of the `qt` stage, and
     `scripts/build-deps.sh` no longer builds Qt
     (`patches/deps/qtdeclarative` is gone).
   - Every package ships this launcher as `2ksbox`. The Linux tarball
     depends on the host's GTK 4, not Qt. The Flatpak moved from
     `org.kde.Platform` 6.10 to `org.gnome.Platform` 49 (user). The
     macOS app carries no toolkit (AppKit): no `macdeployqt`, no Qt
     frameworks, QML or plugin pruning. On Windows the launcher is the
     one MSVC binary (WinUI 3, static C runtime, the Windows App Runtime
     2.4+), built only on a PC by `build-windows.sh mitsuami`, so the
     Windows package is rolled on the PC; the MSIX declares the App
     Runtime as a `PackageDependency`.
   - Every packager's window check is the launcher's own grab,
     `LAUNCHER_SHOT=<png>` (`src/shot.rs`), on a private Broadway
     display on Linux (`gtk4-broadwayd`, `GDK_BACKEND=broadway`); on
     macOS and Windows the window shows briefly. The Qt-era
     `QT_QPA_PLATFORM=offscreen`, `LAUNCHER_QT_SHOT`,
     `LAUNCHER_QT_SCREEN` and `LAUNCHER_QT_ARG` are gone.
   - In `scripts/test.sh` the `qt-*` window checks (`qt-wizard`,
     `qt-close`, `qt-esc`, `qt-profilesclose`, `qt-about`,
     `qt-profile`, `qt-shelf`, `qt-firstrun`, `qt-clone`,
     `qt-snapshots`) gave way to one `mitsuami` check: the main window's
     shot, `create:xp:Probe box` saving a machine, `firstrun:no` asking
     with the model's headline and writing the marker, and the `about`
     shot (on Broadway on Linux).
   - The macOS floor stays 12.0 (`scripts/macos-floor.sh`), but Qt 6.9
     no longer sets it; it stands until the AppKit launcher's own floor
     is measured.

## Left

- ~~Run the Linux packager with this launcher~~ (done 2026-10-16, the
  release's Linux gate: `package-linux.sh` with mitsuami 1.3.1 from
  crates.io). Every packager has now run it: the Windows one (on the PC;
  it passed except for a pre-existing bug in the executor on the
  system's d3d9), the macOS ones (App Store, community and Intel,
  2026-10-04, M21's Mac step) and the Flatpak (below).
- ~~Pin mitsuami's next release, which carries `da71060`~~ (1.3.6,
  2026-10-20; the disc shelf's rename works on Windows with it, the user
  on the PC).
- ~~Regenerate `packaging/flatpak/cargo-sources.json`~~ (done
  2026-10-04: the generator's merge had refused mitsuami's git crates).
- **The Flatpak (2026-10-04).** The packager ran with this launcher on
  `org.gnome.Platform` 49 and every check passed, the Broadway window
  grab included. The KDE build is an add-on, `com._2ksbox.Launcher.KDE`
  (user): Qt 6.10.3 and the frameworks Kirigami needs, built from
  source, mounted at `/app/kde`; `2ksbox` starts it in a Plasma session
  (`docs/development.md` "Flatpak"). Its check: `/app/kde/2ksbox` drew
  a window offscreen with `XDG_CURRENT_DESKTOP=KDE`. Found on the way:
  Kirigami's desktop style imports `org.kde.sonnet` in its menus, and a
  `gtk4-broadwayd :37` left running by an earlier check holds that
  display's port, which fails the GTK check on any build. Never run in
  a real Plasma session; removed from the Flatpak on 2026-12-04 (user).
- Measure the macOS floor with the AppKit launcher.
