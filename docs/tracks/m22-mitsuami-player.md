# Track M22: the player on mitsuami

Opened 2026-10-01 (user: "now lets make the mitsuami player"), merged to
`main` the same day (user), and worked on there. ADR-025:
the player gets a mitsuami front end beside the winit one, as the
launcher did (ADR-023, M19), and replaces it once it runs everywhere.
User decisions at the start: a `player-core` library with two thin front
ends (not a copy, not a rewrite of `player/` in place); GTK on Wayland
first, winit keeps every other host until then; the platform's menu bar
over a window that is otherwise only the picture.

## Scope and files

- `player-core/` (root workspace): everything but the window. The QEMU
  thread and embed glue (`qemu_vm.rs`, `qmp.rs`), the picture (`gpu.rs`:
  the guest frame, zero-copy slots, the CRT chain, the geometry stage,
  shots; any wgpu surface target), what one run shows and its wake, draw
  and present steps (`session.rs`), the mode sweep and calibration
  (`sweep.rs`), what the guest holds (`input.rs`: keys, Ctrl+Alt+Del, the
  gamepad), the key table by W3C code (`keys.rs`), audio, companions,
  mode analysis, the command line (`startup`), and the close question's
  sentences. M2's and M13's files moved here; their owners still own
  them.
- `player-mitsuami/` (its own cargo workspace, like `launcher-mitsuami`,
  so the root build never needs GTK): the window, its menus, the surface's
  input. `tools/player-mitsuami-test.sh` and its `scripts/test.sh` check.
- `player/`, the winit front end (its window, `kbcapture.rs`,
  `keymap.rs`, the drawn close prompt), was deleted on 2026-10-24
  (step 6).

## Building

```sh
cd player-mitsuami && cargo build --release        # GTK 4 (4.10+); build.sh's mitsuami stage
cargo build --release --no-default-features --features kde,gilrs --target-dir target/kde   # Kirigami (step 3)
```

mitsuami comes from the same crates.io version as `launcher-mitsuami`; bump
both together. `--features qemu-x86_64` (or `qemu-aarch64`) links the other
embed library, into a target dir of its own:
`--target-dir target/qemu-x86_64`, where the launcher looks for it.

## Test loop

- `tools/player-mitsuami-test.sh [out]` (in `scripts/test.sh` as
  `player-mitsuami`, skipped unless the binary is built and sway, grim and
  wtype are installed): a private headless sway, then the mode sweep
  through this player, the test pattern read back off the compositor, and
  a virtual keyboard's Windows key reaching the surface.
- A guest, headless: a scratch bundle on a qcow2 overlay of a machine's
  disk, `launcherx --print-player-args` and `--print-args` on it, the
  player on a headless sway (`WLR_BACKENDS=headless
  WLR_LIBINPUT_NO_DEVICES=1 sway -c <one 60 Hz output>`, then
  `WAYLAND_DISPLAY=<its socket> GDK_BACKEND=wayland`), shots with
  `PLAYER_SHOT_EVERY` and `grim`, keys with `wtype -P Super_L -p Super_L`
  (wtype's own keymap puts letters on other keys; the keys mitsuami reads
  by keysym, the modifiers, Escape, arrows, come out right; the first key
  of a new virtual keyboard is lost, so send a Shift first). The headless
  seat has **no pointer**: clicks and the lock need a real desktop.
- `PLAYER_INPUT_LOG=1` prints every `SurfaceInput` with the lock and grab
  state; `PLAYER_SURFACE_LOG=1` every size the surface reports. Every other
  `PLAYER_*` knob is the core's.
- It is the only player: a launcher in a checkout (`launcher-mitsuami`,
  `launcherx`) starts
  `player-mitsuami/target/<the launcher's profile>/player-mitsuami`
  (`launcherx --paths`; `LAUNCHER_PLAYER_BIN` overrides). Every package
  ships it since 2026-10-07, and the winit player was deleted on
  2026-10-24 (step 6, below).

## Steps

1. **`player-core`, and the player on GTK / Wayland (done 2026-10-01).**
   The winit player's `main.rs` split: the toolkit-free half into
   `player-core` (its `Gpu` no longer holds a window: it takes any surface
   target, reports the minimum window size the mode wants, `take_min_size`,
   and leaves the present to the front end); `player/src/main.rs` is the winit
   half, its behaviour unchanged (the host suite passes as at its
   baseline; an XP overlay boots to the desktop with the same mode, cursor
   and shots as before the split). `player-mitsuami`: an `App::open`
   `Window` (the title notes the lock and the shortcuts as winit's does,
   full screen, a minimum size from `take_min_size`, capped at the screen
   by mitsuami), a `GpuSurface` presented to in Mailbox on each QEMU
   wake (from the UI thread then, `wake.rs`; from a render thread of its
   own since 2026-10-16, `render.rs`, doc 03 "Latency budget", with
   `wake.rs` waking the UI thread after each draw), and the menus: Machine (Send
   Ctrl+Alt+Del, its Ctrl+Alt+Shift+D shown and a tap where the window
   takes it, held while D is held where the surface does, user
   2026-10-08; Send Shortcuts to Guest, Seamless Mouse (2026-11-27, embed v19), Release Mouse, Pause, Reset,
   Power Button, Close as the platform's Quit) and View (Full Screen, left
   out on macOS for AppKit's own Enter Full Screen, which `w.full`
   follows; Scale, a submenu of Largest That Fits and 1x to 4x, and Fit
   Window to Picture, both 2026-10-07; the scales are real pixels per
   scanline since 2026-10-09, up to 4 points' worth, so 1x to 8x on a
   Retina screen and every scale the fit lands on is named (user) and both `Gpu`'s geometry
   (`set_fixed_scale`, `picture_px`; Fit is enabled by a `fits` signal
   `draw` keeps, as the GPU and `follows_window` are no signals: it read
   them directly and stayed off until another signal moved, user
   2026-10-08); Save Screenshot, Save Screenshot as
   Shown), with the winit player's
   chords as their shortcuts (on Windows in the title bar, not on a row
   of their own above the picture: user, 2026-10-08, mitsuami
   `c885ca8`'s `set_menu_bar_place(MenuBarPlace::InTitleBar)`, after
   the title; since 2026-10-09 before it, mitsuami `46ee64e`'s
   `MenuBarPlace::InTitleBarStart`, the `TitleBar`'s `LeftHeader`
   (user: menus on the left; a centred title is not in WinUI's
   template, so it stays after the menus); checked on the PC each
   time: the menus open, the title and the room after it still drag
   the window; the title bar
   went tall only after the window was sized, so a remembered size came
   back 16 epx short, a scale smaller with Largest That Fits, until
   mitsuami `a2a8f36`: 800x600 points reopen at exactly 1200x900 at
   1.5x; and each machine's window opens centred on the screen,
   `set_window_placement(WindowPlacement::Centred)`, mitsuami `89926f0`,
   user 2026-10-08, where Windows' own cascade opened each a step further
   down until it ran past the bottom of the desktop: six openings of the
   pattern, the same place each time; in full screen, where the title
   bar and its menus are hidden, the menus drop over the picture while
   the released pointer is at the screen's top edge and go when it comes
   back down, `set_full_screen_menu_bar(FullScreenMenuBar::AtTopEdge)`,
   mitsuami `2c5a9ce`, user 2026-10-08, checked with the pattern: the bar
   at the edge, Machine opening over the picture, the bar gone below it
   and back in the title bar after leaving full screen; after the first
   capture it stopped, as activating the window raised XAML's title bar
   input window over the top of the picture, which also took clicks
   there, until mitsuami `04b6ac2`: checked on a BIOS-screen machine,
   the bar drops again after a capture and release; from a menu's second
   opening Ctrl+Alt+K sat left of the other shortcuts, until mitsuami
   `9621205` builds the bar again after each close: three openings line
   up as the first; a click on the picture with a menu open captured the
   mouse and left the menu open over it, as the surface's window took the
   click XAML's light dismiss needed, until mitsuami `c40691b` closes the
   window's menus on a click on the surface or a lock: checked on a
   BIOS-screen machine, Machine open, a click captures and the menu is
   gone, twice), answered on the surface too while the
   keyboard is grabbed. What winit's player did by hand is mitsuami's:
   the keyboard grab (Ctrl+Alt+K turns the wish off; the platform ends the
   grab on every focus loss and the next key or click takes it again), the
   pointer lock with raw motion for a PS/2 guest (`Motion` only where no
   raw counts come), the guest's cursor as the surface's cursor image, keys
   a keymap moved read by keysym, keys let go on focus loss. Every close (the
   title bar's button, Alt+F4, the menu's Close; the button since
   2026-10-07, user) asks in the platform's alert, Cancel first, when the
   guest has drawn something. On Windows the alert was drawn under the
   picture (a darkened window with nothing to answer; user, 2026-10-08)
   until mitsuami `e8ac083` hid a window's surfaces while one is up;
   checked by sending a close to a BIOS-screen machine, Cancel bringing
   the picture back, and by the user. Pause lets go of the mouse, and a click
   doesn't take it again until the guest runs. Checked headless: the mode
   sweep (19 modes), the pattern, XP (`basexp-br` on an overlay, KVM) to
   the desktop through CRT Aperture with the d3dpt-vga driver and the
   guest cursor, the Windows key opening XP's Start menu and the arrows
   moving in it. Not checked: anything with the pointer (no pointer on the
   headless seat), the menus and the alert by hand, the grab under a real
   compositor, latency against the winit player on a real display.
2. **The pointer and the window on a real desktop.** The user ran it by
   hand on 2026-10-01 ("seems like it's working"); what it covered is
   not recorded yet. Clicks, the lock and
   raw motion on a PS/2 guest, the tablet with the guest's cursor image,
   the menus, the close alert, Ctrl+Alt+K, full screen; then
   publish→presented against the winit player (the spike's numbers below
   are the bar). **A mitsuami bug, fixed in 2.5.2 (user, 2026-12-05):** on sway with the
   window *tiled*, the surface sits 5 px right of and below its area
   (the picture's centre 5 px off, a strip of window background at the
   top and left); floating, it lands exactly. GTK's surface transform in
   the tiled state, `mitsuami-gtk/src/surface.rs::place`. mitsuami 2.5.2
   (the pin since 2026-12-05) places the surface before the frame's
   paint, so its move commits with the frame that moved the widget.
3. **X11, and Kirigami.** mitsuami's X11 child window: not run yet.
   **Kirigami (2026-10-01):** the KDE build runs the picture where the
   GTK one does (and without GTK's tiled offset, before 2.5.2 fixed it). Its menus were
   Kirigami's menu button, a menu drawn in the window, so under the
   surface (the user's report). Opening that menu as a window of its own
   (mitsuami ac5dac9) worked about half the time: Kirigami makes the
   menu's items as it opens, and the popup window kept the empty menu's
   9 px height. On the user's suggestion a window with a GPU surface now
   shows a classic menu bar instead (mitsuami 1cf8624, 2c3f5e5), its menus
   windows of their own with their items from the start: 24 opens in 24
   over the surface, and Ctrl+Q runs the player's Close as on GTK
   (Kirigami's own Quit had taken it). In full screen the bar goes and
   comes back on leaving (user; mitsuami 2cf54ff, which also made the
   content, not the window, take the bar's height after full screen).
   Checked under a headless sway with
   a virtual pointer, `zwlr_virtual_pointer_v1` from a scratch client
   (`wayland-protocols-wlr`), which also gives step 2 a pointer to test
   with. Build: `cargo build --release --no-default-features --features
   kde,gilrs --target-dir target/kde` (its own target dir, or it replaces
   the GTK binary).
4. **macOS and Windows.** The keyboard grab there is weaker than the winit
   player's capture (doc 03 "Input path"): mitsuami's WinUI grab is a
   `WH_KEYBOARD_LL` hook, which doc 03 measured going blind while the
   player's own window had focus (raw input with `RIDEV_NOHOTKEYS` is the
   player's way), and AppKit's leaves Mission Control and the Spaces
   arrows to the system (the player turns the window server's hot keys
   off). Either mitsuami takes the player's ways, or `kbcapture`'s halves
   move into `player-core` on the surface's raw handle. Windows also needs
   the native MSVC build mitsuami requires (ADR-023's cost), which puts
   the player and QEMU (mingw, ADR-026) on two C runtimes. (Since
   2026-10-04 the package's QEMU is MSVC too, ADR-026's third amendment;
   a checkout's mingw QEMU keeps the boundary.) **The boundary
   was audited first (2026-10-02, doc 11 "The C runtime boundary")**: the
   API shares no memory or descriptor across it, but the environment did.
   The companions the player names never reached QEMU's `getenv()` on
   Windows, even from today's `windows-gnu` player, and the packaged
   player refused every General MIDI machine run from outside its folder.
   Fixed by `qemu_embed_setenv` (embed API v10) and checked by
   `test.sh`'s `companions-env`. The link needs no import library: the
   bindings import the DLL through `raw-dylib` on Windows (2026-10-03),
   and the winit player built for `x86_64-pc-windows-msvc` ran mingw
   QEMU to the BIOS and quit cleanly (doc 11). `player-mitsuami` builds
   with MSVC unchanged, in `build-windows.sh`'s `mitsuami` stage after the
   launcher (static C runtime), and runs a machine to its BIOS and quits
   there; a checkout's launcher on Windows starts it once built.
   Repeated exits found two crashes, both older than this step and in
   every player: `PLAYER_QMP_EXEC` ran its requests on the UI thread, so a
   `quit` blocked it while QEMU's thread waited 5 s for the VM's release,
   then tore down and left the UI reading a freed surface (the requests
   now run on a thread of their own); and QEMU's Windows threads queued
   our QEMU thread's exit notifiers for process exit, after its TLS was
   gone (patch 80). 72 of 72 exits clean afterwards, against about one
   in twelve crashing. The user's first run through the launcher
   (2026-10-03) crashed twice and then showed an empty window:
   - **Empty window:** the surface is a child window of the XAML window,
     and frames wgpu's Vulkan backend presents there never show
     (acquired and presented without an error). Direct3D 12's do, so
     the player asks for it on Windows (`Gpu::with_backends`;
     `WGPU_BACKEND` still overrides). The winit player's top-level window
     shows Vulkan's.
   - **Crash at boot:** QEMU's `vga_draw_blank()` blanked 720x400 rows
     into an allocated 640x400 surface, 320 bytes past its file mapping
     (gdb; the `strncpy+1108` frame Windows logged). Three boots of six
     with the MSVC winit player, none with the GNU one; patch 81 (upstream's own fix since 11.1.4). Six
     boots of `base98-br` on each player afterwards, none ending early.
   - Win98 offered "Add New Hardware" for a standard PCI VGA adapter on
     every one of those boots (through `-snapshot`), not yet looked at.

   **On the desktop by hand (2026-10-03, user):** "everything seems to be
   working, including keyboard capture. even alt+f4 went to the guest".
   So mitsuami's `WH_KEYBOARD_LL` grab holds while the player's window
   has focus on this PC, where doc 03 measured such a hook going blind;
   the winit player's Alt+F4 asks before closing instead (00-status,
   "Player"). Left that way (user, 2026-10-03): in the mitsuami player
   Alt+F4 is the guest's. Windows' half of this step is done; macOS's is left.
   **The locked mouse on the Air (2026-10-02, user, Win98):** it lagged,
   and `PLAYER_INPUT_LOG` (now with times) showed why: 18 draws back to
   back, each 16.5 ms waiting for its drawable (no Mailbox on macOS), and
   the queued moves let in once per ~300 ms. QEMU publishes during each
   draw, and `wake.rs`'s future returned at once on the wake it found, so
   the task drew again inside the same poll and the tick never reached its
   events. Now its wait always goes through the executor (the waker is
   kept, so QEMU's thread wakes it), and mitsuami (48e4801) runs a task
   woken from another thread on the run loop's next turn, after the
   platform's input. A 1 ms sleep after each draw had done it first; it
   is gone. With the lag gone, the speed was off and a drag with the trackpad
   pressed much faster: `GCMouse`'s raw counts ignore the pointer speed,
   so on macOS the guest gets `Motion` (AppKit's deltas), as the winit
   player does. The user: "now it works", and after the executor fix
   "feels correct now".
5. **What a player window can show now that it has a toolkit:** the disc
   shelf for the drive and the shader profile, from `launcher-core`
   (the player then needs the bundle it was started for).
   **The disc shelf done (2026-10-19, user: "machine disc shelf from the
   player"):** the launcher passes the bundle (`--machine`, after
   `--window-state`), and `player-mitsuami/src/discs.rs` makes it a Disc
   menu over `launcher_core::shelf` (doc 07, "The player's Disc menu";
   Machine > Disc since 2026-10-20, user):
   the shelf's discs with the drive's checked, Eject, Insert Disc Image…
   and Insert Folder as Disc…, a failure in the platform's alert. The
   player links `launcher-core` with `default-features = false`, which
   leaves out `ureq` and its rustls (`ring`). Checked: the model through
   `launcherx --disc-menu` in the `drive` check; on Windows, a scratch
   machine started by `launcherx --play`, its menu driven through UI
   Automation: a disc chosen there and Eject both reached the running
   tray (read back with `launcherx --drive`), and the check mark and
   Eject's state followed. Not yet: the menu by hand on GTK, Kirigami and macOS, and
   the App Store build, whose player inherits the launcher's sandbox and
   may not be able to open a disc picked in its own dialog.
   **The shader profile done (2026-10-19, user: "just swapping the
   shader profile"):** View > Shader (`player-mitsuami/src/shaders.rs`)
   is the settings window's picker as a menu, the machine's profile
   checked; a choice is saved to the bundle and the render thread swaps
   the chain (`Gpu::set_shader`), or drops it for a profile of none. No
   editing or creating here: that stays the launcher's Shader Profiles
   window. Checked: the rows and the saved choice through `launcherx
   --shader-menu` in the `shader-defaults` check; on Windows, a scratch
   machine with the three starter profiles, View > Shader driven through
   UI Automation: CRT Royale and then the default row each loaded live
   (`[shader] loaded` in `player.log`) and were saved to the bundle. Not
   yet: by hand on GTK, Kirigami and macOS.
   **Off, and no timers (2026-10-19, user):** both shader pickers have an
   Off row (no shader whatever the default, the bundle's `shader_off`).
   The two menus no longer read their files every two seconds: they
   follow file notifications (`watch.rs`, the `notify` crate) and, for
   the drive, QEMU's `DEVICE_TRAY_MOVED` on the player's own monitor
   (`Qmp::on_event`). A `Menu::on_open` in mitsuami was looked at first
   and left: WinUI 3's `MenuBarItem` and GTK 4's `PopoverMenuBar` give no
   per-menu opening event. Checked on Windows on a scratch machine through
   UI Automation: Off from the menu dropped the chain live (`[shader]
   none`) and wrote `shader_off`; `launcherx --assign-shader` from outside
   moved the menu's check with no click; `launcherx --insert-disc` (the
   live tray only, not the bundle) moved the Disc menu's check through
   the tray event alone. `packaging/flatpak/cargo-sources.json` has
   `notify` since 2026-10-20 (regenerated with mitsuami 1.3.6).
   **The floppy drive (2026-12-26, user):** Machine > Floppy beside Disc
   (`player-mitsuami/src/floppy.rs` over `launcher_core::floppy`, doc 07
   "The Floppy menu"): the image in the drive, Eject, Insert
   Floppy Image…, no shelf. Checked: `floppy` and `floppy-guest`; on
   Windows, the menu driven through UI Automation on a scratch DOS
   machine. Not yet: by hand on GTK, Kirigami and macOS.
6. **The launcher's player, packaging, the flip:** a build stage, the
   packagers' run, `player-mitsuami` shipped as `2ksbox-player` (and the
   per-target players), and `player/`'s winit front end deleted.
   **Windows done (2026-10-03, user: "go"):** the zip and the MSIX ship
   it as `2ksbox-player.exe`, with the icon and manifest the winit
   player had (`player-mitsuami/build.rs`, `win-icon.rs`), and
   `package-windows.sh` checks its static C runtime and that it boots a
   machine with a General MIDI port from outside the package folder and
   quits. Since 2026-10-04 they also ship Windows 11's
   `2ksbox-player-x86_64.exe`, the same player with `--features
   qemu-x86_64` (M20 step 5). The winit player still builds on Windows
   for `test.sh` (the `rust` stage).
   **macOS, Linux and the Flatpak done (2026-10-07, user: "package the
   mitsuami player for all"; the user, on the keyboard: the
   `GpuSurface` grabs it on every OS):** `build.sh`'s `mitsuami` stage
   builds the player beside the launcher, with Windows 11's
   (`player-mitsuami/target/qemu-x86_64` on Linux, `qemu-aarch64` on an
   Arm host, entitled for HVF on a Mac); `package-macos.sh`,
   `package-linux.sh` and the Flatpak manifest stage it as
   `2ksbox-player` (and `-aarch64` / `-x86_64`), and
   `gen-flatpak-cargo-sources.sh` reads its lock file too. **The winit
   player is deprecated** (user, 2026-10-07: "you can even remove it from
   the builds"). **`player/` deleted (2026-10-24, user: "remove the
   winit player"):** `test.sh`'s `$PLAYER` is `player-mitsuami` on every
   host (Windows' since 2026-10-11), and so are the tools that named
   `target/*/release/player` (`audio-glitch-test.py`,
   `pad-guest-test.py`, `win98-game-test.sh`, `win98-cursor-test.sh`,
   `clipboard-win11-test.sh`, `win11-boot-prompt-test.sh`, `smb-try.sh`,
   `player-as-qemu.sh`); the `rust` stage builds no player, the
   launcher finds only `player-mitsuami`, and `player-core` lost what
   only the winit front end used (the close prompt's overlay, winit's
   `SuperLeft` key names). Checked on the Air: both workspaces
   build, and `test.sh`'s host stage passes on `player-mitsuami`
   (47 passed, mode-sweep, pad and companions-env among them).
7. **Windows 11 on Arm's desktop (2026-10-08, user: "windows 11
   experience is pretty bad", then "very choppy and teary").** Measured
   first on the Air, the user's machine on an overlay in the app's
   player: Windows is not short of CPU (`dwm.exe` 12 % of a core with the
   Start menu, 39 % in Task View, 59 % dragging a window; the guest 20 %
   of its four vCPUs) at 1920x1440 (the window's Retina pixels) through
   viogpudo with WARP, so no 3D card or signed driver would change what
   the user saw. Windows reports 1 Hz and DWM runs a 64 Hz timer: a
   display-only driver has no vertical blank. The player took frames
   only on QEMU's refresh tick, which re-arms after the refresh's own
   full-frame copy (`ui/console.c` `gui_update`): ~44 published frames a
   second in that session, 49-60 in later ones. Two changes, both kept:
   - **embed v12 `on_flush`**: an update the device pushed outside the
     tick (virtio-gpu's `RESOURCE_FLUSH`, the Voodoo 2's end of frame)
     is published at once (`qemu_vm.rs` `on_flush`; `PLAYER_FLUSH=0` the
     A/B). 98 published frames a second while a window moves, the same
     player CPU. The user saw no difference from it alone.
   - **QEMU patch 86, `virtio-gpu,sync-ctrl=on`** on the launcher's
     Windows 11 board: viogpudo queues its transfer and flush without
     waiting, so the queue now runs inside the guest's notify. The user,
     by eye through the launcher: "it does seem to be less choppy".
   `tools/win11-frames-test.py` (`win11-frames`) finds no torn frame with
   patch 86 on or off, so the tearing the user saw was most likely the
   first probe's own window (a WinForms paint loop with no double
   buffer). Not a 1x guest screen (user: "I don't want to run windows
   blurry"): the guest keeps the window's pixels.
   **Only what changed is copied (2026-10-08).** A frame went from the
   guest to the screen in five copies, three of them whole: `back` to
   `front` at each publish, `front` to the render thread
   (`take_if_newer`'s clone) and the texture upload. And
   `on_refresh_done` published, so copied and uploaded, the whole frame
   on every refresh tick whether anything had changed or not (the
   "49 fps" of an idle desktop was the tick, not the guest). Now
   `copy_rect` records the changed rectangle (`back_dirty`), the publish
   copies only it into `front` and adds it to `front.pending`, a tick
   with no change copies nothing (the frame still counts, for scripted
   keys and pads), and the render thread uploads `pending` straight from
   `front` under the lock (`Display::take_newer`, `Gpu::upload_rect`).
   Whole copies remain for a resize, a 3D readback (`front_stale`), a
   frame shown black after a switch and a new texture; the cursor sprite
   (a relative mouse, a grab) is blended into its own rect only and put
   back from the frame at the next take (`Gpu::upload_sprite`; it was the
   whole frame copied, blended and uploaded every frame until
   2026-10-25). `win11-frames` compares the player's frame
   with the surface. Player CPU on an idle Windows 11 desktop 59 % → 33 %
   of a core, 275 % → 228 % with a window dragged (the tool's dumps
   included); the user saw no difference by eye ("given that it's a
   profiled improvement you can leave it in").
   **The window's size per machine (2026-10-08, user: "remember the
   window size per machine").** Windows 11 lost 2560x1920: viogpudo's
   modes are QEMU's EDID list plus one custom mode, the window's pixel
   size at boot, and it reads no EDID detailed timing, so nothing above
   1920 wide can come from the EDID (its standard timings stop at 2288,
   its VIC table has no 2560-wide mode). The 1280x960-point window gave
   2560x1920 on the LG 4K and less on the Air's screen. Now the launcher
   passes `--window-state <bundle>/window.toml` and the player opens at
   the size the user last gave the machine's window
   (`launcher-core/src/window_state.rs` since 2026-11-26, shared with the
   launcher's own window; before, player-core's;
   `docs/development.md`). Since mitsuami 2.5.0 (2026-11-20) the file
   also keeps where the window was and whether it was maximized
   (`Window::frame`, `maximized`), so it reopens on the screen it was
   left on (but on GTK, which cannot place a window); a first window is
   centred (`Placement::Centred`, which replaced WinUI's own
   `set_window_placement`).
   **x64 Windows 11 follows the window too (2026-10-08, user: "here on
   linux, win11 is not working like in the mac").** It had only the
   standard VGA, where Windows' Basic Display keeps the mode the firmware
   set. It now has Arm's two screens: the standard VGA, and
   `virtio-gpu-pci,sync-ctrl=on` after the cards it already had, with
   viogpudo on the x64 drivers disc; the player shows the live console
   (`embed_live_console`) and sets virtio-gpu's mode from the window as
   on Arm. `virtio-vga` alone was tried and refused: on the user's
   installed machine (fresh overlay, KVM, headless) OVMF binds its
   virtio half, which has no frame buffer, and Windows without viogpudo
   left the boot manager's text on screen for 120 s while it idled; the
   standard VGA alone and the pair both reached Windows by 10 s, the
   virtio-gpu at QEMU's placeholder, so the player stays on the VGA.
   Fast startup carries device state across overlay runs: compare
   layouts on fresh overlays only. An installed machine gets viogpudo
   from `2ksbox\install.cmd` on the drivers disc; its resizing on x64 is
   not seen yet (it needs the guest's login).

## The spike it came from (2026-09-27, RX 9060 XT / RADV, sway 1.12, GTK 4.22)

`spikes/player-gtk` (deleted with this track's first commit; the code is
in git history before it) asked whether the player could leave winit for
mitsuami on Linux without giving up latency. The test pattern,
publish→presented p50 (p95):

| | real display, 60 Hz, 60 Hz pattern | headless sway, 57 Hz | headless sway, 60 Hz |
|---|---|---|---|
| winit, the player's path | 32.8 ms (32.8) | 0.4 (0.8) | 0.7 (0.8) |
| `GtkGraphicsOffload` fed dma-bufs | 47.6 ms (48.0) | 17.7 (18.4) | 17.7 (28.8) |
| a desync subsurface of our own | not run | 0.4 (0.9) | 0.5 (11.5) |

- Offload works as offload (GTK attaches each frame to a subsurface and
  composites nothing), but waits for GTK's frame clock, which paints and
  commits once per frame callback: about a refresh more.
- The desync subsurface, placed over the widget, sized with `wp_viewport`
  and with an empty input region so GTK keeps the pointer, matched winit
  at the median; its p95 at 60 Hz was worse, cause not found. That route
  is what mitsuami's `GpuSurface` became (its ARCHITECTURE.md §13.26).
- A live guest (`base98-br`, CRT Aperture, headless sway) over 150 s:
  subsurface 5.9–7.9 ms p50 (16.2 p95), offload 34.6–40.4 ms (48.1).

### The performance overlay (2026-12-23, user)

View > Performance (Ctrl+Alt+P), after the one in the user's wow-vr:
`player-core/src/perf.rs`, designed in doc 03 "The performance overlay",
checked by `perf-overlay`. Open: the CPU figure on macOS, which needs the
virtual CPUs' Mach threads (QEMU's `thread-id` is the process there).

### Why QEMU links a GLib of its own

With the system GLib the live guest aborted as soon as QEMU ran. QEMU's
main loop, on its own thread, iterates GLib's global default
`GMainContext` (`util/main-loop.c`), the one GTK's main loop runs on, and
dispatched GTK's sources there. `libqemu-embed` linked the system GLib on
Linux, so the two shared it. winit has no GLib and never met this; Qt's
GLib event dispatcher would (unless `QT_NO_GLIB=1`). The fix is a private
static GLib inside `libqemu-embed` (`scripts/build-deps.sh` on Linux,
linked by `scripts/configure-qemu.sh`, the Linux default since
2026-09-27): GLib, pcre2 and libslirp static with their symbols hidden by
`--exclude-libs`, smartcard off (libcacard links the system GLib). The
library then lists no GLib, gio, gobject, slirp or pcre2 in `ldd` and has
no `g_*` symbol in its dynamic table. A QEMU built with `QEMU_DEPS=system`
aborts under the mitsuami player as soon as the guest starts.
