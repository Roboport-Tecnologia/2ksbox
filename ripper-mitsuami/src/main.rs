//! 2ksbox Disc Ripper (`2ksbox-rip`, track M5h): a CD or DVD in a real
//! drive dumped to an image 2ksbox replays with its copy protection: a
//! CloneCD image (`.ccd`, `.img`, `.sub`) for a CD, an `.iso` for a DVD
//! (`libdisc::rip`). Published on GitHub rather than in the app stores
//! (user, 2026-11-29), so no store's sandbox stands between it and the
//! drive; 2ksbox's store builds may leave their live drive off.
//!
//! The window is a view over `model::Ripper`. It is **not** in the root
//! workspace: build it from this directory, so the root `cargo build`
//! never needs GTK.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod model;

use mitsuami::prelude::*;
use model::Ripper;
use std::time::Duration;

const LABEL_W: f32 = 70.0;

#[derive(Clone, Copy)]
struct Rip {
    model: Signal<Ripper>,
}

impl Store for Rip {
    fn create() -> Rip {
        Rip { model: signal(Ripper::default()) }
    }
}

impl Rip {
    fn read<R>(&self, f: impl FnOnce(&Ripper) -> R) -> R {
        self.model.with(f)
    }

    /// A change to the model, and the poll that follows the drive's thread
    /// while one runs (the disc being read, or ripped).
    fn edit(&self, f: impl FnOnce(&mut Ripper)) {
        let was_busy = self.model.with_untracked(Ripper::busy);
        self.model.update(f);
        if !was_busy && self.model.with_untracked(Ripper::busy) {
            let rip = *self;
            spawn_local(async move {
                loop {
                    sleep(Duration::from_millis(250)).await;
                    let mut running = false;
                    rip.model.update(|r| running = r.poll());
                    if !running {
                        break;
                    }
                }
            });
        }
    }

    fn choose_folder(&self) {
        let rip = *self;
        let start = self.model.with_untracked(|r| r.folder.clone());
        spawn_local(async move {
            let mut request = OpenFile::new().title("Where to save the image").directories();
            if start.is_dir() {
                request = request.start_folder(start);
            }
            if let Some(dir) = open_file(request).await.and_then(|p| p.into_iter().next()) {
                rip.model.update(|r| r.folder = dir);
            }
        });
    }

    fn show_folder(&self) {
        if let Some(dir) = self.model.with_untracked(Ripper::result_folder) {
            spawn_local(async move {
                let _ = launch(&dir).await;
            });
        }
    }
}

fn main() {
    // `2ksbox-rip --drives`: the drive list, for a terminal and the checks.
    if std::env::args().nth(1).as_deref() == Some("--drives") {
        for d in libdisc::drive::list() {
            println!("{}\t{}", d.path, d.name);
        }
        return;
    }
    #[cfg(not(target_os = "macos"))]
    let icon = include_bytes!("../../packaging/icon/2ksbox-256.png");
    #[cfg(target_os = "macos")]
    let icon = include_bytes!("../../packaging/icon/macos/2ksbox-256.png");
    App::new().id("com._2ksbox.Ripper").name("2ksbox Disc Ripper").icon(AppIcon::bytes(icon.as_slice())).open(main_window).run();
}

fn main_window() -> Window {
    Window::new("2ksbox Disc Ripper")
        .size(Size::new(560.0, 360.0))
        .bind(signal(true))
        .content(move || {
            shot();
            let rip = use_store::<Rip>();
            // the disc in the drive as soon as the window is up
            rip.edit(|_| {});
            view! { <RipperView/> }
        })
}

#[component]
fn RipperView() -> impl View {
    let rip = use_store::<Rip>();
    let idle = move || !rip.read(Ripper::busy);
    view! {
        <Column padding=Spacing::Lg gap=Spacing::Md>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Drive"</Text>
                <Select
                    grow=1.0
                    label="Drive"
                    enabled=idle
                    options=move || rip.read(Ripper::drive_labels)
                    selected=move || rip.read(|r| r.drive)
                    @change=move |i| rip.edit(|r| r.choose_drive(i))
                />
                <Button enabled=idle @click=move || rip.edit(Ripper::refresh)>"Refresh"</Button>
            </Row>
            <Text text_style=TextStyle::Caption>{move || rip.read(Ripper::disc_line)}</Text>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Name"</Text>
                <TextInput
                    grow=1.0
                    a11y_label="Name"
                    enabled=idle
                    value=move || rip.read(|r| r.name.clone())
                    @input=move |s| rip.edit(|r| r.name = s)
                />
            </Row>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Folder"</Text>
                <Text grow=1.0 max_lines=1u32 truncation=Truncation::Middle>{move || rip.read(|r| r.folder.display().to_string())}</Text>
                <Button enabled=idle @click=move || rip.choose_folder()>"Choose…"</Button>
            </Row>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Speed"</Text>
                <Select
                    label="Speed"
                    enabled=idle
                    options=Ripper::speed_labels()
                    selected=move || rip.read(|r| r.speed)
                    @change=move |i| rip.edit(|r| r.choose_speed(i))
                />
                <Text text_style=TextStyle::Caption>"Slower is quieter and reads scratched discs better."</Text>
            </Row>
            <Show when=move || rip.read(Ripper::ripping)>
                <Column gap=Spacing::Xs>
                    <Progress label="Ripping" value=move || rip.read(Ripper::fraction)/>
                    <Text text_style=TextStyle::Caption>{move || rip.read(Ripper::progress_line)}</Text>
                </Column>
            </Show>
            <Show when=move || rip.read(|r| r.outcome.is_some())>
                <Column gap=Spacing::Xs>
                    <Text>{move || rip.read(Ripper::outcome_lines).join("\n")}</Text>
                </Column>
            </Show>
            <Row gap=Spacing::Sm justify=Justify::End>
                <Show when=move || rip.read(|r| r.result_folder().is_some())>
                    <Button @click=move || rip.show_folder()>"Show in Folder"</Button>
                </Show>
                <Show when=move || rip.read(Ripper::ripping)>
                    <Button role=ButtonRole::Cancel @click=move || rip.edit(Ripper::cancel)>"Cancel"</Button>
                </Show>
                <Button
                    role=ButtonRole::Default
                    enabled=move || rip.read(Ripper::can_rip)
                    @click=move || rip.edit(Ripper::start)
                >"Rip"</Button>
            </Row>
        </Column>
    }
}

/// `RIPPER_SHOT=<file.png>`: photograph the window once it has settled and
/// exit (`RIPPER_SHOT_DELAY_MS`, default 3000: the disc is read first). On
/// GTK with no desktop, under `gtk4-broadwayd` (`GDK_BACKEND=broadway`).
fn shot() {
    let Some(path) = std::env::var_os("RIPPER_SHOT").filter(|p| !p.is_empty()).map(std::path::PathBuf::from) else {
        return;
    };
    let delay = std::env::var("RIPPER_SHOT_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let (Some(ui), Some(mitsuami::core::CurrentWindow(window))) = (inject::<mitsuami::core::Ui>(), inject::<mitsuami::core::CurrentWindow>()) else {
        eprintln!("[ripper] RIPPER_SHOT: no window to photograph");
        std::process::exit(1);
    };
    spawn_local(async move {
        sleep(Duration::from_millis(delay)).await;
        let code = match ui.capture(window).await {
            Ok(image) => {
                let write = || -> Result<(), Box<dyn std::error::Error>> {
                    let file = std::io::BufWriter::new(std::fs::File::create(&path)?);
                    let mut encoder = png::Encoder::new(file, image.width, image.height);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    encoder.write_header()?.write_image_data(&image.rgba)?;
                    Ok(())
                };
                match write() {
                    Ok(()) => {
                        eprintln!("[ripper] shot {}x{} -> {}", image.width, image.height, path.display());
                        0
                    }
                    Err(e) => {
                        eprintln!("[ripper] {}: {e}", path.display());
                        1
                    }
                }
            }
            Err(e) => {
                eprintln!("[ripper] capture failed: {e:?}");
                1
            }
        };
        std::process::exit(code);
    });
}
