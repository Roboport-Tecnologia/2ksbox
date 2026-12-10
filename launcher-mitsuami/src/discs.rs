//! The disc shelf, over `launcher_core::shelf::Shelf`: opened on its own
//! it manages the shared shelf (add, rename, remove); opened from a
//! machine's "Discs" it also shows that machine's drive as a card above
//! the shelf, and each row's ▶ puts that disc in it. The rules are the
//! core's: Insert and Eject set the disc the machine boots with and, while
//! it runs, swap the disc now as well, and the card shows what the drive
//! holds at this moment, polled, because the guest swaps discs too.
//!
//! Rows are keyed by the disc's path and read their fields by it: the
//! shelf is kept in label order, so a row number is only good until the
//! next edit.
//!
//! A label is edited in place, opened by a double click on it (or off
//! macOS the pencil beside it), and written when Enter
//! is pressed, when the field loses focus, or when the window closes with
//! the edit still in it: the core
//! re-sorts the shelf on every label change, so writing each keystroke
//! would move the row being typed in. Escape drops the edit; only an
//! Escape outside the field closes the window.

use crate::machines::Library;
use crate::machines::icons;
use launcher_core::browse;
use launcher_core::disc_library::{self, DISC_FILTER, DiscKind};
use launcher_core::installer;
use launcher_core::shelf::Shelf;
use mitsuami::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Discs {
    model: Signal<Shelf>,
    /// The disc whose label is being edited, and what is typed so far.
    editing: Signal<Option<(PathBuf, String)>>,
    /// Something droppable is over the shelf.
    drop_over: Signal<bool>,
}

impl Store for Discs {
    fn create() -> Discs {
        Discs { model: signal(Shelf::default()), editing: signal(None), drop_over: signal(false) }
    }
}

impl Discs {
    fn read<R>(&self, f: impl FnOnce(&Shelf) -> R) -> R {
        self.model.with(f)
    }

    /// A library edit, written straight away: a shelf is a list of things
    /// you own, not a document being drafted (`shelf.rs`).
    fn edit(&self, f: impl FnOnce(&mut Shelf)) {
        self.model.update(|shelf| {
            f(shelf);
            shelf.flush_reporting();
        });
    }

    pub fn open_library(&self, library: Library) {
        self.editing.set(None);
        let path = library.disc_library_path();
        self.model.update(|s| s.open_library(&path));
    }

    pub fn open_for(&self, bundle: PathBuf, library: Library) {
        self.editing.set(None);
        let path = library.disc_library_path();
        self.model.update(|s| s.open_for_path(bundle, &path));
    }

    pub fn add(&self, path: &Path) {
        let path = path.to_path_buf();
        self.edit(|s| s.add(path));
    }

    pub fn insert(&self, path: &Path) {
        self.edit(|s| s.insert(path));
    }

    /// What the running machine's drive holds, asked every two seconds
    /// while a machine's shelf is up. The window is only touched when the
    /// answer changed.
    async fn poll(self) {
        loop {
            sleep(Duration::from_secs(2)).await;
            if !self.model.with_untracked(|s| s.open && s.for_machine()) {
                continue;
            }
            let probe = self.model.with_untracked(Shelf::probe_live);
            if self.model.with_untracked(|s| s.live_changed(&probe)) {
                self.model.update(|s| s.apply_live(probe));
            }
        }
    }

    /// Pick a game's installer in the platform's dialog and unpack it.
    fn pick_installer(&self, library: Library) {
        let mut request = OpenFile::new()
            .title(installer::PICK_TITLE)
            .filter(FileFilter::new(installer::FILTER.0, browse::extensions(installer::FILTER)))
            .filter(FileFilter::all("All files"));
        if let Some(start) = browse::browse_start("", None) {
            request = request.start_folder(start);
        }
        let discs = *self;
        // In the store's scope, not the caller's (`Shaders::download`).
        self.spawn(async move {
            if let Some(path) = open_file(request).await.unwrap_or_default().into_iter().next() {
                let path = browse::picked(&path);
                browse::remember(&path);
                crate::path_field::grant_companions(&path).await;
                discs.unpack(&path, library);
            }
        });
    }

    /// Unpack an installer into a folder on the shelf (`installer.rs`),
    /// polling its thread until it ends. The window may close meanwhile;
    /// the folder still lands on the shelf, and a running machine's drive
    /// hears of it.
    fn unpack(&self, path: &Path, library: Library) {
        self.model.update(|s| s.unpack_installer(path));
        if !self.model.with_untracked(Shelf::unpacking) {
            return;
        }
        let discs = *self;
        // In the store's scope, not the caller's (`Shaders::download`).
        self.spawn(async move {
            loop {
                sleep(Duration::from_millis(300)).await;
                let mut ended = false;
                discs.edit(|s| ended = s.poll_unpack());
                if ended {
                    break;
                }
            }
            if !discs.model.with_untracked(|s| s.open) {
                library.republish_shelf();
            }
        });
    }

    /// Turn a disc's label into a field, filled with the label.
    fn start_rename(&self, path: &Path) {
        let label = self.read(|s| s.discs().iter().find(|d| d.path == path).map(|d| d.label.clone()));
        if let Some(label) = label {
            self.editing.set(Some((path.to_path_buf(), label)));
        }
    }

    fn remove(&self, path: &Path) {
        self.editing.update(|e| {
            if e.as_ref().is_some_and(|(p, _)| p == path) {
                *e = None;
            }
        });
        self.edit(|s| s.remove(path));
    }

    /// Drop the label being edited, as Escape does in the field: the label
    /// stays as it was. The field's blur that follows finds nothing to write.
    fn cancel_label(&self) {
        self.editing.set(None);
    }

    /// Write the label being edited, if any.
    fn commit_label(&self) {
        let Some((path, label)) = self.editing.get_untracked() else { return };
        self.editing.set(None);
        self.edit(|s| {
            if let Some(row) = s.discs().iter().position(|d| d.path == path) {
                s.set_label(row, label.trim());
            }
        });
    }

    /// Close the window: write a label still being typed, then tell the
    /// machine list what changed (the boot disc shows there, and a
    /// running machine's guest reads the shelf through its drive).
    fn close(&self, library: Library) {
        self.commit_label();
        let mut saved = false;
        self.model.update(|s| {
            s.open = false;
            saved = s.take_saved();
        });
        library.refresh();
        if saved {
            library.republish_shelf();
        }
    }

    /// Add a disc image or a folder, picked in the platform's dialog. It
    /// is on the shelf as soon as the dialog closes.
    fn pick(&self, folder: bool) {
        let mut request = if folder {
            OpenFile::new().title("Share a folder with the guest").directories()
        } else {
            OpenFile::new()
                .title("Add a disc image")
                .multiple()
                .filter(FileFilter::new(DISC_FILTER.0, browse::extensions(DISC_FILTER)))
                .filter(FileFilter::all("All files"))
        };
        if let Some(start) = browse::browse_start("", None) {
            request = request.start_folder(start);
        }
        let discs = *self;
        // In the store's scope, not the caller's (`Shaders::download`).
        self.spawn(async move {
            for path in open_file(request).await.unwrap_or_default() {
                let path = browse::picked(&path);
                browse::remember(&path);
                crate::path_field::grant_companions(&path).await;
                discs.add(&path);
            }
        });
    }
}

fn kind_icon(kind: DiscKind) -> &'static str {
    match kind {
        DiscKind::Disc => icons::DISCS,
        DiscKind::Folder => icons::FOLDER,
        DiscKind::GuestTools => icons::TOOLS,
    }
}

#[component]
pub fn DiscShelfWindow() -> impl View {
    let discs = use_store::<Discs>();
    let library = use_store::<Library>();
    // The window's task, which ends with it.
    spawn_local(discs.poll());
    let has_guest_tools = disc_library::guest_tools_iso().is_some();
    let add_menu = move || {
        (
            MenuItem::new("Disc image…").on_select(move || discs.pick(false)),
            MenuItem::new("Folder as disc…").on_select(move || discs.pick(true)),
            MenuItem::new(installer::MENU_ITEM)
                .enabled(move || !discs.read(Shelf::unpacking))
                .on_select(move || discs.pick_installer(library)),
            MenuSeparator::new(),
            MenuItem::new("Guest tools ISO")
                .enabled(has_guest_tools)
                .checked(move || discs.read(Shelf::has_guest_tools))
                .on_select(move || discs.edit(Shelf::add_guest_tools)),
        )
    };
    view! {
        <Window
            title=move || discs.read(Shelf::title)
            size=Size::new(760.0, 620.0)
            min_size=Size::new(560.0, 420.0)
            modal=Modality::Application
            open=move || discs.read(|s| s.open)
            @close_request=move || discs.close(library)
        >
            <Column grow=1.0 min_height=0>
                {crate::shot::arm(&["discs", "shelf"])}
                // The drive and the heading stay while the rows scroll: on
                // macOS in the title bar's glass, the rows blurred under it,
                // where the glass's hard edge is the line between them
                // (user).
                <Column header=true header_edge=HeaderEdge::Hard shrink=0.0>
                    <Column padding_top=Spacing::Xl padding_bottom=Spacing::Lg gap=Spacing::Lg>
                        <Show when=move || discs.read(Shelf::for_machine)>
                            <DriveCard/>
                        </Show>
                        <Row margin_x=Spacing::Xl shrink=0.0 gap=Spacing::Sm align=Align::Center>
                            <Text text_style=TextStyle::Headline>"Library"</Text>
                            <Text text_style=TextStyle::Caption color=Color::SecondaryLabel grow=1.0>
                                {move || discs.read(Shelf::count_label)}
                            </Text>
                            <MenuButton icon=icons::NEW menu=add_menu()>"Add"</MenuButton>
                        </Row>
                        <Show when=move || discs.read(Shelf::unpacking)>
                            <Column margin_x=Spacing::Xl gap=Spacing::Xs>
                                <Progress
                                    label="Unpacking"
                                    value=move || discs.read(|s| s.unpack_progress().map_or(0.0, |(done, total)| {
                                        if total == 0 { 1.0 } else { done as f64 / total as f64 }
                                    }))
                                />
                                <Text text_style=TextStyle::Caption>{move || discs.read(Shelf::unpack_label)}</Text>
                            </Column>
                        </Show>
                    </Column>
                    <Show when=move || !cfg!(target_os = "macos") && !discs.read(|s| s.discs().is_empty())>
                        <Separator/>
                    </Show>
                </Column>
                <Show when=move || discs.read(|s| s.discs().is_empty()) fallback=|| view! { <DiscList/> }>
                    <Column margin_x=Spacing::Xl grow=1.0 align=Align::Center justify=Justify::Center>
                        <Text color=Color::SecondaryLabel>"No discs yet."</Text>
                    </Column>
                </Show>
                <Column padding_top=Spacing::Lg padding_bottom=Spacing::Xl gap=Spacing::Lg shrink=0.0>
                    // On its own under the list, as in the design.
                    <Group
                        margin_x=Spacing::Xl
                        shrink=0.0
                        file_drop={FileDrop::extensions(DISC_FILTER.1.iter().chain(installer::FILTER.1).copied()).and_folders()}
                        @drop={move |paths: Vec<PathBuf>| {
                            discs.drop_over.set(false);
                            for path in paths {
                                // In the portal Flatpak a drop's grant
                                // ends with the session: its folder is
                                // asked for first (`grant_drop`).
                                spawn_local(async move {
                                    let path = crate::path_field::grant_drop(&path).await;
                                    if installer::looks_like_installer(&path) {
                                        // As a pick does: its slices granted first.
                                        crate::path_field::grant_companions(&path).await;
                                        discs.unpack(&path, library);
                                    } else {
                                        discs.add(&path);
                                    }
                                });
                            }
                        }}
                        @drop_hover={move |over: bool| discs.drop_over.set(over)}
                    >
                        <Row gap=Spacing::Sm align=Align::Center justify=Justify::Center padding_y=Spacing::Sm>
                            <Icon name=icons::DOWNLOAD color=Color::SecondaryLabel icon_size=16.0 />
                            <Text color=Color::SecondaryLabel>
                                {move || if discs.drop_over.get() {
                                    "Release to add"
                                } else {
                                    "Drop disc images, folders or game installers here"
                                }.to_owned()}
                            </Text>
                        </Row>
                    </Group>
                    <Show when=move || discs.read(|s| s.error().is_some())>
                        <Text margin_x=Spacing::Xl color=Color::Error>{move || discs.read(|s| s.error().unwrap_or_default().to_owned())}</Text>
                    </Show>
                </Column>
            </Column>
        </Window>
    }
}

/// The machine's drive: the disc in it, or an empty tray, and Eject.
#[component]
fn DriveCard() -> impl View {
    let discs = use_store::<Discs>();
    let card = move || discs.read(Shelf::drive_card);
    let has_disc = move || card().is_some_and(|c| c.kind.is_some());
    view! {
        <Group margin_x=Spacing::Xl shrink=0.0>
            // Room after Eject, past the box's own inset (user).
            <Row gap=Spacing::Md padding_end=Spacing::Sm align=Align::Center>
                <Icon
                    name=move || card().and_then(|c| c.kind).map_or(icons::DISCS, kind_icon).to_owned()
                    color=move || if has_disc() { Color::Accent } else { Color::SecondaryLabel }
                    icon_size=32.0
                />
                <Column gap=Spacing::None grow=1.0 min_width=0>
                    <Text text_style=TextStyle::Title max_lines=1>{move || card().map(|c| c.title).unwrap_or_default()}</Text>
                    <Text text_style=TextStyle::Caption color=Color::SecondaryLabel max_lines=1 truncation=Truncation::Middle>
                        {move || card().map(|c| c.detail).unwrap_or_default()}
                    </Text>
                </Column>
                <Show when=has_disc>
                    <Button icon=icons::EJECT @click=move || discs.edit(Shelf::eject)>"Eject"</Button>
                </Show>
            </Row>
        </Group>
    }
}

#[component]
fn DiscList() -> impl View {
    let discs = use_store::<Discs>();
    view! {
        // A plain column on the window's own background, not a `List`,
        // which every platform draws as a framed box (user), between
        // separators across the window (user), the top one the header's.
        <Column grow=1.0 min_height=0>
            <ScrollView grow=1.0 min_height=0>
                <Column padding_x=Spacing::Xl padding_y=Spacing::Sm gap=Spacing::Sm>
                    <For
                        each=move || discs.read(|s| s.discs().iter().map(|d| d.path.clone()).collect::<Vec<_>>())
                        key=|p: &PathBuf| p.clone()
                        let:path
                    >
                        <DiscRow path=path/>
                    </For>
                </Column>
            </ScrollView>
            <Separator/>
        </Column>
    }
}

/// One disc: its kind, its label, renamed by a double click on it (and
/// off macOS a pencil shown while the pointer is over the row), what it is
/// and where it lives, then ▶ (or "In drive") on a machine's shelf, and
/// Remove. A right click offers the same, which is the keyboard's way to
/// Rename, since a keyboard never double-clicks or hovers.
#[component]
fn DiscRow(path: PathBuf) -> impl View {
    let discs = use_store::<Discs>();
    let full = path.display().to_string();
    let path = std::rc::Rc::new(path);
    let p = {
        let path = path.clone();
        move || path.clone()
    };
    let (p1, p2, p3, p4, p5, p6, p7) = (p(), p(), p(), p(), p(), p(), p());
    let (m1, m2, m3) = (p(), p(), p());
    let hovered = signal(false);
    let row = move |path: &Path| discs.read(|s| s.discs().iter().position(|d| d.path == path));
    let field = move |path: &Path, f: fn(&Shelf, usize) -> String| discs.read(|s| row(path).map(|r| f(s, r))).unwrap_or_default();
    let editing = {
        let path = p1.clone();
        move || discs.editing.with(|e| e.as_ref().is_some_and(|(p, _)| p == path.as_ref()))
    };
    // The label's field, focused with its text selected when the pencil
    // opens it.
    let field_ref = node_ref();
    let in_drive = {
        let path = p2.clone();
        move || discs.read(|s| row(&path).is_some_and(|r| s.row_in_drive(r)))
    };
    let menu = (
        MenuItem::new("Rename").on_select(move || {
            discs.start_rename(&m1);
            field_ref.select_text(0..usize::MAX);
        }),
        MenuItem::new("Insert")
            .enabled({
                let in_drive = in_drive.clone();
                move || discs.read(Shelf::for_machine) && !in_drive()
            })
            .on_select(move || discs.insert(&m2)),
        MenuSeparator::new(),
        MenuItem::new("Remove from shelf").on_select(move || discs.remove(&m3)),
    );
    view! {
        <Row
            padding_y=Spacing::Sm
            gap=Spacing::Lg
            align=Align::Center
            tooltip=full
            context_menu=menu
            @hover=move |over| hovered.set(over)
        >
            <Icon name={let path = p3.clone(); move || {
                discs.read(|s| row(&path).and_then(|r| s.row_kind(r))).map_or(icons::DISCS, kind_icon).to_owned()
            }} color=Color::SecondaryLabel icon_size=20.0 />
            <Column gap=Spacing::None grow=1.0 min_width=0>
                <Show when={editing.clone()} fallback={let path = p4.clone(); move || {
                    let path = path.clone();
                    let label = {
                        let path = path.clone();
                        move || field(&path, |s, r| s.discs()[r].label.clone())
                    };
                    let renamed = path.clone();
                    // A double click on the label renames it in place, as
                    // Finder's names do. Elsewhere a pencil floats past its
                    // end too, taking no room in the row, and shows while
                    // the row is hovered; macOS has none (user).
                    view! {
                        <Row
                            align_self=Align::Start
                            min_width=0
                            @double_click=move || {
                                discs.start_rename(&renamed);
                                field_ref.select_text(0..usize::MAX);
                            }
                        >
                            <Text max_lines=1 shrink=1.0 min_width=0>{label}</Text>
                            <Button
                                absolute
                                start={Length::Percent(100.0)}
                                top={Length::Px(-7.0)}
                                margin_start=Spacing::Xs
                                hidden=move || cfg!(target_os = "macos") || !hovered.get()
                                icon=icons::EDIT
                                icon_only=true
                                button_style=ButtonStyle::Borderless
                                tooltip="Rename"
                                @click=move || {
                                    discs.start_rename(&path);
                                    // Asked before the field is built, done once it is.
                                    field_ref.select_text(0..usize::MAX);
                                }
                            >"Rename"</Button>
                        </Row>
                    }
                }}>
                    // Escape in the field drops the edit, and only a second
                    // one closes the window (user).
                    {Column::new().on_key(Key::Escape, move || discs.cancel_label()).child(view! {
                        <TextInput
                            a11y_label="Label"
                            node_ref=field_ref
                            native=inline_field()
                            value=move || discs.editing.with(|e| e.as_ref().map(|(_, t)| t.clone()).unwrap_or_default())
                            @input=move |text| discs.editing.update(|e| {
                                if let Some((_, typed)) = e {
                                    *typed = text;
                                }
                            })
                            @submit=move || discs.commit_label()
                            @blur=move || discs.commit_label()
                        />
                    })}
                </Show>
                <Text text_style=TextStyle::Caption color=Color::SecondaryLabel max_lines=1 truncation=Truncation::Middle>
                    {let path = p5.clone(); move || field(&path, Shelf::row_detail)}
                </Text>
            </Column>
            <Show when=move || discs.read(Shelf::for_machine)>
                <Show when={in_drive.clone()} fallback={let path = p6.clone(); move || {
                    let path = path.clone();
                    view! {
                        <Button
                            icon=icons::START
                            icon_only=true
                            tooltip="Insert"
                            @click=move || discs.insert(&path)
                        >"Insert"</Button>
                    }
                }}>
                    <Text text_style=TextStyle::Caption color=Color::Accent max_lines=1 shrink=0.0>"In drive"</Text>
                </Show>
            </Show>
            <Button
                icon=icons::TRASH
                icon_only=true
                button_style=ButtonStyle::Borderless
                tooltip="Remove from shelf"
                @click=move || discs.remove(&p7)
            >"Remove"</Button>
        </Row>
    }
}

/// The label's field drawn in place on macOS, with no border round it, as
/// Finder's names are renamed (user).
fn inline_field() -> Tweak<TextInput> {
    platform! {
        macos => mitsuami::appkit::tweak(|f: &mitsuami::appkit::objc2_app_kit::NSTextField| f.setBezeled(false)),
        _ => Tweak::none(),
    }
}
