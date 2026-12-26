//! The machine's floppy drive from the player's Floppy menu: the image in
//! the drive, Eject, and an image picked here, which goes in at once.
//! There is no floppy shelf (user, 2026-12-26). The model is
//! `launcher_core::floppy`, and it works as the Disc menu's does
//! (`discs.rs`): a change swaps the running drive through the machine's
//! monitor and sets the floppy it starts with, on a thread of its own.
//! The menu follows the bundle's file (`watch.rs`), which every change
//! writes; a guest cannot eject a floppy.

use crate::wake::Wake;
use crate::watch;
use launcher_core::browse;
use launcher_core::floppy::{self, Floppy};
use launcher_core::wizard::FLOPPY_FILTER;
use mitsuami::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct FloppyDrive {
    bundle: Signal<PathBuf>,
    model: Signal<Floppy>,
}

impl FloppyDrive {
    /// `bundle`'s drive, followed for as long as the window is up. `None`
    /// for a machine without one (Windows 11's).
    pub fn open(bundle: PathBuf) -> Option<FloppyDrive> {
        if !Floppy::applies(&bundle) {
            return None;
        }
        let drive = FloppyDrive { bundle: signal(bundle.clone()), model: signal(Floppy::default()) };
        let changed = Arc::new(Wake::default());
        let watch = watch::watch(&[bundle], &[], &changed);
        spawn_local(async move {
            let _watch = watch;
            loop {
                drive.reload().await;
                changed.next().await;
            }
        });
        Some(drive)
    }

    /// The menu changes only when the drive does.
    async fn reload(self) {
        let bundle = self.bundle.get_untracked();
        let fresh = spawn_blocking(move || Floppy::open(&bundle)).await;
        if self.model.with_untracked(|f| f.drive() != fresh.drive()) {
            self.model.set(fresh);
        }
    }

    fn change(self, f: impl FnOnce(&mut Floppy) + Send + 'static) {
        spawn_local(async move {
            let bundle = self.bundle.get_untracked();
            let floppy = spawn_blocking(move || {
                let mut floppy = Floppy::open(&bundle);
                f(&mut floppy);
                floppy
            })
            .await;
            let error = floppy.error().map(str::to_owned);
            self.model.set(floppy);
            if let Some(error) = error {
                crate::report(floppy::FAILED, error);
            }
        });
    }

    /// An image picked in the platform's dialog, which opens where the
    /// floppy in the drive is: the next disk of a set is beside it.
    fn pick(self) {
        let mut request = OpenFile::new()
            .title(floppy::PICK_TITLE)
            .filter(FileFilter::new(FLOPPY_FILTER.0, browse::extensions(FLOPPY_FILTER)))
            .filter(FileFilter::all("All files"));
        let current = self.model.with_untracked(|f| f.drive().map(|p| p.display().to_string()));
        if let Some(start) = browse::browse_start(&current.unwrap_or_default(), None) {
            request = request.start_folder(start);
        }
        spawn_local(async move {
            let Some(path) = open_file(request).await.and_then(|p| p.into_iter().next()) else { return };
            let path = browse::picked(&path);
            browse::remember(&path);
            self.change(move |f| f.insert(&path));
        });
    }

    pub fn menu(self) -> Menu {
        let menu = Menu::new(floppy::MENU)
            .children_with(move || {
                let (label, full) = self.model.with(|f| (f.menu_label(), f.drive().is_some()));
                vec![MenuItem::new(label).checked(full).enabled(full)]
            })
            .separator()
            .item(
                MenuItem::new(floppy::EJECT_ITEM)
                    .enabled(move || self.model.with(|f| f.drive().is_some()))
                    .on_select(move || self.change(Floppy::eject)),
            );
        if !Floppy::menu_can_pick() {
            return menu;
        }
        menu.separator()
            .item(MenuItem::new(floppy::INSERT_ITEM).on_select(move || self.pick()))
    }
}
