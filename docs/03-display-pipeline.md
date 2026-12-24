# 3. Display pipeline: pixel accuracy, CRT shaders, latency, input

The player shades and shows exactly what the guest's video card outputs,
at native guest resolution and correct geometry, with a CRT look close
enough that a 1998 screenshot is hard to tell from a photo of the tube.
We own this pipeline end to end (ADR-005): wgpu and librashader in
`player-core/`, drawn into a mitsuami `GpuSurface` (`player-mitsuami/`,
ADR-025; a winit window, `player/`, until 2026-10-24). This doc covers the stages, the pixel rules, mode analysis
and geometry, latency and input. How 3D frames reach the player is doc
12, the reference CRT and its photo protocol doc 09, shader profiles doc
07, and the player's flags and env knobs `docs/development.md`.

## Stages

```
guest VGA/SVGA device (or a 3D frame: doc 12, doc 14)
  → QEMU DisplaySurface (raw framebuffer + dirty rects, in-process)
  → [render thread] texture upload (dirty-rect aware)
  → mode analysis (display aspect, scanline count)       player-core/src/mode.rs
  → librashader filter chain (slang preset)              shader-chain/src/lib.rs
  → geometry stage (aspect, integer scaling)            player-core/src/gpu.rs
  → wgpu present (Metal / Vulkan / D3D12)
```

The chain follows RetroArch shader semantics (original-resolution input,
final viewport params, per-pass scaling), so the libretro slang presets
in `third_party/slang-shaders` (`crt-guest-advanced`, `crt-lottes`,
`crt-royale`, …) and any other `.slangp` work unmodified. Our own presets
live in `shaders/`. The one calibrated against the reference CRT is the
shadow-mask preset `shaders/syncmaster-753dfx.slangp`: the rig's Samsung
SyncMaster 753DFX has a delta dot trio at ≈0.20 mm (doc 09), not an
aperture grille. It is derived from the tube's geometry and waits on doc
09's photo pass. A Trinitron preset is still worth having as a style.

Open (M2): an answer for presets with no scanline-count parameter
(below).

## Pixel accuracy rules (all testable)

1. **Never scale before the shader.** The shader input is the exact guest
   framebuffer (640×480, 800×600, 320×200…), never a pre-stretched
   surface. QEMU's VGA breaks this for mode 13h (below).
2. **Non-square pixels.** 320×200 is a 4:3 picture with 1:1.2 pixels. The
   geometry stage applies the mode's display aspect, never
   width/height. Same for 640×400, 720×400 text (9-dot characters),
   360×240 and friends.
3. **Double-scan awareness.** Real VGA double-scans low-res modes (320×200
   is scanned as 400 lines). Scanline shaders need the scanline count,
   not the framebuffer height; mode analysis passes it through the
   preset's parameters.
4. **Integer scaling.** The picture's height is a whole multiple of its
   scanlines; the width follows from the aspect. Overscan crop is
   optional, off by default.
5. **Mode-change fidelity.** Mode analysis re-runs on every surface
   change; no garbage frames or stretched leftovers during a transition.
6. **Colour fidelity.** The guest device expands palettized modes; the
   surface is sRGB end to end (XRGB8888 uploads as BGRA8, no swizzle).

## Mode analysis

`player-core/src/mode.rs` turns a framebuffer size into what it meant on a
monitor of the era: the display aspect, the number of lines the CRT
scanned, and whether the CRTC double-scanned. It prints one line per mode
change:

```
[display] mode 320x200 VGA 320x200 (mode 13h) — 4:3 picture, pixel aspect 0.833, 400 scanlines (double-scanned)
[shader] mode parameters vga_mode=1 inter=800
```

The table is an exception list: an unlisted size has square pixels,
right for every SVGA and modern widescreen mode. The entries that matter
are the VGA's 200-, 240-, 350- and 400-line modes; the rest carry names,
feed the sweep, and hold any correction measured against the rig.

Two things are rules, not entries:

- **Double-scanning.** The CRTC sets its bit below ~300 lines.
- **The VGA raster** (`vga_raster`). A size at one of the four VGA widths
  (320, 360, 640, 720) and at most 480 lines is a 4:3 picture whatever its
  line count. QEMU's text path reports `rows × cheight` with the last
  partial row dropped, so a 400-line raster with a 12-line cell (XP's
  text-mode setup) arrives as **720×396**. Without the rule it would be
  an unlisted 1.818:1 picture, the XP installer stretched across the
  window.

### Geometry

The viewport is the largest rect of the mode's display aspect that fits,
with its height an integer multiple of the mode's **scanlines**, not its
rows (320×200 in a 2400-line surface is 6 pixels per scanline).

The rect is rounded to **whole pixels**, size and origin. Aspect
correction makes widths fractional (320×200 at 1x is 533.33 wide), and a
fractional viewport samples on a grid that moves with the window, so the
picture crawls during a drag. Rounding costs at most half a pixel of
aspect, far inside the sweep's 0.5 %.

The user can hold the scale instead (`Gpu::set_fixed_scale`, the
mitsuami player's View > Scale). It is in the screen's real pixels per
scanline, the same steps the largest fit takes, so 1x is the guest's own
resolution even on a Retina screen and every scale the fit lands on has
a name; the menu lists as many as 4 points per scanline takes (1x to 4x,
1x to 8x on Retina; user, 2026-10-09). A held scale stands when the
window is smaller than the picture: the picture stays centred and what
overflows is cropped (a WebGPU viewport may lie past its target; only its
size is bounded, by the largest texture, which caps the scale too). It is
ignored while the guest takes the window's size. Fit Window to Picture
asks the window for the picture's size with no bars (`Gpu::picture_px`:
the held scale, or the one on show).

"The screen's real pixels" holds on a fractional display too (Windows at
125 %, a Wayland output at 1.6): mitsuami sizes the surface by the
display's own scale, never by a whole number above it, which would make
the compositor shrink every frame and blur the scanlines (GTK on
Wayland since mitsuami `73361cb`; on X11 and GTK before 4.12 the scale
is still whole). The launcher's shader preview renders at the same
scale (mitsuami's metrics, fractional on GTK since `1217508`).

Below 1x there is no whole scale, so the window's minimum inner size is
the 1x picture in physical pixels (320×200 → 534×400), re-applied on
every mode change and clamped to the monitor.

### The geometry stage's one moment

All of the above is decided when an input changes and only read while a
frame is drawn. `Gpu::guest_surface_changed` (new picture size) redoes
mode analysis, the minimum size, the preset's scanline count and the
fit; `Gpu::resize` (new host surface) redoes only the fit. Both write one held rect (`Gpu::geom`);
`viewport()` reads it and the draw derives nothing.

The trigger is the surface's own texture, not QEMU's `on_switch`. QEMU
announces a switch up to one refresh tick before the first frame of the
new mode exists, and re-fitting there draws the old pixels in the new box
for a tick, which rule 5 forbids. Exactly three things (re)create the
texture: the framebuffer's upload (`ensure_texture`), a 3D slot taken or
dropped (`use_slot`), and a slot re-imported at another size
(`import_slot`). So analysis, fit, the chain's output size and the
preset's parameters move with the pixels they belong to.

### Scanline count

A preset derives its scanline count from the input height or guesses
from a threshold, and both are wrong here. Mode analysis sets
crt-guest-advanced's own parameters. `vga_mode` ("VGA Single/Double Scan
mode") switches it from its console interlace guess to the two VGA cases,
and `inter` picks between them (double-scan when `inter` is above the
source height; its default of 375 is a guess).

Measured through the real chain (`--mode-sweep`, scanlines counted in the
drawn frame; `PLAYER_MODE_PARAMS=0` is the control):

| Mode | Tube | Mode analysis | Control |
|---|---|---|---|
| 320×200 | 400 | **400** | 200 |
| 320×240 | 480 | **480** | 240 |
| 640×200 | 400 | **400** | 200 |
| 640×350 | 350 | **350** | 350 |
| 640×400 | 400 | **400** | 200 |
| 720×400 | 400 | **400** | 200 |
| 640×480 | 480 | **480** | 240 |
| 800×600 | 600 | **600** | 300 |
| 1024×768 | 768 | **768** | 384 |

Below 375 lines the control draws one scanline per guest row; above, it
treats the source as interlaced and draws one field's worth. Only
640×350 comes out right, by accident.

**QEMU has usually double-scanned the mode before we see it.** On
`-vga cirrus` a mode 13h screen arrives as a **640×400 surface** (QEMU's
VGA doubles both axes; measured with `TEXTCAL.COM`, doc 09). Scanlines
and aspect come out the same, but the shader sees 640 columns where the
tube had 320, so `h_sharp` and the mask act on half-width pixels. Don't
undo it (detect the doubling or patch QEMU's VGA) without a photograph
of the real tube showing it matters. The double-scan branch still serves
a genuinely short surface (`d3dpt-vga` at a 200- or 240-line mode, a 3D
path). **720×400 text is not doubled.**

**Presets without the parameters.** crt-lottes and crt-royale derive
their scanline period from `OriginalSize` and expose no override, and
rule 1 forbids handing them a pre-doubled surface. The player says so
once and leaves them at their defaults:

```
[shader] this preset exposes no scanline-count parameter (vga_mode, inter): a double-scanned
mode will be drawn with one scanline per guest row instead of the two per row the tube drew
```

Per-mode `.slangp` variants, or a pack limited to presets that take the
parameters, stay open with the pack.

### Screenshots

**Ctrl+Alt+S** shoots the guest's frame: the texture QEMU published, at
the mode's own size, before the geometry stage and the chain. That is the
picture to compare with a golden BMP, a native run or another emulator.
An imported 3D slot is shot the same way. Files land in `PLAYER_SHOT_DIR`
(default: the user's Pictures folder's `2ksbox`, found the platform's
way so a localized or moved folder is right: XDG's user dirs, Windows'
known folder, `~/Pictures` on macOS; user decision 2026-10-07) as
`2ksbox-NNNN.png`. Never the working directory, which for an app started
from Finder, the Dock or the Start menu is `/` or a read-only folder: a
shot there panicked in the key handler and aborted the player (both
players, 2026-10-07). A shot that cannot be written is a line on stderr.
**Ctrl+Alt+Shift+S** shoots what the window shows instead: the chain's
last output drawn again, with the window's own blit, into a texture of
the swapchain's size and format, then cropped to the viewport (what of
it the window shows), so without the black bars (user, 2026-11-05).
Drawing it again rather than running the chain again
keeps an animated preset from being stepped by a shot. `PLAYER_DUMP_OUT`
writes the chain's output alone, at the viewport's size.

### Sampling outside the picture

A curved preset samples outside the frame's edges, and what comes back
must be **transparent black**, the slang default `clamp_to_border`.
librashader's wgpu runtime silently downgrades such samplers to
`clamp_to_edge` on a device opened without
`ADDRESS_MODE_CLAMP_TO_BORDER`, smearing the outermost row and column
over everything outside the tube. So the chain's device is opened with
that feature (`shader_chain::required_features`, used by the player and
the launcher preview), and the player logs `[shader] clamp-to-border
sampling: …` at startup.

## The mode sweep

The player's `--mode-sweep <dir>` (the `mode-sweep` check, ~2 s, no guest, no
QEMU) puts a geometry test image through the real chain at every mode in
the table plus one unlisted size: a circle drawn in display space (round
only when the aspect is applied), one-pixel lines and SMPTE bars. It
checks aspect, fit, whole-pixel scanline pitch, the parameters reaching
the preset and the scanline count, and writes a PNG per mode to `<dir>`.
Two details make it mean something:

- It renders to a **fixed 3200×2400 surface** and never acquires a
  swapchain image. The result must not depend on the compositor, and an
  occluded window (a test behind a terminal) blocks the second acquire
  forever under FIFO.
- The scanline count comes from the **pitch between the first and last
  band**, since the pitch need not be a whole number of pixels. Below
  three output pixels per scanline the preset draws a flat field, so the
  count is not checked there (1152×864 and up, square-pixel modes whose
  count is their height).

## Latency budget

Target: **≤ 1 host frame added** between guest frame completion and
photons at 60 Hz, measured.

- **In-process handoff.** The display listener publishes surface + dirty
  rects; the render thread uploads immediately. No encode, no copy chain.
- **Present mode.** Mailbox where available, else FIFO;
  `desired_maximum_frame_latency = 1`, but 2 on Windows. On Direct3D 12 at
  1, `get_current_texture` waited out a whole vblank whenever the guest
  drew at 60 Hz (16.5 ms of every frame), and in player-mitsuami that wait
  was then on the UI thread, so the pointer, the menus and Close lagged
  (user, 2026-10-16). First seen after this PC's Windows updates of
  2026-10-13 and 15; the code had not changed since 10-03, so the cause on
  the host's side is a guess. At 2 a draw is ~2.5 ms and publish→present
  p50 is ~1 ms (`PLAYER_LATENCY=1`), lower than at 1.
- **The draw's own thread.** player-mitsuami draws on a render thread
  (`player-mitsuami/src/render.rs`, 2026-10-16), so no wait for the
  screen is ever the UI thread's: it owns the `Gpu`, QEMU's waker wakes
  it, and the window reads what it needs of the picture (where it is, its
  size, for the pointer and Fit Window) from a `GpuView` copied out after
  each draw. The UI thread asks for a size, a scale or a shot; a resize
  waits up to 50 ms for the frame at the new size, so the old one is not
  shown stretched. The session is shared under a lock the draw holds only
  while it samples and draws, never while it acquires.
- **Refresh mismatch.** Guests run 70 Hz (VGA text/DOS) and 60/75/85 Hz
  SVGA on 60/120/144 Hz/ProMotion hosts. The newest complete guest frame
  is presented at host vsync, never resampled. VRR passthrough is for
  later.
- **Acquire before sampling.** The QEMU refresh tick wakes the render
  thread (`Session::start`'s waker); the redraw first acquires the swapchain image, then
  samples the newest guest frame, uploads and presents. Sampling first
  aged every frame by a vblank whenever the queue was saturated, which on
  Metal was always, since the 16 ms tick is slightly faster than 60 Hz
  (≈32 ms publish→present on the M1 Air, 2.5 ms after).
- **Occlusion.** An occluded or minimized window may get no presents
  (Wayland frame callbacks, macOS occlusion); the loop skips on
  `Occluded`/`Timeout` and never lets QEMU stall behind it. Per-frame work
  that must not stall (importing zero-copy slots) runs on the wake event.
- **Measurement.** `PLAYER_LATENCY=1` reports publish→present-return;
  with vsync its floor at 60 Hz is uniform 0–16.7 ms (p50 ≈ 8). Guest
  draw→publish (0–`PLAYER_REFRESH_MS`) comes before that window.
- **Quiet unless something is off** (user request). Unasked, the player
  prints each mode change and anything that went wrong. The
  per-100-frames counter is `PLAYER_REFRESH_LOG=1`, beside
  `PLAYER_LATENCY` and `PLAYER_CURSOR_LOG`.

### The performance overlay

View > Performance (**Ctrl+Alt+P**, `player-core/src/perf.rs`) draws the
guest's frame rate, a graph of its last 180 frame times and what holds
them up over the picture's top left corner, after the CRT chain and in
the window's own pixels. No screenshot has it.

- **Frames are timed where QEMU publishes them**, on its thread, not
  where they are drawn: the render thread takes only the newest, so a
  time taken there would hide each one it skipped. Those are counted
  apart ("skipped": replaced before they were drawn, in the last second).
- **What counts as a frame** is what publishes it: an OpenGL swap, a
  Direct3D scanout slot, or a whole frame a device pushed itself (a flip
  read back, the Voodoo 2's end of frame, virtio-gpu's flush). What a
  refresh tick finds changed on the VGA surface is none of these (a
  windowed or 2D game may have drawn several frames by then, or half of
  one), so it reads "updates/s", never FPS, and is ignored while real
  frames came in the last second. A ring slot shown again while on show
  is no new frame (a held slot gets none): a refresh tick and a flip's
  retry can both show one, which read 64 for D3DGAME9's 60. On Windows 7 and 11 the desktop's
  compositor presents, so the figures are the desktop's there.
- **The budget line** is the guest's blank, not the host's screen: a
  steady 60 on a 144 Hz screen is no slow game. That is 60 Hz, or the
  rate the player gives a guest whose blank follows the screen
  (`host-vblank`, M24). Green is within 1.1 budgets, yellow within 2, red
  past that; the top is 3.
- **CPU** is the busiest virtual CPU's host thread (its id from QMP's
  `query-cpus-fast`): near 100 % under TCG, emulating the CPU is the
  limit; well under it, the game waits for something. Left out on macOS,
  where QEMU reports its process for the thread, and under WHPX, where a
  guest's time is no thread's.
- **player** is publish to present, as `PLAYER_LATENCY`'s.
- A thread of its own redraws it four times a second, or a guest that
  stopped drawing would leave the last good figures up; a frame already
  three budgets late has a bar while it lasts.

Off, it costs a published frame one atomic load. `PLAYER_PERF=1` logs the
figures (`docs/development.md`); the check is `perf-overlay`.

## Input path

Window events go to QEMU's input injection directly on the UI thread
(`player-core/src/input.rs`, which also holds what the guest is
holding). The keyboard grab, the pointer lock with raw motion and the
keys a host keymap moved are mitsuami's `GpuSurface`'s.

**Pointer.** Absolute (USB tablet) for the desktop, relative (PS/2 plus a
host cursor grab) for mouselook, chosen by the bundle's `seamless_mouse`
(doc 07's "Seamless mouse" checkbox). With the tablet the player never
grabs and the guest's hardware cursor is the host cursor (one of the
guest's standard cursors the host's own, doc 15 "Player"; a game's own
shape at the picture's zoom. Known issue: Hyprland 0.57 with GTK 4.24
draws a cursor image denser than its points at its pixel size, so at a
fractional scale that shape comes out the display scale too big (1.6x on
the user's screen). A plain texture at the points' size had the right
size, but the user found it worse, a downscale upscaled again
(2026-12-02), so the player keeps the sharp image); without it a
click takes the pointer and Ctrl+Alt+G gives it back. The player follows
the guest (`mouse_is_absolute`), so a machine can be switched without
touching the player. And while it runs: Machine > Seamless Mouse
(Ctrl+Alt+M, 2026-11-27) sets a tablet machine's tablet aside for its
PS/2 mouse (embed v19's `mouse_set_relative`), for one game's
mouselook, without the settings; the bundle's setting stays the start.

**Keyboard.** A key goes to the guest by **where it sits** (its W3C
`code`, as mitsuami's `KeyCode` names it; `player-core/src/keys.rs` maps
it to a scancode), since the guest has a layout of its own. The exception
is the keys a host keymap option moves (xkb's `ctrl:swapcaps`,
`ctrl:nocaps`, `caps:escape`, `altwin:swap_alt_win`): mitsuami's surface
reports Control, Shift, Alt, AltGr, Super, Caps Lock and Escape as the
host reads them, so a Caps Lock the host made Control is Control in the
guest. The press's
answer is kept for the release. When the window loses focus the player
releases every key the guest still holds (`Input::lift_all`,
`player-core/src/input.rs`); otherwise Cmd+Tab sends the Windows-key press to
the guest and its release to the next app, and the guest keeps Win down.

**Host shortcuts go to the guest while the window has focus**, grabbed or
not. A Windows machine is on the tablet and never grabs, and its Start
menu is the Windows key. The grab is mitsuami's `GpuSurface`'s (the user
checked it on every OS, 2026-10-07, M22 step 6). What follows is how the
winit player did it (`player/src/kbcapture.rs`, removed with that player
on 2026-10-24; winit had no keyboard grab, so each windowing system got
its own), kept for its measurements. mitsuami takes the same road on
macOS (`CGSSetGlobalHotKeyOperatingMode`); on Windows its grab is a
`WH_KEYBOARD_LL` hook, the road the Windows item below measured going
blind under winit's window:

- **Wayland.** `zwp_keyboard_shortcuts_inhibit_manager_v1`, one inhibitor
  for the window's life. The compositor applies it only while the surface
  has focus, and its own `--inhibited` bindings are the user's way out.
  **Not in the Flatpak on a wlroots compositor** (a limitation, user
  decision 2026-09-23): Flatpak 1.15+ gives the sandbox a socket of its
  own through `wp_security_context_v1`, and sway (1.12, `is_privileged`
  in `sway/server.c`) hides the inhibit manager from such clients along
  with layer-shell and screencopy. The player then says "the compositor
  offers no keyboard-shortcuts-inhibit protocol" and the shortcuts stay
  the host's. Binding the real socket into the sandbox is refused by
  bubblewrap. The way round is the X11 path over Xwayland, which runs
  outside the sandbox and asks the compositor on the grab's behalf:
  `flatpak override --user --nosocket=wayland --socket=x11
  com._2ksbox._2ksbox`, at the price of the whole app under Xwayland.
  GNOME and KDE decide this for themselves and were not checked.
- **X11.** An active `XGrabKeyboard` while focused, which beats the window
  manager's passive grabs on Super.
- **Windows.** The keyboard is registered for raw input with
  `RIDEV_NOHOTKEYS`. While a window of this process is in front the shell
  does not act on its keyboard hotkeys (both Windows keys, every Win+
  shortcut, Ctrl+Esc), and the key arrives as an ordinary `WM_KEYDOWN`
  down the same path as every other key. No program gets the system
  hotkeys (Alt+Tab, Alt+Esc, Alt+F4, Alt+Space, Ctrl+Alt+Del, Win+L), so
  they stay the host's. The user confirmed raw input on a real keyboard.
  **Don't go back to a `WH_KEYBOARD_LL` hook.** Windows called it for
  every key except while the player's own window was focused (zero
  calls, not late ones), and blinded a third process's hook too. The
  cause was never found; measurement ruled out `LowLevelHooksTimeout`,
  re-arming, the hook thread's timer, the window, a Windows rule,
  integrity levels and exploit mitigations.
- **macOS.** The window server's hot key operating mode is set to "all
  disabled except Universal Access" while the window has focus and back
  to enabled when it loses focus or the capture is dropped
  (`CGSSetGlobalHotKeyOperatingMode`, SkyLight's private interface: the
  call VirtualBox's `DarwinDisableGlobalHotKeys` and UTM's
  `VMMetalView.captureMouse` make, and UTM ships it on the Mac App Store).
  Off go Cmd+Tab, Cmd+Space, Mission Control and the Spaces arrows
  (Ctrl+Up, which era games use), the screenshot chords and every other
  binding of the Keyboard settings pane; the keys arrive at the window as
  ordinary `keyDown:`s. The Universal Access chords stay the host's:
  accessibility is never the guest's. Cmd+H, Cmd+Opt+H and Cmd+Q are not
  hot keys but the app menu's key equivalents (winit's menu), which the
  menu would swallow before the window sees them; the capture blanks them
  and gives them back on drop. Cmd+Opt+Esc and the fn / Touch Bar media
  keys are not hot keys of the pane and stay the host's. The user
  confirmed Ctrl+Up and Cmd+Tab in a Win98 guest on the Air (2026-09-24).
  (Cmd+H, Cmd+Opt+H and Cmd+Q above are the winit menu's; the mitsuami
  player's menus are its own, and its Quit asks like every close, below.)

  **Two public roads were measured dead on macOS 26** (2026-09-24), so
  don't go back to them. The Carbon `PushSymbolicHotKeyMode`, public
  since 10.6 and still exported, is a stub: `GetSymbolicHotKeyMode` reads
  back what was pushed while the window server's mode stays 0 and Cmd+Tab
  keeps switching. An active HID-level `CGEventTap` with the Accessibility
  permission granted, sandboxed or not, sees the modifier presses and
  never the Ctrl+Up / Cmd+Tab / Cmd+Space key downs: the window server
  acts on the chord before any tap. The private call works inside the App
  Sandbox too (probed with an ad-hoc-signed sandboxed binary), so both
  builds use it. The public `NSApplicationPresentationOptions` route
  (the winit player's `PLAYER_KEYBOARD_MAC=presentation`) is the
  fallback should App Store review ever refuse the symbol: `disableProcessSwitching` (Cmd+Tab)
  and `disableHideApplication` (Cmd+H), which want the Dock auto-hidden
  while the app is active and cover nothing else, Ctrl+Up included.

  **Cmd+Q asks, and never `exit()`s under the QEMU thread** (the atexit
  race the player joins the thread to avoid). The winit player had to add
  `applicationShouldTerminate:` to winit's delegate for that
  (`kbcapture::quit_closes_window`, 2026-09-24). The mitsuami player's
  Quit item (`MenuRole::Quit`) goes to the same close request as the
  title bar's button.

**Ctrl+Alt+K** toggles the capture for the rest of the run (the platform
also ends the grab at every focus loss, and the next key or click takes
it again while the capture is on). `PLAYER_KEYBOARD_CAPTURE=0` starts a
run with it off.

**Checking it by hand** (there is no scripted test: posting keys to
another app needs the Accessibility permission on macOS and a grab-aware
harness elsewhere). Start any machine, click into it, press the Windows
key (Cmd on a Mac): the *guest's* Start menu opens and the host's does
not. Then Win+Tab / Cmd+Tab: the guest's task switcher, and the host's
window stays in front. Ctrl+Alt+K, and the same keys go to the host.

**The player's own chords.** Ctrl+Alt+Del is the host's everywhere, so
**Ctrl+Alt+Shift+D** is the guest's (Shift let go, Delete pressed, and
released with D). **Ctrl+Alt+Shift+F** toggles windowed full screen
(borderless, on the window's monitor). **A close asks first** once the
guest has drawn something to lose, since a window close stops the
machine: Alt+F4, the menu's Close or Quit and the title bar's button
alike (user, 2026-10-07). Nothing reaches the guest while it asks: the
pointer lock lets go and the held keys are lifted. The question is the
platform's alert (the winit player drew its own over the picture, since
Linux had no message box that worked in the Flatpak and over a
full-screen window). The menus' chords, for when the grab sends the
menus' shortcuts to the guest, are listed at `chord` in
`player-mitsuami/src/main.rs` (Command for Ctrl on macOS).

## 3D and the pipeline

Guest 3D (the OpenGL pass-through, the Direct3D executor, the Voodoo
2's VGA-surface frames) goes through the same librashader chain as 2D,
and the chain samples a GPU image as it samples the uploaded texture.
Two rings keep frames on the GPU:

- **The OpenGL pass-through** renders into a ring of dma-bufs on Linux
  and IOSurfaces on macOS (`dmabuf.rs`, `iosurface.rs`; doc 12 §4).
  Windows reads its frames back.
- **The Direct3D executor's flips** go into a scanout ring the player
  makes (embed v17/v18, track M26, `docs/tracks/m26-zero-copy.md`):
  shared Direct3D 12 textures on Windows (`d3d12ring.rs`), one Metal heap
  each on macOS (`metalring.rs`), exported Vulkan images on Linux
  (`vkring.rs`). The player holds the slot on show and the one the GPU
  may still be drawing from; a frame with every slot held is read back.

Whatever the guest's CPU draws (GDI, a VGA mode, a host without the
extensions) still takes the copy path above. 2D correctness never
depends on a ring.

## Testing

- `--mode-sweep` (above) and `PLAYER_DUMP_OUT` (the shaded frame,
  headless, works while occluded); both are in `docs/testing.md`.
- Real-CRT calibration: `build/crtcal-render` writes doc 09's patterns as
  BMPs, and the player's `--shader <preset> --calib <dir>` shades them for
  holding against photographs of the rig's tube (doc 09 has the
  protocol).
- Not built yet: golden-image boots to known screens compared pixel-exact
  with shaders off, and a mode-cycling test floppy.
