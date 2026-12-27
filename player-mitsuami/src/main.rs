//! The player (doc 02) in a mitsuami window (track M22): one running
//! machine per process, its picture on a `GpuSurface`, and the platform's
//! own menus over it (with the machine's CD drive, `discs.rs`, and its
//! shader profile, `shaders.rs`, when the launcher names the machine).
//! Everything but the window is `player-core`'s: the QEMU thread, the
//! picture and its CRT chain, audio, gamepads, the keys the guest holds,
//! the command line.
//!
//! What the surface gives this player: the keyboard grab (the host's
//! shortcuts to the guest), the pointer lock with raw motion, the guest's
//! cursor as the surface's, keys a host keymap moved read as the host
//! reads them, full screen and the minimum size capped at the screen. The
//! close question is the platform's alert.
//!
//! The picture is drawn on a thread of its own when QEMU publishes
//! (`render.rs`), so its wait for the screen is never the UI thread's; the
//! UI thread hears of each draw (`wake.rs`) for the cursor, the pads and
//! the window's floor. The surface is a
//! desync Wayland subsurface on GTK, presented to in Mailbox: the spike
//! (`track/player-gtk-spike`) measured that route at the latency of a
//! winit window (the first player's), where GTK's own offload waited a refresh for its frame clock.
//!
//! It is **not** in the root workspace, like `launcher-mitsuami`: build it
//! from this directory, so the root `cargo build` never needs GTK.

mod discs;
mod floppy;
mod render;
mod shaders;
mod wake;
mod watch;

use mitsuami::core::{CurrentWindow, Placement, Point, Ui, WindowFrame};
use mitsuami::prelude::*;
use player_core::cursor_shape::{self, CursorKind};
use player_core::qemu_vm::CursorImage;
use launcher_core::window_state::{Keeper, WindowState};
use player_core::{Gpu, Input, MinSize, Qemu, Session};
use render::Render;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The machine and its picture. Kept out of the reactive graph: nothing
/// here is shown by a widget, and the draw runs on every published frame.
struct Player {
    args: player_core::Args,
    /// The picture's thread, which owns the `Gpu` (`render.rs`).
    render: Option<Render>,
    /// Shared with the render thread, which draws it: held only briefly
    /// here.
    session: Option<Arc<Mutex<Session>>>,
    /// The machine's handle while it may be called, kept here so input
    /// never waits for the session's lock.
    vm: Option<Qemu>,
    input: Input,
    /// The surface's scale: its pixels per point.
    scale: f32,
    /// The pointer is over the guest's image, not the bars around it.
    pointer_inside: bool,
    /// The guest's hardware cursor (the d3dpt-vga driver, doc 15), the
    /// sequence number it came with, it as the surface's cursor, and the
    /// picture's zoom and the surface's scale it was made at.
    guest_shape: Option<Arc<CursorImage>>,
    guest_cursor_seq: u64,
    guest_cursor: Option<Cursor>,
    guest_cursor_fit: (u32, f32),
    /// What the surface's cursor was last set to.
    cursor_applied: HostCursor,
    /// Raw moves have come while locked: `Motion` is then ignored, or the
    /// guest would get each move twice.
    raw_motion: bool,
    /// The part of the relative motion not yet sent: the guest takes whole
    /// counts, and raw motion can come in fractions (Wayland's relative
    /// pointer), so rounding each move would lose every slow one.
    motion_rest: (f32, f32),
    /// The close question is up.
    asking: bool,
    /// The window, for sizing it to the picture (`fit_window`).
    window: Option<(Ui, NodeId)>,
    /// The window's frame on its way to `--window-state`
    /// (`remember_frame`).
    frame: Option<Keeper>,
    /// The surface, for the refresh rate of the screen it is on
    /// (`tell_refresh`), and the guest's rate last told (mHz).
    surface: Option<SurfaceHandle>,
    guest_mhz: u32,
    /// The host screen's vertical blank, ticking the guest's (step 4 B).
    vblank: Option<player_core::screen::HostVBlank>,
}

#[derive(Default, PartialEq, Clone, Copy)]
enum HostCursor {
    #[default]
    Default,
    Hidden,
    /// the guest's shape of this sequence number, at this zoom and
    /// surface scale
    Guest(u64, (u32, f32)),
}

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Player) -> R) -> Option<R> {
    PLAYER.with(|p| p.borrow_mut().as_mut().map(f))
}

fn vm() -> Option<Qemu> {
    with(|p| p.vm).flatten()
}

/// The session, locked for `f`.
fn session<R>(p: &Player, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    p.session.as_ref().map(|s| f(&mut s.lock().unwrap()))
}

/// The window's signals: what the platform shows, and what it changes back
/// (the lock and the grab end when the window stops being the active one).
#[derive(Clone, Copy)]
struct Window_ {
    open: Signal<bool>,
    full: Signal<bool>,
    min: Signal<Size>,
    /// the pointer is locked to the surface (a relative mouse)
    locked: Signal<bool>,
    /// the keyboard is grabbed: the host's shortcuts go to the guest
    grabbed: Signal<bool>,
    /// the user wants that (Ctrl+Alt+K turns it off and on); the platform
    /// ends the grab on every focus loss, and the next key or click takes
    /// it again
    want_grab: Signal<bool>,
    /// Machine > Seamless Mouse: the USB tablet, or (off) the PS/2 mouse
    /// taken on a click, switched while the machine runs (embed v19);
    /// `switchable` when the machine has both
    seamless: Signal<bool>,
    switchable: Signal<bool>,
    cursor: Signal<Cursor>,
    paused: Signal<bool>,
    /// View > Scale: the picture held at a whole scale, in the screen's
    /// real pixels per scanline (every scale the largest fit can land on),
    /// or `None` for the largest that fits
    scale: Signal<Option<u32>>,
    /// the surface's pixels per point: the Scale menu lists as many real
    /// scales as 4 points per scanline takes (8 on a Retina screen)
    backing: Signal<f32>,
    /// there is a picture to fit the window to: a GPU, and a guest that
    /// doesn't take the window's size; kept by `draw`, since neither is a
    /// signal the menu could follow
    fits: Signal<bool>,
    /// the window's restored frame and whether it's maximized, which the
    /// platform keeps and the machine's `--window-state` remembers
    frame: Signal<Option<WindowFrame>>,
    maximized: Signal<bool>,
    /// View > Performance: the overlay (`player_core::perf`)
    perf: Signal<bool>,
}

fn main() {
    // On a PC where WinUI killed the launcher, the Win32 controls.
    launcher_core::toolkit::follow();
    let args = player_core::startup();
    let guest = !args.qemu.is_empty() && args.sweep.is_none() && args.calib.is_none();
    let frame = args.window_state.clone().map(Keeper::new);
    PLAYER.with(|p| {
        *p.borrow_mut() = Some(Player {
            args,
            render: None,
            session: None,
            vm: None,
            input: Input::default(),
            scale: 1.0,
            pointer_inside: false,
            guest_shape: None,
            guest_cursor_seq: 0,
            guest_cursor: None,
            guest_cursor_fit: (0, 0.0),
            cursor_applied: HostCursor::Default,
            raw_motion: false,
            motion_rest: (0.0, 0.0),
            asking: false,
            window: None,
            frame,
            surface: None,
            guest_mhz: 0,
            vblank: None,
        })
    });
    // The launcher's identity: a compositor matches the player's window to
    // 2ksbox's desktop entry and icon by it. mitsuami makes no
    // single-instance application of it, so players run side by side.
    // The picture is the launcher's: no plate but on macOS.
    #[cfg(not(target_os = "macos"))]
    let icon = include_bytes!("../../packaging/icon/2ksbox-256.png");
    #[cfg(target_os = "macos")]
    let icon = include_bytes!("../../packaging/icon/macos/2ksbox-256.png");
    // The menu bar in the title bar, rather than on a row of its own that
    // the picture sits under (user, 2026-10-08), at its start, before the
    // title (user, 2026-10-09).
    // ... and in full screen the menus drop over the picture while the
    // released pointer is at the top edge (user, 2026-10-08).
    #[cfg(windows)]
    {
        use mitsuami::winui::{FullScreenMenuBar, MenuBarPlace, set_full_screen_menu_bar, set_menu_bar_place};
        set_menu_bar_place(MenuBarPlace::InTitleBarStart);
        set_full_screen_menu_bar(FullScreenMenuBar::AtTopEdge);
    }
    App::new()
        .id(launcher_core::paths::app_id())
        .name("2ksbox")
        .icon(AppIcon::bytes(icon.as_slice()))
        .open(move || player_window(guest))
        .run();
    // The window is gone: QEMU's thread must finish `qemu_cleanup` before
    // the process exits (CLAUDE.md). The device is never dropped: the
    // reactive runtime is gone with the window, and wgpu's teardown at
    // exit has nothing to give back to a process that is ending.
    let status = PLAYER
        .with(|p| p.borrow_mut().take())
        .map(|mut p| {
            std::mem::forget(p.render.as_mut().and_then(Render::stop));
            // the host-vblank thread stops before the VM it ticks is freed
            p.vblank = None;
            session(&p, Session::join).unwrap_or(0)
        })
        .unwrap_or(0);
    // QEMU's atexit handlers run here, after its thread has completed
    // qemu_cleanup.
    std::process::exit(status);
}

fn player_window(guest: bool) -> Window {
    let w = Window_ {
        open: signal(true),
        full: signal(false),
        min: signal(Size::new(320.0, 240.0)),
        locked: signal(false),
        grabbed: signal(false),
        want_grab: signal(guest && player_core::keyboard_capture_at_start()),
        seamless: signal(true),
        switchable: signal(false),
        cursor: signal(Cursor::Default),
        paused: signal(false),
        scale: signal(None),
        backing: signal(1.0),
        fits: signal(false),
        frame: signal(None),
        maximized: signal(false),
        perf: signal(guest && player_core::perf::at_start()),
    };
    let title = move || {
        let mut notes = Vec::new();
        if w.locked.get() {
            notes.push(format!("{} releases the mouse", keys('G', false)));
        }
        if guest && !w.want_grab.get() {
            notes.push(format!("{} sends shortcuts to the guest", keys('K', false)));
        }
        let mut title = String::from("2ksbox player");
        if !notes.is_empty() {
            title.push_str(&format!(" ({})", notes.join(", ")));
        }
        title
    };
    // The machine's window as it was left (M22), else 1280x960 points in
    // the middle of the screen, not a step further down Windows' cascade
    // each time (user, 2026-10-08).
    let remembered = with(|p| p.frame.as_ref().and_then(Keeper::load)).flatten();
    w.frame.set(remembered.map(|s| WindowFrame {
        position: s.position.map(|(x, y)| Point::new(x, y)),
        size: Size::new(s.size.0, s.size.1),
    }));
    w.maximized.set(remembered.is_some_and(|s| s.maximized));
    match remembered {
        Some(s) => eprintln!(
            "[window] opens at {}x{} points{}{} (remembered)",
            s.size.0,
            s.size.1,
            s.position.map_or(String::new(), |(x, y)| format!(" at {x},{y}")),
            if s.maximized { ", maximized" } else { "" },
        ),
        None => eprintln!("[window] opens at 1280x960 points"),
    }
    Window::new(title)
        .size(Size::new(1280.0, 960.0))
        .placement(Placement::Centred)
        .frame(w.frame)
        .maximized(w.maximized)
        .min_size(w.min)
        .full_screen(w.full)
        .open(w.open)
        .on_close_request(move || close_request(w))
        .content(move || content(w, guest))
}

fn content(w: Window_, guest: bool) -> impl View {
    let ui = inject::<Ui>().expect("a window's content");
    if let Some(CurrentWindow(id)) = inject::<CurrentWindow>() {
        with(|p| p.window = Some((ui.clone(), id)));
    }
    // The frame the platform keeps, remembered as the user leaves it.
    {
        let ui = ui.clone();
        effect(move || {
            let (frame, maximized) = (w.frame.get(), w.maximized.get());
            with(|p| remember_frame(p, &ui, frame, maximized));
        });
    }
    // the machine's drives and shader profile, when the launcher named the
    // machine
    let machine = with(|p| p.args.machine.clone()).flatten();
    let (discs, tray) = machine.clone().map(discs::Discs::open).unzip();
    let floppy = machine.clone().and_then(floppy::FloppyDrive::open);
    let shaders = machine.map(shaders::Shaders::open);
    set_menu(menus(w, guest, discs, floppy, shaders));
    // The wake: everything that follows a publish, on the UI thread.
    let wake = Arc::new(wake::Wake::default());
    {
        let wake = wake.clone();
        spawn_local(async move {
            loop {
                wake.next().await;
                on_wake(w);
            }
        });
    }
    // The keyboard grab follows the user's wish; the platform ending it
    // leaves the wish alone.
    effect(move || {
        let want = w.want_grab.get();
        if w.grabbed.get_untracked() != want {
            w.grabbed.set(want);
        }
    });
    // Seamless Mouse switched: the tablet set aside or current again. A
    // lock the PS/2 mouse took ends with it.
    effect(move || {
        let seamless = w.seamless.get();
        if let Some(vm) = vm().filter(|v| v.mouse_can_switch()) {
            vm.mouse_set_relative(!seamless);
            if seamless && w.locked.get_untracked() {
                w.locked.set(false);
            }
            apply_cursor(w);
        }
    });
    // A lock ended (by the platform, or Ctrl+Alt+G): the pointer is the
    // host's again, with the right shape.
    // And the frame carries the guest's cursor only while locked.
    effect(move || {
        let locked = w.locked.get();
        with(|p| p.render.as_ref().map(|r| r.set_locked(locked)));
        apply_cursor(w);
    });
    let ready = move |handle: SurfaceHandle| {
        let size = handle.size();
        // On Windows the surface is a child window of the XAML window, and
        // frames Vulkan presents there never show (acquired and presented
        // without an error, the window empty); Direct3D 12's do.
        let backends = cfg!(windows).then_some(player_core::wgpu::Backends::DX12);
        // No GPU for this window is the end of the run, said in a line the
        // launcher reads back from player.log (`machines::player_error`).
        // QEMU hasn't started, so exiting here races nothing; a panic
        // would abort inside the toolkit's callback and read as a crash.
        let mut gpu = match Gpu::with_backends(handle.clone(), (size.width.max(1), size.height.max(1)), backends) {
            Ok(gpu) => gpu,
            Err(why) => {
                eprintln!("{}Couldn't draw the window: {why}.", launcher_core::player::ERROR_PREFIX);
                std::process::exit(1);
            }
        };
        let shared = render::Shared::new(wake.notifier());
        with(|p| {
            p.input = Input::new(p.args.pad_mode);
            p.scale = if size.scale > 0.0 { size.scale } else { 1.0 };
            w.backing.set(p.scale);
            let session = Session::start(&p.args, &mut gpu, Some(shared.notifier()));
            // The test pattern at 60 Hz; the sweep and the calibration as
            // fast as they go (each step exits the process when it is done).
            let period = session
                .animates()
                .then(|| Duration::from_millis(if session.offscreen() { 1 } else { 16 }));
            session.tell_window_size(&gpu, (size.width, size.height), p.scale as f64);
            gpu.set_overlay_scale(p.scale as f64);
            p.vm = session.vm();
            // the Disc menu follows the tray, whoever moved it
            if let (Some(qmp), Some(tray)) = (session.qmp(), tray.clone()) {
                qmp.on_event(move |event| {
                    if event["event"] == "DEVICE_TRAY_MOVED" {
                        tray();
                    }
                });
            }
            let session = Arc::new(Mutex::new(session));
            let render = Render::start(shared, gpu, session.clone(), period);
            // what the scale's and the lock's effects set before there was
            // a thread to tell
            render.set_fixed_scale(w.scale.get_untracked());
            render.set_locked(w.locked.get_untracked());
            render.draw();
            p.render = Some(render);
            p.session = Some(session);
            p.surface = Some(handle.clone());
            tell_refresh(p);
        });
        // The screen's rate again every two seconds: a window dragged to
        // another screen is not resized
        let checker = ui.clone();
        ui.spawn_local(async move {
            loop {
                checker.sleep(Duration::from_secs(2)).await;
                with(tell_refresh);
            }
        });
        if w.want_grab.get_untracked() {
            w.grabbed.set(true);
        }
        // the machine starts on its tablet (Seamless Mouse is on)
        if vm().is_some_and(|v| v.mouse_can_switch()) {
            w.switchable.set(true);
        }
    };
    let resized = move |size: SurfaceSize| {
        if std::env::var_os("PLAYER_SURFACE_LOG").is_some() {
            eprintln!("[surface] {}x{} at {}x", size.width, size.height, size.scale);
        }
        let backing = if size.scale > 0.0 { size.scale } else { 1.0 };
        if w.backing.get_untracked() != backing {
            w.backing.set(backing);
        }
        with(|p| {
            p.scale = backing;
            // drawn at the new size before this returns, never the old
            // frame stretched
            if let Some(render) = &p.render {
                render.resize(size.width, size.height, p.scale as f64);
            }
            tell_refresh(p);
        });
    };
    view! {
        <Column grow=1.0>
            <GpuSurface label="Machine" grow=1.0 @ready=ready @resize=resized
                @input=move |input| on_input(w, input)
                pointer_lock=w.locked keyboard_grab=w.grabbed cursor=w.cursor/>
        </Column>
    }
}

/// The window's frame, written to the machine's `--window-state` file
/// when it is the user's (`Keeper`).
fn remember_frame(p: &mut Player, ui: &Ui, frame: Option<WindowFrame>, maximized: bool) {
    let (Some(keeper), Some(frame)) = (p.frame.as_mut(), frame) else { return };
    let state = WindowState {
        position: frame.position.map(|pt| (pt.x, pt.y)),
        size: (frame.size.width, frame.size.height),
        maximized,
    };
    if !keeper.changed(state) {
        return;
    }
    let waiter = ui.clone();
    ui.spawn_local(async move {
        waiter.sleep(Keeper::SETTLE).await;
        with(|p| p.frame.as_mut().map(Keeper::settled));
    });
}

/// The menu bar. The window takes its chords first, and while the
/// keyboard is grabbed they reach the surface, which answers the same ones
/// (`chord`).
fn menus(
    w: Window_,
    guest: bool,
    discs: Option<discs::Discs>,
    floppy: Option<floppy::FloppyDrive>,
    shaders: Option<shaders::Shaders>,
) -> MenuBar {
    let primary_alt = |c: char| Shortcut::primary(Key::Char(c)).alt();
    // AppKit puts its own Enter Full Screen (Ctrl+Cmd+F) in a menu named
    // View, and mitsuami keeps `w.full` in step with it, so a second item
    // there would only repeat it; the grabbed chord still toggles it.
    let mut view = Menu::new("View");
    if !cfg!(target_os = "macos") {
        view = view
            .item(MenuItem::new("Full Screen").bind(w.full).shortcut(primary_alt('f').shift()))
            .separator();
    }
    // Nothing to fit while the guest takes the window's size (the
    // picture is the window), nor in full screen.
    let sized = move || !w.full.get() && w.fits.get();
    // Every whole scale in the screen's real pixels, the ones the largest
    // fit lands on: 1x is one pixel per scanline on any screen, and a
    // Retina screen lists up to 8x (4 points per scanline).
    let scale = Menu::new("Scale")
        .item(
            MenuItem::new("Largest That Fits")
                .radio((w.scale, None))
                .shortcut(primary_alt('0')),
        )
        .children_with(move || {
            let backing = w.backing.get();
            (1..=((4.0 * backing).round() as u32).max(4))
                .map(|n| {
                    let key = char::from_digit(n, 10).filter(|_| n <= 4);
                    MenuItem::new(format!("{n}x"))
                        .radio((w.scale, Some(n)))
                        .shortcut(key.map(primary_alt))
                })
                .collect::<Vec<_>>()
        });
    // Asked of the session each time, and drawn at once: a guest that
    // draws nothing wakes nobody.
    effect(move || {
        let on = w.perf.get();
        with(|p| {
            if let Some(meter) = session(p, |s| s.perf()).flatten() {
                meter.set_on(on);
                p.render.as_ref().map(Render::draw);
            }
        });
    });
    // A scale chosen is the picture's, whatever the window's size: what
    // overflows the window is cropped. Fit Window to Picture is the way
    // to the window around it.
    effect(move || {
        let held = w.scale.get();
        with(|p| p.render.as_ref().map(|r| r.set_fixed_scale(held)));
    });
    view = view
        .submenu(scale)
        // the machine's shader profile, a swap (`shaders.rs`)
        .children(shaders.map(shaders::Shaders::menu))
        .item(
            MenuItem::new("Fit Window to Picture")
                .enabled(sized)
                .shortcut(primary_alt('0').shift())
                .on_select(move || fit_window(w)),
        )
        .separator();
    let mut machine = Menu::new("Machine")
        // Its chord (`chord`) holds Ctrl+Alt+Del for as long as D is; the
        // menu's shortcut, which the window takes first while the keyboard
        // isn't grabbed, taps it, as the item does (user, 2026-10-08).
        .item(
            MenuItem::new("Send Ctrl+Alt+Del")
                .shortcut(primary_alt('d').shift())
                .on_select(send_ctrl_alt_del),
        )
        .item(MenuItem::new("Send Shortcuts to Guest").bind(w.want_grab).shortcut(primary_alt('k')))
        .item(
            MenuItem::new("Seamless Mouse")
                .bind(w.seamless)
                .enabled(move || w.switchable.get())
                .shortcut(primary_alt('m')),
        )
        .item(
            MenuItem::new("Release Mouse")
                .enabled(move || w.locked.get())
                .shortcut(primary_alt('g'))
                .on_select(move || w.locked.set(false)),
        )
        .separator();
    // Machine > Disc and Machine > Floppy, the machine's drives (user,
    // 2026-10-20 and 2026-12-26); none for a player run with no machine,
    // and no Floppy for a machine without that drive.
    if let Some(discs) = discs {
        machine = machine.submenu(discs.menu());
        if let Some(floppy) = floppy {
            machine = machine.submenu(floppy.menu());
        }
        machine = machine.separator();
    }
    MenuBar::new()
        .menu(
            machine
                .item(
                    MenuItem::new("Pause")
                        .checked(move || w.paused.get())
                        .shortcut(primary_alt('p').shift())
                        .on_select(move || toggle_pause(w)),
                )
                .item(MenuItem::new("Reset").on_select(move || {
                    if let Some(vm) = vm() {
                        // the embed library runs a paused machine after its reset
                        vm.vm_reset();
                        w.paused.set(false);
                    }
                }))
                .item(MenuItem::new("Power Button").on_select(|| {
                    if let Some(vm) = vm() {
                        vm.vm_powerdown();
                    }
                }))
                .separator()
                .item(
                    MenuItem::new("Close")
                        .role(MenuRole::Quit)
                        .shortcut(Shortcut::primary(Key::Char('q')))
                        .on_select(move || close_request(w)),
                ),
        )
        .menu(
            view.item(
                MenuItem::new("Performance")
                    .bind(w.perf)
                    .enabled(move || guest)
                    .shortcut(primary_alt('p')),
            )
            .separator()
            .item(MenuItem::new("Save Screenshot").shortcut(primary_alt('s')).on_select(|| {
                    with(|p| p.render.as_ref().map(Render::screenshot));
                }))
                .item(MenuItem::new("Save Screenshot as Shown").shortcut(primary_alt('s').shift()).on_select(|| {
                    with(|p| p.render.as_ref().map(Render::window_shot));
                })),
        )
}

/// Pause the guest, or let a paused one run again.
/// Pausing lets go of the mouse, and a click doesn't take it again until
/// the guest runs.
fn toggle_pause(w: Window_) {
    let Some(vm) = vm() else { return };
    let pause = !w.paused.get_untracked();
    if pause {
        w.locked.set(false);
        vm.vm_pause();
    } else {
        vm.vm_start();
    }
    w.paused.set(pause);
}

/// Whether the platform's primary modifier is held: Command on macOS,
/// Ctrl elsewhere, as `Shortcut::primary` means it in the menus.
fn primary(m: Modifiers) -> bool {
    if cfg!(target_os = "macos") { m.meta } else { m.control }
}

/// A player chord as the platform writes it, for the title's notes:
/// "⌥⌘G" (with Shift "⌥⇧⌘G") on macOS, "Ctrl+Alt+G" elsewhere; the
/// menus show the same chords the platform's own way.
fn keys(key: char, shift: bool) -> String {
    if cfg!(target_os = "macos") {
        format!("⌥{}⌘{key}", if shift { "⇧" } else { "" })
    } else {
        format!("Ctrl+Alt+{}{key}", if shift { "Shift+" } else { "" })
    }
}

/// Ctrl+Alt+Del from the menu: nothing is held, so the chord presses the
/// modifiers too, and lets go a tenth of a second later rather than in the
/// same instant, which a guest can miss.
fn send_ctrl_alt_del() {
    let vm = vm();
    with(|p| p.input.ctrl_alt_del(vm, true));
    spawn_local(async move {
        sleep(Duration::from_millis(100)).await;
        let vm = self::vm();
        with(|p| p.input.ctrl_alt_del(vm, false));
    });
}

/// A close: the window's close button, Alt+F4, or the menu's Close (and
/// its shortcut). Each asks first when the guest has drawn something to
/// lose (user, 2026-10-07: the title bar's button too, which once closed
/// at once).
fn close_request(w: Window_) {
    let Some((can_lose, asking)) = with(|p| {
        let can_lose = p.render.as_ref().is_some_and(|r| r.view().has_frame()) && p.vm.is_some();
        (can_lose, p.asking)
    }) else {
        return;
    };
    if asking {
        return;
    }
    if !can_lose {
        close(w);
        return;
    }
    // Nothing reaches the guest while the question is up: the lock let
    // go, the keys it holds (the Alt of Alt+F4) lifted.
    w.locked.set(false);
    let vm = vm();
    with(|p| {
        p.asking = true;
        p.input.lift_all(vm);
    });
    let (Some(ui), window) = (inject::<Ui>(), inject::<CurrentWindow>().map(|CurrentWindow(id)| id)) else {
        close(w);
        return;
    };
    let alert = Alert::new(player_core::CLOSE_QUESTION)
        .message(player_core::CLOSE_DETAIL)
        .style(AlertStyle::Warning)
        .button("Cancel")
        // the guest's unsaved work goes with it
        .destructive_button("Close");
    let asker = ui.clone();
    ui.spawn_local(async move {
        let answer = asker.alert(window, alert).await;
        with(|p| p.asking = false);
        if answer == 1 {
            close(w);
        }
    });
}

/// The Shader menu's choice on the picture: a preset and its parameters,
/// or none.
fn set_shader(shader: Option<(std::path::PathBuf, Vec<(String, f32)>)>) {
    with(|p| p.render.as_ref().map(|r| r.set_shader(shader)));
}

/// Something the user asked for that did not happen (a disc that would
/// not go in): the platform's alert over the window.
fn report(title: &str, detail: String) {
    eprintln!("[player] {title}: {detail}");
    let Some((ui, window)) = with(|p| p.window.clone()).flatten() else { return };
    let alert = Alert::new(title).message(detail).style(AlertStyle::Warning).button("OK");
    let asker = ui.clone();
    ui.spawn_local(async move {
        asker.alert(Some(window), alert).await;
    });
}

/// Pull the plug and close the window; `main` then joins QEMU's thread.
fn close(w: Window_) {
    with(|p| {
        p.vm = None;
        session(p, Session::shut_down);
    });
    leave(w);
}

/// No more frames, then no more window: the render thread is done with
/// the surface before the window that holds it goes.
fn leave(w: Window_) {
    let render = with(|p| p.render.take()).flatten();
    if let Some(mut render) = render {
        std::mem::forget(render.stop());
    }
    w.open.set(false);
}

/// The render thread drew: a frame QEMU published, the guest's cursor
/// changed, or the picture moved.
fn on_wake(w: Window_) {
    let Some(Some((stopped, view, min, scale))) = with(|p| {
        let render = p.render.as_ref()?;
        let told = (render.stopped(), render.view(), render.take_min_size(), p.scale);
        if !told.0 {
            if let Some(session) = &p.session {
                p.input.poll_pads(&session.lock().unwrap());
            }
        }
        Some(told)
    }) else {
        return;
    };
    // QEMU's main loop returned (guest power-off, `quit`): stop touching
    // the handle and leave; `main` joins it.
    if stopped {
        with(|p| p.vm = None);
        leave(w);
        return;
    }
    if let Some(e) = with(|p| p.render.as_ref().and_then(Render::take_shader_error)).flatten() {
        report("The shader did not load", e);
    }
    update_guest_cursor(w);
    let fits = !view.follows_window;
    if w.fits.get_untracked() != fits {
        w.fits.set(fits);
    }
    // What the picture wants of the window's size; mitsuami caps it at the
    // screen and grows a window smaller than it.
    if let Some(min) = min {
        let size = match min {
            MinSize::Logical(width, height) => Size::new(width as f32, height as f32),
            MinSize::Physical(width, height) => Size::new(width as f32 / scale, height as f32 / scale),
        };
        w.min.set(size);
    }
}

/// Milliseconds since the first call, for the input log.
fn t_ms() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// The refresh rate of the screen the window is on, as the guest's
/// vertical blank should keep it (track M24, `player_core::screen`): told
/// to QEMU, and logged, when it changes. And that screen's own vertical
/// blank, every Nth of which starts a guest frame (step 4 B;
/// `PLAYER_HOST_VBLANK=0` leaves the guest its timer, the A/B).
fn tell_refresh(p: &mut Player) {
    let (Some(surface), Some(session)) = (p.surface.as_ref(), p.session.as_ref()) else { return };
    let host = player_core::screen::refresh_mhz(surface);
    if p.vblank.is_none() && std::env::var("PLAYER_HOST_VBLANK").as_deref() != Ok("0") {
        p.vblank = p.vm.map(player_core::screen::HostVBlank::start);
    }
    if let Some(v) = &p.vblank {
        v.follow(surface, player_core::screen::divisor(host));
    }
    if player_core::screen::guest_refresh_mhz(host) == p.guest_mhz {
        return;
    }
    p.guest_mhz = session.lock().unwrap().tell_screen_refresh(host);
    let hz = |m: u32| format!("{}.{:03}", m / 1000, m % 1000);
    match host {
        Some(h) => eprintln!("[display] host screen at {} Hz: the guest's blank at {} Hz", hz(h), hz(p.guest_mhz)),
        None => eprintln!("[display] host screen's rate unknown: the guest's blank at {} Hz", hz(p.guest_mhz)),
    }
}

/// Size the window's content to the picture with no bars around it: at
/// the scale it is held to, or the one on show. Not in full screen, and
/// not while the guest takes the window's size (the picture is the
/// window then).
fn fit_window(w: Window_) {
    if w.full.get_untracked() {
        return;
    }
    let ask = with(|p| {
        let (pw, ph) = p.render.as_ref()?.view().picture_px?;
        let (ui, window) = p.window.clone()?;
        Some((ui, window, Size::new(pw as f32 / p.scale, ph as f32 / p.scale)))
    })
    .flatten();
    if let Some((ui, window, size)) = ask {
        ui.set_window_size(window, size);
    }
}

/// The host pointer sits exactly where the guest's cursor is only with an
/// absolute device (the USB tablet) and no lock: then the guest's shape
/// can be the host cursor. Otherwise (a relative mouse, PS/2, locked or
/// not) the sprite is composited into the frame.
fn host_cursor_possible(w: Window_) -> bool {
    !w.locked.get_untracked() && vm().is_some_and(|v| v.mouse_is_absolute())
}

/// Pick up a new guest cursor shape (a define or a clear), and look again
/// when the picture's zoom or the surface's scale moved.
fn update_guest_cursor(w: Window_) {
    let changed = with(|p| {
        let seq = p.guest_cursor_seq;
        let newer = session(p, |s| s.display().and_then(|d| d.cursor_if_newer(seq))).flatten();
        let mut changed = false;
        if let Some((seq, shape)) = newer {
            p.guest_cursor_seq = seq;
            p.guest_shape = shape;
            changed = true;
        }
        let fit = (cursor_zoom(p), p.scale);
        if fit != p.guest_cursor_fit {
            p.guest_cursor_fit = fit;
            changed = p.guest_shape.is_some();
        }
        if changed {
            p.guest_cursor = p.guest_shape.as_deref().map(|c| host_cursor(c, fit.0, fit.1));
        }
        changed
    })
    .unwrap_or(false);
    if changed || with(|p| p.pointer_inside).unwrap_or(false) {
        apply_cursor(w);
    }
}

/// Screen pixels per guest pixel in the picture on show, whole (the
/// picture's scale is whole but for a free fit under 1x): a guest cursor
/// the host has none for is drawn at it, as big as it is in the picture.
fn cursor_zoom(p: &Player) -> u32 {
    let Some(view) = p.render.as_ref().map(Render::view) else { return 1 };
    let Some((_, rows)) = view.shown else { return 1 };
    let (_, _, _, vh) = view.viewport;
    // a 32x32 shape at 8x is 256 pixels, the most X11 and Windows take
    ((vh / rows.max(1) as f32).round() as u32).clamp(1, 8)
}

/// The guest's cursor as the surface's: the host's own where it is one of
/// the guest's standard cursors (`player_core::cursor_shape`; user,
/// 2026-10-12: the guest's, scaled, looked worse), else the guest's with
/// each pixel `zoom` of the screen's, repeated rather than filtered, as the
/// picture is.
fn host_cursor(c: &CursorImage, zoom: u32, scale: f32) -> Cursor {
    if let Some(kind) = cursor_shape::recognise(c) {
        return system_cursor(kind);
    }
    let (width, height) = (c.width * zoom, c.height * zoom);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let px = c.argb[((y / zoom) * c.width + x / zoom) as usize];
            rgba.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, px as u8, (px >> 24) as u8]);
        }
    }
    Cursor::Image {
        pixels: Pixels::new(width, height, rgba).scale(scale),
        hotspot: Point::new((c.hot_x * zoom) as f32 / scale, (c.hot_y * zoom) as f32 / scale),
    }
}

/// The host's cursor for one of the guest's standard ones.
fn system_cursor(kind: CursorKind) -> Cursor {
    Cursor::System(match kind {
        CursorKind::Arrow => return Cursor::Default,
        CursorKind::Text => SystemCursor::Text,
        CursorKind::Wait => SystemCursor::Wait,
        CursorKind::Progress => SystemCursor::Progress,
        CursorKind::Pointer => SystemCursor::Pointer,
        CursorKind::Crosshair => SystemCursor::Crosshair,
        CursorKind::NotAllowed => SystemCursor::NotAllowed,
        CursorKind::Help => SystemCursor::Help,
        CursorKind::Move => SystemCursor::Move,
        CursorKind::ResizeNorthSouth => SystemCursor::ResizeNorthSouth,
        CursorKind::ResizeEastWest => SystemCursor::ResizeEastWest,
        CursorKind::ResizeNorthWestSouthEast => SystemCursor::ResizeNorthWestSouthEast,
        CursorKind::ResizeNorthEastSouthWest => SystemCursor::ResizeNorthEastSouthWest,
    })
}

/// The cursor over the surface: the guest's (`host_cursor`) while over
/// the image and visible per the guest, hidden over the image when the
/// guest hides it or has no hardware cursor, the platform's elsewhere and
/// while the close question is up.
fn apply_cursor(w: Window_) {
    if w.locked.get_untracked() {
        return; // the lock hides it
    }
    let possible = host_cursor_possible(w);
    let set = with(|p| {
        let visible = session(p, |s| s.display().and_then(|d| d.cursor_visible())).flatten();
        let want = if !p.pointer_inside || p.asking {
            HostCursor::Default
        } else if let (true, Some(_), Some(true)) = (possible, &p.guest_cursor, visible) {
            HostCursor::Guest(p.guest_cursor_seq, p.guest_cursor_fit)
        } else {
            HostCursor::Hidden
        };
        if want == p.cursor_applied {
            return None;
        }
        if std::env::var("PLAYER_CURSOR_LOG").is_ok() {
            eprintln!(
                "[cursor] host: {}",
                match &want {
                    HostCursor::Default => "default".to_string(),
                    HostCursor::Hidden => format!("hidden (shape {}, guest visible {visible:?})", p.guest_cursor.is_some()),
                    HostCursor::Guest(s, (z, _)) => format!("the guest's shape #{s} at {z}x"),
                }
            );
        }
        p.cursor_applied = want;
        Some(match want {
            HostCursor::Default => Cursor::Default,
            HostCursor::Hidden => Cursor::Hidden,
            HostCursor::Guest(..) => p.guest_cursor.clone().unwrap_or(Cursor::Hidden),
        })
    })
    .flatten();
    // every frame of the guest's animated busy cursor is a new shape, and
    // all of them the host's one busy cursor: set it once
    if let Some(cursor) = set.filter(|c| *c != w.cursor.get_untracked()) {
        w.cursor.set(cursor);
    }
}

/// Input on the surface: the host's chords, then the guest's keys and
/// pointer.
fn on_input(w: Window_, input: SurfaceInput) {
    if std::env::var_os("PLAYER_INPUT_LOG").is_some() {
        eprintln!("[input] {:.1} {input:?} (locked {}, grabbed {})", t_ms(), w.locked.get_untracked(), w.grabbed.get_untracked());
    }
    if with(|p| p.asking).unwrap_or(true) {
        return;
    }
    match input {
        SurfaceInput::Key { code, pressed, repeat, modifiers, .. } => {
            // the platform ended the grab when the window lost focus: a key
            // here means it has focus again
            if pressed && w.want_grab.get_untracked() && !w.grabbed.get_untracked() {
                w.grabbed.set(true);
            }
            if chord(w, code, pressed, repeat, modifiers) {
                return;
            }
            let Some(sc) = player_core::keys::atset1(code.name()) else { return };
            let vm = vm();
            with(|p| p.input.key(vm, sc, pressed));
        }
        SurfaceInput::PointerMoved { position, .. } => {
            let Some(vm) = vm() else { return };
            if !vm.mouse_is_absolute() {
                return;
            }
            if w.locked.get_untracked() {
                // the guest switched to a tablet: a relative lock is wrong now
                w.locked.set(false);
            }
            let inside = with(|p| {
                let s = p.scale as f64;
                let at = p.render.as_ref()?.view().to_guest(position.x as f64 * s, position.y as f64 * s);
                let changed = p.pointer_inside != at.is_some();
                p.pointer_inside = at.is_some();
                Some((at, changed))
            })
            .flatten();
            if let Some((at, changed)) = inside {
                if changed {
                    apply_cursor(w);
                }
                if let Some((x, y, gw, gh)) = at {
                    vm.mouse_abs(x, y, gw, gh);
                    vm.input_flush();
                }
            }
        }
        SurfaceInput::PointerLeft => {
            with(|p| p.pointer_inside = false);
            apply_cursor(w);
        }
        SurfaceInput::Button { button, pressed, .. } => {
            if pressed && w.want_grab.get_untracked() && !w.grabbed.get_untracked() {
                w.grabbed.set(true);
            }
            let Some(vm) = vm() else { return };
            if pressed && !w.locked.get_untracked() && !w.paused.get_untracked() && !vm.mouse_is_absolute() {
                with(|p| (p.raw_motion, p.motion_rest) = (false, (0.0, 0.0)));
                w.locked.set(true);
            }
            let b = match button {
                MouseButton::Primary => 0,
                MouseButton::Middle => 1,
                MouseButton::Secondary => 2,
                MouseButton::Back => 5,
                MouseButton::Forward => 6,
                // Other, and any button a later mitsuami adds
                _ => return,
            };
            vm.mouse_btn(b, pressed);
            vm.input_flush();
        }
        SurfaceInput::Scroll { delta, .. } => {
            let Some(vm) = vm() else { return };
            // positive is towards the end (down); the guest's wheel up is 3
            let y = match delta {
                ScrollDelta::Lines { y, .. } => y,
                ScrollDelta::Points { y, .. } => y / 40.0,
            };
            let b = if y < 0.0 {
                3
            } else if y > 0.0 {
                4
            } else {
                return;
            };
            vm.mouse_btn(b, true);
            vm.mouse_btn(b, false);
            vm.input_flush();
        }
        // The guest accelerates a relative mouse itself, so it gets the
        // device's own counts where the platform has them, and the
        // cursor's moves only where it has none (X11 without XInput 2).
        // Except on macOS: there the raw counts are `GCMouse`'s, which
        // ignore the pointer's speed setting (the speed felt off, and a
        // drag with the trackpad pressed much faster, user), so the guest
        // gets the cursor's moves.
        SurfaceInput::RawMotion { dx, dy } if !cfg!(target_os = "macos") => {
            with(|p| p.raw_motion = true);
            relative(w, dx, dy);
        }
        SurfaceInput::RawMotion { .. } => {}
        // Text comes only to a surface that takes it, and this one doesn't:
        // the guest gets keys, as scancodes.
        SurfaceInput::Text(_) | SurfaceInput::Preedit { .. } | SurfaceInput::DeleteSurrounding { .. } => {}
        SurfaceInput::Motion { dx, dy } => {
            if !with(|p| p.raw_motion).unwrap_or(false) {
                relative(w, dx, dy);
            }
        }
        // input kinds a later mitsuami adds (non-exhaustive since 2.0)
        _ => {}
    }
}

fn relative(w: Window_, dx: f32, dy: f32) {
    if !w.locked.get_untracked() {
        return;
    }
    let Some(vm) = vm() else { return };
    if vm.mouse_is_absolute() {
        return;
    }
    let Some((x, y)) = with(|p| {
        let (x, y) = (p.motion_rest.0 + dx, p.motion_rest.1 + dy);
        let (sx, sy) = (x.trunc(), y.trunc());
        p.motion_rest = (x - sx, y - sy);
        (sx as i32, sy as i32)
    }) else {
        return;
    };
    if x != 0 || y != 0 {
        vm.mouse_rel(x, y);
        vm.input_flush();
    }
}

/// The menus' chords, for when the keyboard is grabbed and the
/// menus' shortcuts reach the surface: Ctrl+Alt+G lets go of the mouse,
/// Ctrl+Alt+S shoots the guest's frame (with Shift, the window's),
/// Ctrl+Alt+K gives the host its shortcuts back, Ctrl+Alt+M switches
/// Seamless Mouse, Ctrl+Alt+P shows the performance overlay,
/// Ctrl+Alt+Shift+F is full
/// screen, Ctrl+Alt+Shift+P pauses, Ctrl+Alt+1 to 4 hold the picture at
/// that scale and Ctrl+Alt+0 lets it go back to the largest that fits,
/// Ctrl+Alt+Shift+0 fits the window to the picture, and Ctrl+Alt+Shift+D
/// is Ctrl+Alt+Del in the guest for as long as D is held. Ctrl is the platform's primary
/// modifier (`primary`): Command on macOS, as in the menus. True when the
/// key was the host's.
fn chord(w: Window_, code: KeyCode, pressed: bool, repeat: bool, m: Modifiers) -> bool {
    let held = with(|p| p.input.cad_held()).unwrap_or(false);
    if code == KeyCode::KeyD && (held || (pressed && primary(m) && m.alt && m.shift)) {
        let vm = vm();
        with(|p| p.input.ctrl_alt_del(vm, pressed));
        return true;
    }
    if !(pressed && primary(m) && m.alt) {
        return false;
    }
    // once per press: a held chord repeats
    match code {
        KeyCode::KeyG => w.locked.set(false),
        KeyCode::KeyS if !repeat => {
            with(|p| p.render.as_ref().map(|r| if m.shift { r.window_shot() } else { r.screenshot() }));
        }
        KeyCode::KeyK if !repeat => w.want_grab.set(!w.want_grab.get_untracked()),
        KeyCode::KeyM if !repeat && w.switchable.get_untracked() => w.seamless.set(!w.seamless.get_untracked()),
        KeyCode::KeyF if m.shift && !repeat => w.full.set(!w.full.get_untracked()),
        KeyCode::KeyP if m.shift && !repeat => toggle_pause(w),
        KeyCode::KeyP if !repeat => w.perf.set(!w.perf.get_untracked()),
        KeyCode::Digit0 if m.shift && !repeat => fit_window(w),
        KeyCode::Digit0 if !repeat => w.scale.set(None),
        KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 if !m.shift && !repeat => {
            w.scale.set(Some(match code {
                KeyCode::Digit1 => 1,
                KeyCode::Digit2 => 2,
                KeyCode::Digit3 => 3,
                _ => 4,
            }))
        }
        KeyCode::KeyS | KeyCode::KeyK | KeyCode::KeyM | KeyCode::KeyP => {}
        KeyCode::KeyF if m.shift => {}
        KeyCode::Digit0 => {}
        KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 if !m.shift => {}
        _ => return false,
    }
    true
}
