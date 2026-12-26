# 11. M1 design: `libqemu_embed`, QEMU in-process

The library that puts QEMU inside the player: its shape, the QEMU entry
points it uses, the patches it needs, the audio driver and the hazards.
The API is **v19** (`QEMU_EMBED_API_VERSION` in `embed/libqemu_embed.h`
and `API_VERSION` in the `qemu-embed` crate move together; rebuild the
libraries before the players link). The 3D context provider is doc 12, the
player's display pipeline doc 03. QEMU file:line references were taken
at v9.2.4, before M21 moved to v11.1.2, and have drifted; look things up
by function name.

## Shape

One shared library per target, `libqemu-embed-<target>.{so,dylib,dll}`
(`i386` for the era's machines, `x86_64` for Windows 11, `aarch64` for
Windows 11 on Arm), built by
QEMU's own meson from the per-target static library (which already
excludes `system/main.c`, so there is no `main()`) plus our shim
`embed/libqemu_embed.c`. `prepare-qemu.sh` rsyncs `embed/` into
`qemu/embed/`, like the 3dfx overlay. A stale copy links the player
against an old library (`undefined symbol _qemu_embed_…`;
`qemu-embed/build.rs` warns). The `qemu-embed` crate's bindings are
hand-written: the API is small, `qemu_embed_api_version()` catches
drift, and no libclang is needed.

**One player binary per target, each linking its QEMU.** The era's
`2ksbox-player` links i386; Windows 11's `2ksbox-player-x86_64` is the
same player built with `--features qemu-x86_64` (track M20), and
`2ksbox-player-aarch64` with `--features qemu-aarch64`; the launcher
starts the one a machine needs (`player::player_binary_for`).
Not one player opening its QEMU at run time: patch 63 reserves TCG's
code buffer next to the helpers from a constructor that has to run when
the image loads, before `main()` and anything else fragments the address
space, and a library opened later puts it 8 GiB away on Apple Silicon in
a third of launches, helper-heavy code then 35–45 % slower (doc 22 §5.0).
Tried and reverted in M20 step 3 for that reason.

**Thread contract.** Call `qemu_embed_new`, `_run` and `_destroy` on one
thread. Display callbacks fire on that thread with the BQL held and must
not block. Everything else may come from any thread.

## The API by version

| v | Adds |
|---|---|
| 1 | lifecycle (`new` from a plain `qemu-system` argv, `run`, `destroy`); VM start / pause / reset / powerdown / shutdown / running; 2D display callbacks (`on_switch`, `on_update`, `on_refresh_done`, `on_cursor`, `on_mouse_set`); keyboard qcodes, `atset1_to_qcode`, relative / absolute pointer and buttons, `mouse_is_absolute`, `input_flush` |
| 2 | `set_audio_ring` (the `embed` audiodev) |
| 3 | `set_refresh_ms`, the display refresh pull interval (QEMU's default 30 ms; the player asks ~16) |
| 4 | `on_3d_active`, `on_3d_frame`: qemu-3dfx's frames, copied (doc 12) |
| 5 | Linux zero-copy: `on_3d_dmabuf` offers each ring slot's dma-buf once, `on_3d_frame_ready` names the slot per frame |
| 6 | macOS zero-copy: `on_3d_iosurface` |
| 7 | `socket_to_fd` for the QMP socket on Windows (below) |
| 8 | `pad_state`, `pad_present`: the gamepad (M13); the same bytes feed the gameport |
| 9 | `set_window_size`, `display_follows_window`: the window's size as a monitor's (M20, below) |
| 10 | `setenv`: an environment variable set on the library's C runtime ("The C runtime boundary") |
| 11 | `set_clipboard_cb`, `clipboard_set_text`: the clipboard, text, through QEMU's own (M23, below) |
| 12 | `on_flush`: the updates just delivered were pushed by the device outside a refresh tick (virtio-gpu's `RESOURCE_FLUSH`, the Voodoo 2's end of frame) and complete a frame (M22, below) |
| 13 | `stopped_by_reset`: whether a reset under `-no-reboot` ended the loop, for the player's cold restart of a Windows 11 machine on a Windows host (M20 step 5) |
| 14 | `stopped_by_reset` gone again: QEMU patch 87 made the reset itself work under WHPX, so nothing runs with `-no-reboot` |
| 15 | `set_refresh_rate`: the guest screen's refresh rate in mHz, carried with v9's size into the EDID (M24, below) |
| 16 | `vblank`: a host vertical blank that starts a guest frame, to virtio-gpu's `host-vblank` (QEMU patch 90; M24, below) |
| 17 | `on_scanout_ring`, `on_scanout_slot`: a scanout ring (Windows, track M26; macOS and Linux too since 2026-10-24, no version of its own): a display device asks the player for images on the host's GPU (shared Direct3D 12 resources and their NT handles; on macOS one placement `MTLHeap` each, the `id<MTLHeap>`; on Linux Vulkan images exported as opaque fds, each handle a `d3dpt_exec_ring_fd` pointer), fills them there and shows one by number, through QEMU patch 101's `qemu_scanout_ring` ops, which the library registers |
| 18 | `scanout_hold`: the ring slots the player may still sample (the one on show, one just taken off show until the GPU has finished drawing from it), which the device's frames skip (patch 101's `held`; a frame with every slot held is read back) |
| 19 | `mouse_can_switch`, `mouse_set_relative`: the pointer switch (the player's Machine > Seamless Mouse, 2026-11-27). A machine with the USB tablet keeps its PS/2 mouse, and the library makes the PS/2 one QEMU's current mouse (`qemu_mouse_set`, the HMP's `mouse_set`) while the player wants it, `mouse_is_absolute` saying false; re-asserted before each input drain, since a guest reset makes the tablet take over at its first poll. Back on, the tablet is current again only if it was |

The OpenGL pass-through has no zero-copy slot on Windows; its 3D frames
arrive through `on_3d_frame` (a DXGI shared handle is open, M11). The
Direct3D executor's flips do (v17, M26; doc 15).

## What needs no QEMU changes

- **Lifecycle.** `qemu_init(argc, argv)` → `qemu_main_loop()` →
  `qemu_cleanup()` (`include/system/system.h`) on one
  caller-created thread. `qemu_init` takes the BQL on the calling thread
  (`system/runstate.c:864`, thread-local ownership `system/cpus.c:515`),
  so init and the main loop **must share a thread**. The library always
  appends `-S` and `-display none`, so the guest is paused when init
  returns (otherwise `qmp_cont` runs before displays exist, `vl.c:2751`);
  the player hooks up, then starts the VM.
- **Display.** After init, with the BQL held, the library registers a
  `DisplayChangeListener` on `qemu_console_lookup_default()`
  (`ui/console.c:694`). `dpy_gfx_switch` hands over a new surface, freed
  on return, so never retain it (`ui/console.c:853`). `dpy_gfx_update`
  gives a clamped dirty rect. `dpy_refresh` calls `graphic_hw_update()`,
  the pull that makes the VGA device render; the GUI timer exists only if
  some listener has `dpy_refresh` (`ui/console.c:108-127`). On a machine
  with two adapters (Windows 11 on Arm's `ramfb` and `virtio-gpu-pci`,
  M20) the listener moves, from a bottom half, to the last graphic
  console whose surface is not a placeholder, and back to the default
  when there is none (`embed_live_console`); the move is one more
  `dpy_gfx_switch`, and input follows it.
- **The window's size** (v9). `qemu_embed_set_window_size(w, h, dpi)`
  passes the player window's drawable size in physical pixels to the
  console on show as QEMU's `QemuUIInfo` (`dpy_set_ui_info`, with a
  width and height in millimetres for that DPI): the first size at once,
  later ones after QEMU's one-second settle, and the current one again on
  a console switch. Only an adapter with a `ui_info` hook hears it
  (virtio-gpu); `qemu_embed_display_follows_window` says whether the one
  on show does, and the player then lets the window go below the guest's
  mode. What the guest makes of it is its driver's: viogpudo takes it
  live once its resolution service runs in the guest (`vgpusrv`, which
  the drivers disc's `2ksbox\install.ps1` installs since M24), and only
  when it starts without it.
- **The refresh rate** (v15, track M24). `qemu_embed_set_refresh_rate(mhz)`
  rides in the same `QemuUIInfo` (`refresh_rate`), which virtio-gpu
  writes into the EDID's preferred timing (75 Hz when none is given) and
  announces with a display event. The player sends the rate that divides
  its window's screen's refresh under 90 Hz (`player_core::screen`: 144
  -> 72, 120 -> 60; 60 when the screen's rate is unknown; how each host
  reads it is that module's header), and our viogpudo (patch 02) paces its
  vertical blank at the EDID's rate.
- **The host's vertical blank** (v16, track M24). `qemu_embed_vblank()`
  schedules a bottom half that calls `qemu_host_vblank()`, a notifier
  list in `ui/console.c` (QEMU patch 90), so the library needs no link to
  virtio-gpu. A virtio-gpu with `host-vblank=on` whose guest asked for
  the ticks (our viogpudo, patch 04) sets its event bit and raises the
  config interrupt. The player calls it on every Nth blank of its
  window's screen (`player_core::screen::HostVBlank`, a thread on
  `D3DKMTWaitForVerticalBlankEvent` on Windows, a `CVDisplayLink` on
  macOS, `DRM_IOCTL_WAIT_VBLANK` on Linux).
  `dpy_gfx_check_format` accepts only `x8r8g8b8`, so QEMU shadows
  8/15/16/24 bpp into 32 bpp; 32 bpp modes are zero-copy (the surface
  points into VRAM, `hw/display/vga.c:1637`). All callbacks fire on the
  main-loop thread under the BQL, and registration fires switch + update
  + cursor synchronously.
- **Input.** `qemu_input_event_send_key_qcode`,
  `qemu_input_queue_rel/abs/btn` + `qemu_input_event_sync`
  (`include/ui/input.h`) must run under the BQL and are dropped while
  paused. The library enqueues from any thread and drains in a
  bottom-half (`aio_bh_schedule_oneshot`), one sync per batch. It prints
  `qemu-embed: input:` lines on stderr (drain latency, zero-length
  presses, drops) only when something is off.
  `qemu_input_is_absolute()` plus the mouse-mode notifier say whether the
  guest wants tablet or PS/2 semantics, unless the player switched the
  tablet off (v19, above).
- **The clipboard** (v11, track M23, doc 24 §3). The library is a peer
  of QEMU's clipboard (`ui/clipboard.c`), which `-chardev
  qemu-vdagent,clipboard=on` joins for a guest agent once the agent
  announces its capabilities. Guest text: an update owned by another peer
  is requested if it has no data, and handed to the callback once it
  has (QEMU thread, BQL held). Host text: a new `QemuClipboardInfo` of
  ours with the data attached, from a bottom half. When an agent comes up
  vdagent broadcasts `RESET_SERIAL` and then joins; the library answers
  that, from a bottom half that runs after the join, with a *new* info
  carrying its last text, since vdagent sends the guest a grab only for
  an info that is not the current one. Notifications go out only while
  the VM runs.
- **VM control.** `qemu_system_{vmstop,reset,powerdown,shutdown}_request()`
  are async and thread-safe; `vm_start()` needs the BQL, so it goes
  through a bottom-half.

### QMP

The player (`player-core/src/qmp.rs`) makes a `socketpair(AF_UNIX)` and passes
one end as `-chardev socket,id=qmp0,fd=N -mon chardev=qmp0,mode=control`:
full QMP with events, the monitor on its own iothread, no filesystem path
and no network. The player logs notable events and runs
`PLAYER_QMP_EXEC` once the guest has drawn. Live control from the
launcher is a second monitor the launcher adds (doc 07).

Windows has no `socketpair()`. The player makes a connected pair on
loopback and keeps it only when the accepted peer's address is exactly
the one its own connecting socket was given, which no other process can
hold at the same time. `N` is **not** a `SOCKET`: every socket call in
QEMU's Windows build is an `os-win32.h` wrapper that starts with
`_get_osfhandle(fd)`, so `fd=` indexes the C-runtime descriptor table of
whichever CRT the module links, which the player cannot know. The handle
crosses as a handle and **`qemu_embed_socket_to_fd()` converts it inside
the library**. A raw `SOCKET` is refused at startup as `File descriptor
'N' is not a socket`.

## The C runtime boundary

On Windows the player and the library are two C runtimes apart. The
package's player (`player-mitsuami`) and its QEMU (`build-windows.sh
qemu-msvc`, ADR-026's third amendment) are both MSVC, but each links the
static C runtime, so each module has its own copy. (Until 2026-10-11 a
checkout also had a mingw QEMU, whose `msvcrt.dll` the winit player
shared, hiding any state the two sides happened to share.) Audited 2026-10-02 (when
QEMU was still mingw only), every channel the API or the process
offers:

- **Memory.** Nothing allocated on one side is freed on the other.
  `new` copies `argv` (`g_strdup`) and `destroy` frees the copies; the
  callbacks' pixels and cursor are borrowed for the call; the audio ring
  is the caller's memory and only atomics cross it.
- **Descriptors.** One: QMP's `fd=`, converted in the library
  (`socket_to_fd`, v7, "QMP" above). The dma-buf fds are Linux only.
- **The environment: the hole.** QEMU and our devices read variables
  with their C runtime's `getenv()` (the Direct3D executor did too until
  it moved to MSVC; it now asks the process block), and msvcrt
  answers from a copy it made when the process started. Rust's
  `std::env::set_var` is `SetEnvironmentVariableW` on both Windows
  targets and never reaches that copy (checked: a DLL's `getenv` sees a
  variable inherited at start, not one set after). So every companion
  the player named (`player-core/src/companions.rs`) was invisible to
  QEMU on Windows, already with the `windows-gnu` player. The executor
  and DXVK were saved by `LoadLibrary`'s bare-name search; the SoundFont
  was not, and the packaged player refused every General MIDI machine
  (the Win98 and DOS default) with `mpu401: synth=gm found no
  SoundFont` unless it ran from the package's own folder, where the
  in-tree relative path happened to resolve. **`qemu_embed_setenv`**
  (v10) sets a variable through GLib's `g_setenv` inside the library,
  which on Windows updates its runtime's copy and the process's block.
  The rule: a variable QEMU or anything it loads reads goes through
  `qemu_embed::setenv`; `std::env::set_var` only for what Rust reads.
  An environment given at spawn (the launcher's `DXVK_LOG_PATH`, a
  developer's `D3DPT_EXEC_LIB=`) is inherited by both runtimes and fine.
- **stdio.** QEMU writes its runtime's `stderr`, bound to the process's
  standard handle when that runtime started. The launcher redirects the
  player's at spawn, so both runtimes write `player.log`. A player must
  never redirect its own stderr in-process (`SetStdHandle`, `freopen`):
  QEMU's runtime would not follow. None does.
- **Exit.** `hard_exit` is `std::process::exit` on Windows, so
  `ExitProcess` on either target.
- **Threads.** QEMU's thread is Rust's `std::thread` (`CreateThread`
  either way), and the library is linked at load, never opened later
  (patch 63), so its static TLS is set up as for any thread. But QEMU on
  Windows took a thread it did not create for the process's main thread
  and queued that thread's exit notifiers, `__thread` variables, for
  `atexit`. Ours ends before the process, so at exit QEMU walked freed
  TLS: a segfault in `notifier_list_notify()` from the DLL's onexit table
  in about one exit in twelve, with either player toolchain. **Patch 80**
  runs such a thread's list when it exits (2026-10-03).
- **Types.** Pointers, `int`, fixed-width integers and C `bool` (one
  byte in both compilers), no struct by value and no `long double`;
  function pointers on the Windows x64 convention both use.
- **C++ exceptions** do not cross between the two compilers. None
  crosses this API (it is C, and Rust aborts on a panic at an `extern
  "C"` edge), but one boundary deeper it decides what may move: DXVK
  throws out of `Direct3DCreate9` on a host with no Vulkan device, and
  only an executor built by the same compiler catches it. An MSVC
  executor over the mingw DXVK ended the player there (ADR-026's
  amendment), so the two moved to MSVC together (its second amendment,
  2026-10-04). The executor's C API is the boundary QEMU opens it
  across: nothing it allocates is freed by QEMU, no `FILE *` crosses, and
  it reads the environment from the process block
  (`GetEnvironmentVariableA`, `d3dpt::env`), not from a C runtime's copy.

**Linking across the toolchains.** The mingw build (removed 2026-10-11)
made an import library only as `libqemu-embed-<target>.dll.a`, which `link.exe` does not
look for. So on Windows the bindings import the DLL themselves
(`#[link(kind = "raw-dylib")]` in `qemu-embed/src/lib.rs`): rustc writes
the import table under either toolchain, and no import library is needed
at all. It is still a load-time import, never a run-time open (patch
63). Proved 2026-10-03: the winit player built with
`x86_64-pc-windows-msvc` (UCRT) ran mingw QEMU to the BIOS screen, with
QMP connected through `socket_to_fd` and the General MIDI bank set
through `setenv`, and quit cleanly.

## What needs patches

1. **`010-embed-api.patch`**, meson: `shared_library('qemu-embed-<target>',
   files('embed/libqemu_embed.c'), objects: lib.extract_all_objects(…),
   …)` beside the executable. Linking the objects directly, not through
   the archive, keeps the `type_init` constructors; it needs `-fPIC`
   (`configure-qemu.sh` adds it).
2. **`020-embed-audio.patch`**, the `embed` audiodev. The driver is
   `embed/embedaudio.c`, compiled into the shared library. QEMU needs a
   `qapi/audio.json` enum + union entry, a per-direction case in
   `audio_template.h`, **and a case in `audio/audio.c:
   audio_create_pdos()`**; without that the pdo is NULL and
   `audio_validate_per_direction_opts` segfaults.
3. **Patch 30** puts qemu-3dfx's display entry points behind a provider
   vtable, and the library registers a window-less provider (doc 12).
   Patch 31 makes the native Mesa backend weak so ours overrides it.

## The audio driver and its pacing

The player appends `-audiodev embed,id=embed0,timer-period=5000,
out.frequency=<host rate>,out.channels=2,out.format=f32`; devices attach
with `audiodev=embed0`. QEMU's mixer writes interleaved PCM straight into
the caller's ring (`get_buffer_out` / `put_buffer_out`), and cpal drains
it (doc 07). The header of `embed/embedaudio.c` has the full argument,
including the two earlier designs that failed. The rules:

- **The guest is drained at its own clock's pace, never in a burst.**
  QEMU's sb16 and AC97 move the guest's DMA exactly as far as the mixer
  drains it, so a burst moves the play cursor past what the guest's
  driver has written. That was the crackle (`tools/audio-glitch-test.py`).
- **A stalled main loop is paid back gradually.** A 3D swap under the
  big lock is repaid over the following ticks, at most three ticks'
  worth between two (15 ms at `timer-period=5000`), with up to 100 ms
  owed.
- **A ±25/10 % rate correction holds the ring's minimum** over a quarter
  second at `out.buffer-length` (default 40 ms, the player's
  `PLAYER_AUDIO_MS`), the cushion under whatever period the host device
  drains in. The player starts a stream once the ring holds a period
  plus the cushion.
- **The ring is f32.** QEMU's mixer sums every voice at full scale; its
  s16 conversion saturates the sum and its float one does not, so the
  player limits instead of clipping.

## Hazards

- `qemu_init` errors are `error_fatal` → `exit(1)`, so validate the
  configuration before calling.
- `os_setup_signal_handling()` installs SIGINT/SIGHUP/SIGTERM handlers
  process-wide (`os-posix.c:57`); the player's signals are QEMU's for the
  life of the process.
- `qemu_cleanup` is incomplete (`runstate.c:929` TODO), so it is **one VM
  per process lifetime**, which matches the launcher/player split (doc
  02). Never exit the process while the QEMU thread is alive: QEMU's
  atexit handlers race `qemu_cleanup`. The player joins the thread and
  returns from `main` (headless paths use `_exit`). A guest power-off
  while the UI still holds the handle goes through a stop/release
  handshake.
- qemu-3dfx's `graphic_hw_passthrough()` makes `graphic_hw_update` skip
  the device while 3D is active (`ui/console.c:147-152`). Upstream then
  renders into QEMU's SDL2 window and refuses to activate without one;
  patch 30's provider replaces it, and QEMU is built `--disable-sdl`.

### A QEMU that does not shut down (2026-12-26, user)

The player joins the QEMU thread for 15 s and then exits without
`qemu_cleanup` (`Session::join`). On the user's PC that lost a whole
MS-DOS 6 install: qcow2 keeps its L2 tables in memory until the guest
flushes its disk, and DOS never does, so the image held the data with
nothing pointing at it. Two things since:

- **The disks are saved every 5 s** while the guest runs
  (`disk_save_tick`, a real-time timer on the main loop): a
  `blk_aio_flush` of every writable drive, as the guest's own FLUSH CACHE
  would be. It is a coroutine, so nothing waits for it, and a disk with
  nothing new costs nothing. A hang, a crash or a killed player now costs
  a few seconds of writes. `QEMU_EMBED_SAVE_MS` sets the period (0: off).
- **The player logs every thread's stack** before it gives up
  (`player-core/src/stacks.rs`), so the log says what QEMU was stuck on.
  Function names come from the build's PDB on Windows; elsewhere, and in a
  package, look `module+offset` up in the same build's symbols.

What hung that day is not known: the log has the 15 s line alone, and
closing a DOS machine again and again did not repeat it. `disk-save`
checks both halves (`QEMU_EMBED_HANG_CLOSE=1` is its hang).

## Player side

`player-core/src/qemu_vm.rs` spawns the QEMU thread, copies dirty rects into
a shared staging frame under the callback (recording the changed
rectangle, so a publish copies and the render thread uploads only that;
a tick with no change copies nothing) and publishes it on
`on_refresh_done`, or at once on `on_flush` (v12) when the device pushed
the update itself: the library marks updates made inside its own
`dpy_refresh` (a VGA scan) as the tick's and any other as a flush. A
device that flushes (virtio-gpu, the Voodoo 2) is then shown at its own
frame boundaries, not the tick's. The tick alone held a Windows 11 on Arm
desktop to ~44 frames a second whatever the guest drew: QEMU's
`gui_update` re-arms its timer after the refresh's own work (the
full-frame copy), so a 16 ms interval ran at ~22 ms. While 3D is active, the VGA surface is shown only
once 3D frames stop and the guest has drawn on it. 3D frames arrive as a
copy or a ring slot index: the OpenGL pass-through's own ring
(`dmabuf.rs`, `iosurface.rs`) or the scanout ring the player makes for
the Direct3D executor (`d3d12ring.rs`, `metalring.rs`, `vkring.rs`; v17,
v18; doc 03 "3D and the pipeline"). Keyboard and
mouse go from the window (`player-core/src/input.rs`) through
`qemu_embed_key` / `mouse_*` and one
`input_flush` per batch; the pad goes through `pad_state` once per
published frame. The rest of the player is doc 03 and doc 07.
