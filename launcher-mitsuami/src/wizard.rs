//! The machine form, "New machine" and "Edit…", over
//! `launcher_core::wizard::Form`: a settings window with a page per
//! section.
//!
//! The form is one signal. Every control reads it and every edit goes
//! through `Wizard::edit`, which is `Form`'s own method, so what a field
//! does to the ones under it (a family switch moving memory, the adapter,
//! the sound card) is the core's, as ADR-014 has it. Every label, list
//! and sentence comes from the core too.

use crate::machines::Library;
use crate::path_field::PathField;
use launcher_core::bundle::{Accel, Boot, CpuSpeed, Family, Optimization};
use launcher_core::shader_library::{self, ProfileEntry};
use launcher_core::wizard::{
    AccelNote, DISK_FILTER, FLOPPY_FILTER, Field, Form, MEDIA_FILTER, PC_SPEAKER_LABEL,
    SOUNDFONT_FILTER, Section,
    VIDEO_MEMORY_LABEL, VOODOO2_LABEL, VOODOO2_UNDITHER_LABEL, HOST_DRIVE_FIRST_LABEL,
};
use mitsuami::core::{CurrentWindow, Ui};
use mitsuami::prelude::*;
use std::path::PathBuf;

/// The width of the labels in front of each control, so the controls on
/// a page line up.
const LABEL_W: f32 = 180.0;
/// The pickers' and number boxes' width, so the values line up.
const FIELD_W: f32 = 260.0;
/// The window's content, the sidebar beside it. Smaller on macOS (user),
/// whose sidebar is wider than the other platforms' and whose controls
/// are more compact.
const WINDOW: Size = platform! { macos => Size::new(560.0, 330.0), _ => Size::new(650.0, 440.0) };

#[derive(Clone, Copy)]
pub struct Wizard {
    form: Signal<Form>,
    profiles: Signal<Vec<ProfileEntry>>,
    /// The machine the window last showed and the page it was on, so
    /// reopening the same machine puts it back on that page (the core
    /// leaves that to the front end).
    last: Signal<(Option<PathBuf>, Section)>,
    /// A new machine's quick page instead of the whole form (user,
    /// 2026-12-10): a shortcut of this launcher's over the core's form,
    /// which stays whole underneath (`QuickPage`).
    quick: Signal<bool>,
}

/// The footer's switch between the quick page and the whole form, by
/// what it goes to.
const TO_ADVANCED: &str = "Advanced";
const TO_QUICK: &str = "Quick";

impl Store for Wizard {
    fn create() -> Wizard {
        Wizard {
            form: signal(Form::default()),
            profiles: signal(Vec::new()),
            last: signal((None, Section::General)),
            quick: signal(true),
        }
    }
}

impl Wizard {
    fn read<R>(&self, f: impl FnOnce(&Form) -> R) -> R {
        self.form.with(f)
    }

    fn edit(&self, f: impl FnOnce(&mut Form)) {
        self.form.update(f);
    }

    fn scan_profiles(&self) {
        self.profiles.set(shader_library::scan(&shader_library::default_dir()));
    }

    /// A new machine, on the quick page.
    pub fn open_fresh(&self) {
        self.scan_profiles();
        self.quick.set(true);
        self.edit(Form::open_fresh);
    }

    /// A machine's settings: always the whole form.
    pub fn open_edit(&self, bundle: PathBuf) {
        self.scan_profiles();
        self.quick.set(false);
        let (last, section) = self.last.get_untracked();
        let again = last.as_ref() == Some(&bundle);
        self.edit(|f| {
            f.open_edit_path(bundle);
            if again {
                f.choose_section(section);
            }
        });
    }

    /// `LAUNCHER_SCREEN=wizard[:<family>[:<page>]]`: open a fresh form
    /// on a family (`win98`, `xp`, `dos`, `other`) on the quick page, or
    /// with a page (its index in the sidebar) the whole form there, for
    /// the headless shot.
    pub fn open_for_screen(&self, arg: &str) {
        self.open_fresh();
        let mut parts = arg.split(':');
        let family = match parts.next() {
            Some("xp") => Some(Family::Xp),
            Some("win7") => Some(Family::Win7),
            Some("dos") => Some(Family::Dos),
            Some("other") => Some(Family::Other),
            Some("win98") => Some(Family::Win98),
            Some("win11") => Some(Family::Win11),
            _ => None,
        };
        let section = parts.next().and_then(|p| p.parse::<usize>().ok()).and_then(|i| Section::ALL.get(i).copied());
        if section.is_some() {
            self.quick.set(false);
        }
        self.edit(|f| {
            if let Some(family) = family {
                f.choose_family(family);
            }
            if let Some(section) = section {
                f.choose_section(section);
            }
        });
    }

    /// The quick page on show: a new machine's, until Advanced.
    fn is_quick(&self) -> bool {
        self.quick.get() && !self.read(Form::is_editing)
    }

    /// The footer's switch. Back to the quick page the disk is a new one
    /// again (its one disk field is the size); nothing else chosen in the
    /// whole form changes.
    fn switch_quick(&self) {
        let quick = !self.quick.get_untracked();
        if quick {
            self.edit(|f| {
                f.existing_disk = false;
                f.choose_section(Section::General);
            });
        }
        self.quick.set(quick);
    }

    /// `LAUNCHER_SCREEN=edit:<machine.toml>[:<page>]`: the form on a
    /// machine, as its Edit… button opens it.
    pub fn edit_for_screen(&self, arg: &str) {
        let (bundle, page) = match arg.rsplit_once(':') {
            Some((bundle, page)) if page.parse::<usize>().is_ok() => (bundle, page.parse().ok()),
            _ => (arg, None),
        };
        self.open_edit(PathBuf::from(bundle));
        if let Some(section) = page.and_then(|i: usize| Section::ALL.get(i).copied()) {
            self.edit(|f| f.choose_section(section));
        }
    }

    /// `LAUNCHER_SCREEN=create:<family>:<name>`: fill a fresh form on an
    /// existing (empty) disk and submit it, as Create does, for a check
    /// that the machine lands in the library.
    pub fn create_for_screen(&self, arg: &str, library: Library) {
        let (family, name) = arg.split_once(':').unwrap_or(("xp", arg));
        self.open_for_screen(family);
        self.edit(|f| {
            f.name = name.to_owned();
            f.existing_disk = true;
            f.disk_path = if cfg!(windows) { "NUL" } else { "/dev/null" }.to_owned();
        });
        self.submit(library);
        let (saved, error) = self.read(|f| (f.saved_path().map(|p| p.display().to_string()), f.error.clone()));
        eprintln!("[launcher] create: saved {saved:?}, error {error:?}, open {}", self.read(|f| f.open));
    }

    /// `LAUNCHER_SCREEN=invalid[:<family>]`: a fresh form saved with no
    /// name, which stays open on its General page with the Name field
    /// marked invalid (`Form::field_error`), for the shot.
    pub fn invalid_for_screen(&self, arg: &str, library: Library) {
        self.open_for_screen(arg);
        self.edit(|f| f.name.clear());
        self.submit(library);
        let name = self.read(|f| f.field_error(Field::Name));
        eprintln!("[launcher] invalid: name field error {name:?}, open {}", self.read(|f| f.open));
    }

    fn close(&self) {
        let last = self.read(|f| (f.bundle_path().map(PathBuf::from), f.section));
        self.last.set(last);
        self.edit(|f| f.open = false);
    }

    pub fn is_open(&self) -> bool {
        self.read(|f| f.open)
    }

    fn submit(&self, library: Library) {
        let mut saved = false;
        let dir = library.folder().unwrap_or_default();
        self.edit(|f| saved = f.submit(&dir).is_some());
        if saved {
            library.refresh();
            self.close();
        }
    }
}

/// A read of the form, as a closure a view binds to.
fn get<R: 'static>(wiz: Wizard, f: impl Fn(&Form) -> R + 'static) -> impl Fn() -> R + 'static {
    move || wiz.read(&f)
}

fn labels<T: Copy>(all: &[T], label: impl Fn(T) -> &'static str) -> Vec<String> {
    all.iter().map(|x| label(*x).to_owned()).collect()
}

fn index_of<T: PartialEq>(all: &[T], value: T) -> usize {
    all.iter().position(|v| *v == value).unwrap_or(0)
}

fn joined(notes: &[&str]) -> String {
    notes.join("\n")
}

#[component]
pub fn WizardWindow() -> impl View {
    let wiz = use_store::<Wizard>();
    let library = use_store::<Library>();
    view! {
        <Window
            title=get(wiz, |f| f.title().to_owned())
            size=WINDOW
            min_size=Size::new(480.0, 300.0)
            modal=Modality::Application
            open=move || wiz.is_open()
            @close_request=move || wiz.close()
        >
            // `min_height=0` on the column: a flex item is at least as tall
            // as its content unless told otherwise (as in CSS), so without
            // it a long page grew the window's content past the window and
            // pushed the buttons out, instead of the scroll view taking only
            // the room left. The scroll view is the content's top edge, the
            // page's padding inside it, so on macOS 26 it runs up under the
            // title bar and what scrolls shows through it, as in System
            // Settings (mitsuami does that only for a scroll view at the top).
            <Column grow=1.0 min_height=0>
                {crate::shot::arm(&["wizard", "edit", "invalid"])}
                <Show when=move || !wiz.is_quick()>
                    <Sections/>
                </Show>
                <ScrollView grow=1.0 min_height=0>
                    <Column padding=Spacing::Lg>
                        <Column gap=Spacing::Md padding_x=Spacing::Sm>
                            <Show when=move || wiz.is_quick()><QuickPage/></Show>
                            <Show when=whole(wiz, Section::General)><GeneralPage/></Show>
                            <Show when=whole(wiz, Section::System)><SystemPage/></Show>
                            <Show when=whole(wiz, Section::Display)><DisplayPage/></Show>
                            <Show when=whole(wiz, Section::Audio)><AudioPage/></Show>
                            <Show when=whole(wiz, Section::Input)><InputPage/></Show>
                            <Show when=whole(wiz, Section::Network)><NetworkPage/></Show>
                            <Show when=whole(wiz, Section::Storage)><StoragePage/></Show>
                        </Column>
                    </Column>
                </ScrollView>
                <Column gap=Spacing::Md padding_x=Spacing::Lg padding_bottom=Spacing::Lg shrink=0.0>
                    <Show when=get(wiz, |f| f.error.is_some())>
                        <Text color=Color::Error>{get(wiz, |f| f.error.clone().unwrap_or_default())}</Text>
                    </Show>
                    <Row gap=Spacing::Sm align=Align::Center>
                        <Show when=move || !wiz.read(Form::is_editing)>
                            <Button @click=move || wiz.switch_quick()>
                                {move || if wiz.is_quick() { TO_ADVANCED } else { TO_QUICK }.to_owned()}
                            </Button>
                        </Show>
                        <Row grow=1.0/>
                        <Button role=ButtonRole::Cancel @click=move || wiz.close()>"Cancel"</Button>
                        <Button role=ButtonRole::Default @click=move || wiz.submit(library)>
                            {get(wiz, |f| if f.is_editing() { "Save" } else { "Create" }.to_owned())}
                        </Button>
                    </Row>
                </Column>
            </Column>
        </Window>
    }
}

/// The window's sidebar: the form's pages, in the form's order, each with
/// the platform's own icon.
#[component]
fn Sections() -> impl View {
    let wiz = use_store::<Wizard>();
    let page = signal(wiz.form.with_untracked(|f| f.section));
    // The page follows the form (every open starts on the first) and the
    // form follows a click; each side only writes when they differ.
    effect(move || {
        let at = wiz.read(|f| f.section);
        if page.get_untracked() != at {
            page.set(at);
        }
    });
    effect(move || {
        let at = page.get();
        if wiz.form.with_untracked(|f| f.section) != at {
            wiz.edit(|f| f.choose_section(at));
        }
    });
    let items: Vec<_> =
        Section::ALL.iter().map(|&s| SidebarItem::new(s.label(), s).icon(section_icon(s))).collect();
    // Kirigami gives every column of a wide page row its default width (20
    // grid units), far more than these names need; KDE's apps narrow it.
    // WinUI's pane is 320 wide by default; half of it (user) still fits
    // "Storage" beside its icon. The view opens it only from a window width
    // (1008 by default, past this window's 650 and the pane), so that comes
    // down too: open at the window's size, icons only when it's narrowed.
    let narrow = platform! {
        kde => mitsuami::kirigami::tweak(|page: &mitsuami::kirigami::QmlObject| {
            if let Some(row) = page.object("mitsuamiStack") {
                row.set_int("defaultColumnWidth", (mitsuami::kirigami::grid_unit() * 10.0).round() as i32);
            }
        }),
        windows => mitsuami::winui::tweak(|view: &mitsuami::winui::bindings::NavigationView| {
            use mitsuami::winui::windows_core::Interface;
            let view = view.cast::<mitsuami::winui::bindings::INavigationView>()?;
            view.SetOpenPaneLength(160.0)?;
            view.SetExpandedModeThresholdWidth(800.0)
        }),
        _ => Tweak::none(),
    };
    Sidebar::new(page).native(narrow).children(items)
}

/// An SF Symbol, a symbolic GTK theme icon, a Breeze icon, a Segoe Fluent
/// Icons glyph.
fn section_icon(section: Section) -> &'static str {
    match section {
        Section::General => platform! {
            macos => "gearshape", gtk => "preferences-system-symbolic", kde => "preferences-system", windows => "\u{E713}",
        },
        Section::System => platform! {
            macos => "cpu", gtk => "computer-symbolic", kde => "computer", windows => "\u{E977}",
        },
        Section::Display => platform! {
            macos => "display", gtk => "video-display-symbolic", kde => "video-display", windows => "\u{E7F4}",
        },
        Section::Audio => platform! {
            macos => "speaker.wave.2", gtk => "audio-speakers-symbolic", kde => "audio-speakers", windows => "\u{E767}",
        },
        Section::Input => platform! {
            macos => "keyboard", gtk => "input-keyboard-symbolic", kde => "input-keyboard", windows => "\u{E765}",
        },
        Section::Network => platform! {
            macos => "network", gtk => "network-wired-symbolic", kde => "network-wired", windows => "\u{E839}",
        },
        Section::Storage => platform! {
            macos => "internaldrive", gtk => "drive-harddisk-symbolic", kde => "drive-harddisk", windows => "\u{EDA2}",
        },
    }
}

/// Whether a page is the one on show.
/// A page of the whole form, on show: its section chosen, and not the
/// quick page.
fn whole(wiz: Wizard, section: Section) -> impl Fn() -> bool + 'static {
    let on = on(wiz, section);
    move || !wiz.is_quick() && on()
}

fn on(wiz: Wizard, section: Section) -> impl Fn() -> bool + 'static {
    move || wiz.read(|f| f.section == section)
}

/// A sentence under a control, from the core.
#[component]
fn Note(text: Value<String>) -> impl View {
    view! {
        <Show when={let text = text.clone(); move || !text.get().is_empty()}>
            <Text text_style=TextStyle::Caption color=Color::SecondaryLabel>{text.clone()}</Text>
        </Show>
    }
}

/// A note that can be a warning (a machine that will refuse to start),
/// then in the platform's warning colour; otherwise in the secondary colour, as every note under a control.
#[component]
fn AccelLine(note: Value<(String, bool)>) -> impl View {
    let (n1, n2, n3) = (note.clone(), note.clone(), note);
    view! {
        <Show when=move || !n1.get().0.is_empty()>
            <Text text_style=TextStyle::Caption color={let n2 = n2.clone(); move || if n2.get().1 { Color::Warning } else { Color::SecondaryLabel }}>
                {let n3 = n3.clone(); move || n3.get().0}
            </Text>
        </Show>
    }
}

fn accel(note: AccelNote) -> (String, bool) {
    (note.text, note.warning)
}

/// A label, a picker over the core's list, and the "Default" button that
/// puts the family's own value back.
#[component]
fn Picker(
    #[prop(into)] label: String,
    options: Value<Vec<String>>,
    selected: Value<usize>,
    on_choose: Callback<usize>,
    /// Whether a "Default" button follows; the family and boot pickers
    /// have none.
    #[prop(default = true)] resettable: bool,
    #[prop(default = Value::Static(true))] is_default: Value<bool>,
    /// Whether it can be used; the real-drive picker is shown disabled
    /// while the Flatpak's sandbox hides the drives.
    #[prop(default = Value::Static(true))] enabled: Value<bool>,
    on_reset: Callback<()>,
) -> impl View {
    let reset = resettable.then(|| {
        view! {
            <Button enabled=move || !is_default.get() @click=move || on_reset.call(())>"Default"</Button>
        }
    });
    view! {
        <Row gap=Spacing::Sm align=Align::Center>
            <Text width=LABEL_W>{label.clone()}</Text>
            <Select label=label width=FIELD_W options=options selected=selected enabled=enabled @change=move |i| on_choose.call(i)/>
            {reset}
        </Row>
    }
}

#[component]
fn GeneralPage() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Column gap=Spacing::Md>
            <Picker
                label="Family"
                resettable=false
                options=labels(&Family::ALL, Family::label)
                selected=get(wiz, |f| index_of(&Family::ALL, f.family()))
                @choose=move |i| wiz.edit(|f| f.choose_family(Family::ALL[i]))
            />
            <Note text=get(wiz, |f| f.family_note().unwrap_or_default().to_owned())/>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Name"</Text>
                <TextInput grow=1.0 a11y_label="Name" value=get(wiz, |f| f.name.clone())
                    error=get(wiz, |f| f.field_error(Field::Name))
                    @input=move |s| wiz.edit(|f| f.name = s)/>
            </Row>
        </Column>
    }
}

#[component]
fn SystemPage() -> impl View {
    let wiz = use_store::<Wizard>();
    // Open from the start for a headless shot that ends in `:open`.
    let expanded = signal(std::env::var("LAUNCHER_SCREEN").is_ok_and(|s| s.ends_with(":open")));
    view! {
        <Column gap=Spacing::Md>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Memory (MB)"</Text>
                <NumberInput
                    label="Memory (MB)"
                    width=FIELD_W
                    range_with=get(wiz, |f| {
                        let r = f.ram_range();
                        (*r.start() as i32, *r.end() as i32)
                    })
                    step=16
                    value=get(wiz, |f| f.ram_mb() as i32)
                    @change=move |mb| wiz.edit(|f| f.choose_ram_mb(mb.max(0) as u32))
                />
                <Button enabled=get(wiz, |f| !f.ram_is_default()) @click=move || wiz.edit(Form::reset_ram)>"Default"</Button>
            </Row>
            <Note text=get(wiz, |f| f.ram_note().unwrap_or_default().to_owned())/>
            <Show when=get(wiz, Form::cpu_speed_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Processor"
                        options=labels(&CpuSpeed::ALL, CpuSpeed::label)
                        selected=get(wiz, |f| index_of(&CpuSpeed::ALL, f.cpu_speed()))
                        @choose=move |i| wiz.edit(|f| f.choose_cpu_speed(CpuSpeed::ALL[i]))
                        is_default=get(wiz, Form::cpu_speed_is_default)
                        @reset=move |()| wiz.edit(Form::reset_cpu_speed)
                    />
                    <Note text=get(wiz, |f| joined(f.cpu_speed_notes()))/>
                </Column>
            </Show>
            <Picker
                label="Acceleration"
                options=get(wiz, |f| labels(&f.accel_choices(), Accel::label))
                selected=get(wiz, |f| index_of(&f.accel_choices(), f.accel()))
                @choose=move |i| wiz.edit(|f| {
                    if let Some(&accel) = f.accel_choices().get(i) {
                        f.choose_accel(accel);
                    }
                })
                is_default=get(wiz, Form::accel_is_default)
                @reset=move |()| wiz.edit(Form::reset_accel)
            />
            <AccelLine note=get(wiz, |f| accel(f.accel_note()))/>
            <Show when=get(wiz, Form::cpus_applies)>
                <Column gap=Spacing::Md>
                    <Row gap=Spacing::Sm align=Align::Center>
                        <Text width=LABEL_W>"Processors"</Text>
                        <NumberInput
                            label="Processors"
                            width=FIELD_W
                            range_with=get(wiz, |f| {
                                let r = f.cpus_range();
                                (*r.start() as i32, *r.end() as i32)
                            })
                            step=1
                            value=get(wiz, |f| f.cpus() as i32)
                            @change=move |n| wiz.edit(|f| f.choose_cpus(n.max(0) as u32))
                        />
                        <Button enabled=get(wiz, |f| !f.cpus_is_default()) @click=move || wiz.edit(Form::reset_cpus)>"Default"</Button>
                    </Row>
                    <Note text=get(wiz, |f| f.cpus_note().unwrap_or_default().to_owned())/>
                </Column>
            </Show>
            // Only where the machine will be emulated: they are speed-ups in
            // the emulator, and do nothing under hardware virtualization.
            <Show when=get(wiz, Form::optimizations_apply)>
                <Column gap=Spacing::Md>
                    // A disclosure header, built from a borderless button.
                    <Row>
                        <Button button_style=ButtonStyle::Borderless @click=move || expanded.update(|e| *e = !*e)>
                            {move || format!(
                                "{} Emulation optimizations ({})",
                                if expanded.get() { "▾" } else { "▸" },
                                wiz.read(Form::optimizations_summary),
                            )}
                        </Button>
                    </Row>
                    <Show when=expanded>
                        <Column gap=Spacing::Xs padding_x=Spacing::Lg>
                            <Note text=get(wiz, |f| f.optimizations_note().to_owned())/>
                            <For each=|| Optimization::ALL.to_vec() key=|o: &Optimization| o.label() let:opt>
                                <Column gap=Spacing::Xs>
                                    <Checkbox
                                        checked=get(wiz, move |f| f.optimization_enabled(opt))
                                        @change=move |on| wiz.edit(|f| f.choose_optimization(opt, on))
                                    >{opt.label()}</Checkbox>
                                    <Text text_style=TextStyle::Caption color=Color::SecondaryLabel>{opt.note()}</Text>
                                </Column>
                            </For>
                            <Row gap=Spacing::Sm>
                                <Button enabled=get(wiz, |f| !f.optimizations_all_off())
                                    @click=move || wiz.edit(Form::disable_all_optimizations)>"Turn all off"</Button>
                                <Button enabled=get(wiz, |f| !f.optimizations_all_on())
                                    @click=move || wiz.edit(Form::enable_all_optimizations)>"Turn all on"</Button>
                                <Button enabled=get(wiz, |f| !f.optimizations_are_default())
                                    @click=move || wiz.edit(Form::reset_optimizations)>"All defaults"</Button>
                            </Row>
                        </Column>
                    </Show>
                </Column>
            </Show>
            <Row gap=Spacing::Sm align=Align::Center>
                <Text width=LABEL_W>"Extra QEMU arguments"</Text>
                <TextInput grow=1.0 a11y_label="Extra QEMU arguments"
                    placeholder="-global d3dpt-vga.ddflags=32768"
                    value=get(wiz, |f| f.extra_qemu_args.clone())
                    error=get(wiz, |f| f.field_error(Field::ExtraQemuArgs))
                    @input=move |s| wiz.edit(|f| f.extra_qemu_args = s)/>
            </Row>
            <AccelLine note=get(wiz, |f| accel(f.extra_qemu_args_note()))/>
        </Column>
    }
}

#[component]
fn DisplayPage() -> impl View {
    let wiz = use_store::<Wizard>();
    let ui = inject::<Ui>().expect("a window's component");
    let window = inject::<CurrentWindow>().map(|CurrentWindow(w)| w);
    // The experimental adapter is taken only after the core's question,
    // in the platform's alert: Cancel first, the default, so Return does
    // not take it. Cancelled, the picker goes back to the pick it had.
    let choose_video = move |i: usize| {
        let video = wiz.read(|f| f.video_choices()[i]);
        match wiz.read(|f| f.video_question(video)) {
            None => wiz.edit(|f| f.choose_video(video)),
            Some((headline, detail)) => {
                let alert = Alert::new(headline.to_owned())
                    .message(detail.to_owned())
                    .style(AlertStyle::Warning)
                    .button("Cancel")
                    .button(Form::VIDEO_QUESTION_YES);
                let asker = ui.clone();
                ui.spawn_local(async move {
                    let yes = asker.alert(window, alert).await == 1;
                    wiz.edit(|f| if yes { f.choose_video(video) });
                });
            }
        }
    };
    view! {
        <Column gap=Spacing::Md>
            <Show when=get(wiz, Form::video_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Display adapter"
                        options=get(wiz, |f| labels(f.video_choices(), |v| f.video_label(v)))
                        selected=get(wiz, |f| index_of(f.video_choices(), f.video()))
                        @choose=choose_video.clone()
                        is_default=get(wiz, Form::video_is_default)
                        @reset=move |()| wiz.edit(Form::reset_video)
                    />
                    <AccelLine note=get(wiz, |f| (f.video_warning().unwrap_or_default().to_owned(), true))/>
                    <Note text=get(wiz, |f| joined(f.video_notes()))/>
                </Column>
            </Show>
            <Show when=get(wiz, Form::d3d9_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Direct3D"
                        options=get(wiz, |f| labels(f.d3d9_choices(), |d| d.label()))
                        selected=get(wiz, |f| index_of(f.d3d9_choices(), f.d3d9()))
                        @choose=move |i| wiz.edit(|f| f.choose_d3d9(f.d3d9_choices()[i]))
                        is_default=get(wiz, Form::d3d9_is_default)
                        @reset=move |()| wiz.edit(Form::reset_d3d9)
                    />
                    <AccelLine note=get(wiz, |f| accel(f.d3d9_note()))/>
                </Column>
            </Show>
            <VideoMemory/>
            <Show when=get(wiz, Form::voodoo2_applies)>
                <Column gap=Spacing::Md>
                    <Row gap=Spacing::Lg>
                        <Checkbox checked=get(wiz, Form::voodoo2) @change=move |on| wiz.edit(|f| f.choose_voodoo2(on))>
                            {VOODOO2_LABEL}
                        </Checkbox>
                        <Checkbox
                            enabled=get(wiz, Form::voodoo2_undither_enabled)
                            checked=get(wiz, Form::voodoo2_undither)
                            @change=move |on| wiz.edit(|f| f.choose_voodoo2_undither(on))
                        >{VOODOO2_UNDITHER_LABEL}</Checkbox>
                    </Row>
                    <Note text=get(wiz, |f| joined(f.voodoo2_notes()))/>
                    <Note text=get(wiz, |f| joined(f.voodoo2_undither_notes()))/>
                </Column>
            </Show>
            <Picker
                label="Shader profile"
                options=move || wiz.profiles.with(|p| wiz.read(|f| f.shader_profile_labels(p)))
                selected=move || wiz.profiles.with(|p| wiz.read(|f| f.shader_profile_index(p)))
                @choose=move |i| wiz.profiles.with_untracked(|p| wiz.edit(|f| f.choose_shader_profile(p, i)))
                is_default=get(wiz, Form::shader_profile_is_default)
                @reset=move |()| wiz.edit(Form::reset_shader_profile)
            />
        </Column>
    }
}

#[component]
fn AudioPage() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Column gap=Spacing::Md>
            <Picker
                label="Sound card"
                options=get(wiz, |f| labels(f.sound_choices(), |c| c.label()))
                selected=get(wiz, |f| index_of(f.sound_choices(), f.sound()))
                @choose=move |i| wiz.edit(|f| f.choose_sound(f.sound_choices()[i]))
                is_default=get(wiz, Form::sound_is_default)
                @reset=move |()| wiz.edit(Form::reset_sound)
            />
            <AccelLine note=get(wiz, |f| (f.sound_warning().unwrap_or_default().to_owned(), true))/>
            <Note text=get(wiz, |f| joined(f.sound_notes()))/>
            <Show when=get(wiz, Form::music_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Music (MIDI)"
                        options=get(wiz, |f| labels(f.music_choices(), |m| m.label()))
                        selected=get(wiz, |f| index_of(f.music_choices(), f.music()))
                        @choose=move |i| wiz.edit(|f| f.choose_music(f.music_choices()[i]))
                        is_default=get(wiz, Form::music_is_default)
                        @reset=move |()| wiz.edit(Form::reset_music)
                    />
                    <Note text=get(wiz, |f| joined(f.music_notes()))/>
                </Column>
            </Show>
            <Show when=get(wiz, Form::soundfont_applies)>
                <PathField
                    label_width=LABEL_W
                    label="SoundFont (optional)"
                    filter=SOUNDFONT_FILTER
                    value=get(wiz, |f| f.soundfont.clone())
                    @edit=move |p| wiz.edit(|f| f.soundfont = p)
                />
            </Show>
            <Show when=get(wiz, Form::mt32_roms_applies)>
                <PathField
                    label_width=LABEL_W
                    label="MT-32 ROMs"
                    folder=true
                    placeholder="Folder with your CM-32L control and PCM ROMs"
                    value=get(wiz, |f| f.mt32_roms.clone())
                    error=get(wiz, |f| f.field_error(Field::Mt32Roms))
                    @edit=move |p| wiz.edit(|f| f.mt32_roms = p)
                />
            </Show>
            <Show when=get(wiz, Form::pc_speaker_applies)>
                <Column gap=Spacing::Md>
                    <Checkbox checked=get(wiz, Form::pc_speaker) @change=move |on| wiz.edit(|f| f.choose_pc_speaker(on))>
                        {PC_SPEAKER_LABEL}
                    </Checkbox>
                    <Note text=get(wiz, |f| joined(f.pc_speaker_notes()))/>
                </Column>
            </Show>
        </Column>
    }
}

#[component]
fn InputPage() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Column gap=Spacing::Md>
            <Show when=get(wiz, Form::pad_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Gamepad"
                        options=get(wiz, |f| labels(f.pad_choices(), |p| p.label()))
                        selected=get(wiz, |f| index_of(f.pad_choices(), f.pad()))
                        @choose=move |i| wiz.edit(|f| f.choose_pad(f.pad_choices()[i]))
                        is_default=get(wiz, Form::pad_is_default)
                        @reset=move |()| wiz.edit(Form::reset_pad)
                    />
                    <AccelLine note=get(wiz, |f| (f.pad_warning().unwrap_or_default().to_owned(), true))/>
                    <AccelLine note=get(wiz, |f| (f.pad_sandbox_note().unwrap_or_default().to_owned(), true))/>
                    <Note text=get(wiz, |f| joined(f.pad_notes()))/>
                </Column>
            </Show>
            <Checkbox checked=get(wiz, Form::seamless_mouse) @change=move |on| wiz.edit(|f| f.choose_seamless_mouse(on))>
                "Seamless mouse"
            </Checkbox>
            <Note text=get(wiz, |f| joined(f.seamless_mouse_notes()))/>
            // Windows 11's clipboard shared with this computer (M23)
            <Show when=get(wiz, Form::integration_applies)>
                <Column gap=Spacing::Md>
                    <Checkbox checked=get(wiz, |f| f.clipboard) @change=move |on| wiz.edit(|f| f.clipboard = on)>
                        "Clipboard"
                    </Checkbox>
                    <Note text=get(wiz, |f| joined(f.clipboard_notes()))/>
                </Column>
            </Show>
        </Column>
    }
}

/// A new machine's one page (user, 2026-12-10): what every machine needs,
/// the rest at the family's defaults. The same fields as the whole form's,
/// on the same `Form`, so Advanced shows what was chosen here and Quick
/// keeps what was chosen there. The disk is a new one.
#[component]
fn QuickPage() -> impl View {
    view! {
        <Column gap=Spacing::Md>
            <GeneralPage/>
            <VideoMemory/>
            <NewDiskSize/>
            <Networking/>
            <CdInDrive label="Install CD"/>
            <FloppyInDrive/>
        </Column>
    }
}

/// Our adapter's video memory, where it is a choice (Windows XP).
#[component]
fn VideoMemory() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Show when=get(wiz, Form::video_memory_applies)>
            <Column gap=Spacing::Md>
                <Picker
                    label=VIDEO_MEMORY_LABEL
                    options=get(wiz, Form::video_memory_labels)
                    selected=get(wiz, |f| index_of(f.video_memory_choices(), f.video_memory_mb()))
                    @choose=move |i| wiz.edit(|f| f.choose_video_memory_mb(f.video_memory_choices()[i]))
                    is_default=get(wiz, Form::video_memory_is_default)
                    @reset=move |()| wiz.edit(Form::reset_video_memory)
                />
                <AccelLine note=get(wiz, |f| accel(f.video_memory_note()))/>
            </Column>
        </Show>
    }
}

/// The networking checkbox and what it means.
#[component]
fn Networking() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Column gap=Spacing::Md>
            <Checkbox checked=get(wiz, Form::network) @change=move |on| wiz.edit(|f| f.choose_network(on))>
                "Networking"
            </Checkbox>
            <Note text=get(wiz, |f| joined(f.network_notes()))/>
        </Column>
    }
}

/// A new disk's size.
#[component]
fn NewDiskSize() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Row gap=Spacing::Sm align=Align::Center>
            <Text width=LABEL_W>"New disk size (GB)"</Text>
            <NumberInput
                label="New disk size (GB)"
                width=FIELD_W
                range_with=(1, 128)
                value=get(wiz, |f| f.disk_size_gb as i32)
                @change=move |gb| wiz.edit(|f| f.disk_size_gb = gb.max(1) as u32)
            />
        </Row>
    }
}

/// The CD in the shelf's drive at the first start, under the page's
/// label: the quick page calls it the install CD (user).
#[component]
fn CdInDrive(label: &'static str) -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <PathField
            label_width=LABEL_W
            label=label
            filter=MEDIA_FILTER
            value=get(wiz, |f| f.install_media.clone())
            @edit=move |p| wiz.edit(|f| f.install_media = p)
        />
    }
}

/// The floppy in A:, for the families that have a floppy drive.
#[component]
fn FloppyInDrive() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Show when=get(wiz, Form::floppy_applies)>
            <PathField
                label_width=LABEL_W
                label="Floppy (optional)"
                filter=FLOPPY_FILTER
                value=get(wiz, |f| f.floppy.clone())
                @edit=move |p| wiz.edit(|f| f.floppy = p)
            />
        </Show>
    }
}

#[component]
fn NetworkPage() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Column gap=Spacing::Md>
            <Networking/>
            // Windows 11's shared folder (M23)
            <Show when=get(wiz, Form::integration_applies)>
                <PathField
                    label_width=LABEL_W
                    label="Shared folder"
                    folder=true
                    placeholder="A folder of this computer's, for Windows to use"
                    value=get(wiz, |f| f.shared_folder.clone())
                    @edit=move |p| wiz.edit(|f| f.shared_folder = p)
                />
                <Note text=get(wiz, |f| joined(f.shared_folder_notes()))/>
            </Show>
        </Column>
    }
}

#[component]
fn StoragePage() -> impl View {
    let wiz = use_store::<Wizard>();
    view! {
        <Column gap=Spacing::Md>
            <Show when=move || !wiz.read(Form::is_editing)>
                <Checkbox checked=get(wiz, |f| f.existing_disk) @change=move |on| wiz.edit(|f| f.existing_disk = on)>
                    "Use an existing disk image"
                </Checkbox>
            </Show>
            <Show when=move || wiz.read(|f| f.is_editing() || f.existing_disk)>
                <PathField
                    label_width=LABEL_W
                    label="Disk path"
                    filter=DISK_FILTER
                    value=get(wiz, |f| f.disk_path.clone())
                    error=get(wiz, |f| f.field_error(Field::DiskPath))
                    @edit=move |p| wiz.edit(|f| f.disk_path = p)
                />
            </Show>
            <Show when=move || wiz.read(|f| !f.is_editing() && !f.existing_disk)>
                <NewDiskSize/>
            </Show>
            <CdInDrive label="CD in drive (optional)"/>
            <Show when=get(wiz, Form::host_drive_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Real CD/DVD drive"
                        resettable=false
                        options=get(wiz, Form::host_drive_labels)
                        selected=get(wiz, Form::host_drive_index)
                        enabled=get(wiz, Form::host_drive_enabled)
                        @choose=move |i| wiz.edit(|f| f.choose_host_drive(i))
                    />
                    <AccelLine note=get(wiz, |f| (f.host_drive_note().to_owned(), f.host_drive_note_warning()))/>
                    <Show when=get(wiz, Form::host_drive_speed_applies)>
                        <Picker
                            label="Drive speed"
                            resettable=false
                            options=get(wiz, Form::host_drive_speed_labels)
                            selected=get(wiz, Form::host_drive_speed_index)
                            @choose=move |i| wiz.edit(|f| f.choose_host_drive_speed(i))
                        />
                        <Note text=get(wiz, |f| f.host_drive_speed_note().to_owned())/>
                    </Show>
                    <Show when=get(wiz, Form::host_drive_first_applies)>
                        <Checkbox
                            checked=get(wiz, Form::host_drive_first)
                            @change=move |on| wiz.edit(|f| f.choose_host_drive_first(on))
                        >{HOST_DRIVE_FIRST_LABEL}</Checkbox>
                        <Note text=get(wiz, |f| f.host_drive_first_note().to_owned())/>
                    </Show>
                </Column>
            </Show>
            <FloppyInDrive/>
            <Show when=get(wiz, Form::boot_applies)>
                <Column gap=Spacing::Md>
                    <Picker
                        label="Boot from"
                        resettable=false
                        options=labels(&Boot::ALL, Boot::label)
                        selected=get(wiz, |f| index_of(&Boot::ALL, f.boot))
                        @choose=move |i| wiz.edit(|f| f.boot = Boot::ALL[i])
                    />
                    <Note text=get(wiz, |f| f.boot_note().unwrap_or_default().to_owned())/>
                </Column>
            </Show>
        </Column>
    }
}
