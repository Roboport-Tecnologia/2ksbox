//! The first-run shader offer (`launcher_core::firstrun`): on the first
//! start of a launcher with no preset collection, a question; after a
//! yes, a small progress bar in the machine window's toolbar; then
//! what came of it. The steps and every sentence are the core's. The
//! question and the outcome are the platform's own alert.
//!
//! Before it, until one is chosen, the question of where the machines
//! go (`launcher_core::library::needs_dir`): an alert, then a folder
//! dialog, so the two never stand on each other.
//!
//! `LAUNCHER_SCREEN=firstrun[:<answers>]` scripts the alerts instead:
//! each one prints what it would have shown and takes the next answer
//! (`yes`, `no`, `retry`, `cancel`, `ok`; for the machines folder
//! `choose` followed by the folder, or by `cancel` for a folder dialog
//! cancelled), since a native alert can't be pressed headless. With no
//! answer left it leaves the question up.

use crate::machines::Library;
use crate::shaders::Shaders;
use launcher_core::firstrun::{FirstRun, Message, Step};
use launcher_core::{library as machines_folder, shader_library};
use mitsuami::core::{CurrentWindow, NodeId, Ui};
use mitsuami::prelude::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Offer {
    model: Signal<FirstRun>,
    /// The toolbar bar's label (the core's headline), while a download runs.
    pub progress: Signal<Option<String>>,
}

impl Store for Offer {
    fn create() -> Offer {
        Offer { model: signal(FirstRun::silent()), progress: signal(None) }
    }
}

/// Where the answers come from: the platform's alert, or a script.
#[derive(Clone)]
enum Answers {
    /// The platform's alert, over this window.
    Alert(Ui, NodeId),
    Script(Rc<RefCell<VecDeque<String>>>),
}

impl Answers {
    /// Show `message` with `buttons` and return the index answered, or
    /// `None` when a script has run out (the question stays up).
    async fn ask(&self, message: &Message, buttons: &[&str], style: AlertStyle) -> Option<usize> {
        match self {
            Answers::Alert(ui, window) => {
                let mut request = Alert::new(message.headline.clone()).message(message.detail.clone()).style(style);
                for button in buttons {
                    request = request.button(*button);
                }
                Some(ui.alert(Some(*window), request).await)
            }
            Answers::Script(script) => {
                let detail = message.detail.replace('\n', " ");
                eprintln!("[launcher] firstrun {:?}: {} | {detail} [{}]", message.step, message.headline, buttons.join("/"));
                let answer = script.borrow_mut().pop_front()?;
                // A button by its name or its first word ("choose").
                let first = |b: &str| b.split(' ').next().unwrap_or(b).eq_ignore_ascii_case(&answer);
                let index = buttons.iter().position(|b| b.eq_ignore_ascii_case(&answer) || first(b));
                eprintln!("[launcher] firstrun answered {answer}");
                Some(index.unwrap_or(buttons.len() - 1))
            }
        }
    }
}

impl Offer {
    fn state(&self) -> Message {
        let mut message = None;
        self.model.update(|m| message = Some(m.state()));
        message.expect("set by the update")
    }

    /// Ask, on a launcher that has never been asked and has no presets.
    /// `script` is the headless screen's answers, `None` for the alerts.
    pub fn start(&self, library: Library, shaders: Shaders, script: Option<&str>) {
        self.model.set(FirstRun::check(shader_library::default_dir()));
        let answers = match script {
            Some(script) => {
                eprintln!("[launcher] firstrun: open={}", self.model.with_untracked(FirstRun::open));
                let words = script.split(',').filter(|w| !w.is_empty()).map(str::to_owned).collect();
                Answers::Script(Rc::new(RefCell::new(words)))
            }
            None => match (inject::<Ui>(), inject::<CurrentWindow>()) {
                (Some(ui), Some(CurrentWindow(window))) => Answers::Alert(ui, window),
                _ => return,
            },
        };
        if !self.model.with_untracked(FirstRun::open) && !machines_folder::needs_dir() {
            return;
        }
        let offer = *self;
        spawn_local(async move {
            // Not before the backend has made the window. Kirigami's alert
            // sits in a window's overlay, and with no window it answers its
            // last button at once, which the core recorded as a "no": a KDE
            // start never offered the download (user report). A tick runs
            // the ready tasks before it commits (which makes the window),
            // and a zero sleep is ready on its first poll, so it's a timer
            // that puts the question after the first commit.
            sleep(Duration::from_millis(1)).await;
            offer.run(answers, library, shaders).await
        });
    }

    async fn run(self, answers: Answers, library: Library, shaders: Shaders) {
        if machines_folder::needs_dir() {
            Self::ask_folder(&answers, library).await;
        }
        loop {
            let message = self.state();
            match message.step {
                Step::Idle => break,
                Step::Asking => match answers.ask(&message, &["Yes", "No"], AlertStyle::Info).await {
                    Some(0) => self.model.update(FirstRun::accept),
                    Some(_) => self.model.update(FirstRun::decline),
                    None => return,
                },
                Step::Downloading => {
                    self.progress.set(Some(message.headline.clone()));
                    sleep(Duration::from_millis(300)).await;
                }
                Step::Failed => {
                    self.progress.set(None);
                    match answers.ask(&message, &["Retry", "Cancel"], AlertStyle::Warning).await {
                        Some(0) => self.model.update(FirstRun::retry),
                        Some(_) => self.model.update(FirstRun::dismiss),
                        None => return,
                    }
                }
                Step::Done => {
                    self.progress.set(None);
                    // A collection and the starter profiles just landed:
                    // the profile manager's cached answer and the list's
                    // Shader column are stale.
                    shaders.presets_changed();
                    library.refresh();
                    if answers.ask(&message, &["OK"], AlertStyle::Info).await.is_none() {
                        return;
                    }
                    self.model.update(FirstRun::dismiss);
                }
            }
        }
        if let Answers::Script(_) = answers {
            eprintln!("[launcher] firstrun settled: open={}", self.model.with_untracked(FirstRun::open));
        }
    }

    /// Where the machines go: the question's one answer, "Choose
    /// Folder…", opens the folder dialog. There is no default folder
    /// (user, 2026-12-10): a dialog cancelled leaves the library with
    /// none, which says so and asks again from its own button.
    async fn ask_folder(answers: &Answers, library: Library) {
        let q = machines_folder::question();
        let message = Message { step: Step::Asking, headline: q.headline.into(), detail: q.detail.into() };
        if answers.ask(&message, &[q.choose], AlertStyle::Info).await.is_none() {
            return;
        }
        match answers {
            Answers::Alert(..) => library.choose_dir().await,
            // The folder a dialog would have handed back: the next word,
            // `cancel` for none.
            Answers::Script(script) => {
                let Some(dir) = script.borrow_mut().pop_front() else { return };
                if dir == "cancel" {
                    eprintln!("[launcher] firstrun machines folder: none chosen");
                    return;
                }
                eprintln!("[launcher] firstrun machines folder {dir}");
                library.use_dir(std::path::Path::new(&dir));
            }
        }
    }
}
