//! The desktop-style Open / Save dialog ([`craft_files::FileDialog`]) in place of the Android
//! picker, for every app on craft-android.
//!
//! [`super::pickers::pick`] queues the request here (from any thread) and wakes the interface;
//! [`crate::Shell`] draws the dialog over the app each frame ([`show`]) and answers the request's
//! channel with the chosen paths, which are real paths the app reads and writes directly. The
//! dialog lists the file system, so it needs access to all files (Android 11 and later, granted
//! once in Android's settings): without it the dialog offers to ask for it or to use the Android
//! picker, and "Other location…" (Drive, other apps' documents) always goes to the Android picker.
//! Android 10 has no such access: there the Android picker is used, as before.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use craft_files::{FileDialog, Mode, Outcome, Places, Request};

use super::pickers::PickKind;

/// A request waiting for the dialog.
struct Pending {
    kind: PickKind,
    title: Option<String>,
    filters: Vec<(String, Vec<String>)>,
    file_name: Option<String>,
    tx: Sender<Vec<PathBuf>>,
}

/// The dialog on screen and the request it answers.
struct Active {
    dialog: FileDialog,
    pending: Pending,
    checked: Instant,
}

static QUEUE: Mutex<VecDeque<Pending>> = Mutex::new(VecDeque::new());
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
/// The app turned the dialog off ([`set_enabled`]).
static DISABLED: AtomicBool = AtomicBool::new(false);
/// Where the recent folders are kept (the app's private storage).
static RECENT_FILE: OnceLock<PathBuf> = OnceLock::new();
/// The Android release, asked once.
static SDK: OnceLock<u32> = OnceLock::new();

/// At most this many recent folders are kept.
const MAX_RECENT: usize = 8;

/// Use the desktop-style dialog (`true`, the default) or always the Android picker.
pub fn set_enabled(enabled: bool) {
    DISABLED.store(!enabled, Ordering::Relaxed);
}

/// Called by [`super::start`] with the app's private storage.
pub(crate) fn init(data_dir: &std::path::Path) {
    let _ = RECENT_FILE.set(data_dir.join("craft-files-recent.txt"));
}

fn sdk() -> u32 {
    *SDK.get_or_init(|| {
        super::bridge::call("sdk", "", None).and_then(|b| String::from_utf8(b).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(0)
    })
}

/// Whether pickers go through the dialog: Android 11 or later (access to all files exists there),
/// unless the app turned it off.
pub(crate) fn enabled() -> bool {
    !DISABLED.load(Ordering::Relaxed) && sdk() >= 30
}

/// Whether the app has access to all files.
fn access() -> bool {
    super::bridge::call("storage_access", "", None).is_some_and(|b| b == b"1")
}

/// Queue a request; the interface shows it on its next frame.
pub(crate) fn request(kind: PickKind, title: Option<&str>, filters: &[(String, Vec<String>)], file_name: Option<&str>, tx: Sender<Vec<PathBuf>>) {
    let pending = Pending { kind, title: title.map(str::to_owned), filters: filters.to_vec(), file_name: file_name.map(str::to_owned), tx };
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner).push_back(pending);
    super::events::wake();
}

fn mode(kind: PickKind) -> Mode {
    match kind {
        PickKind::OpenFile => Mode::Open,
        PickKind::OpenFiles => Mode::OpenMany,
        PickKind::Folder => Mode::Folder,
        PickKind::Folders => Mode::Folders,
        PickKind::Save => Mode::Save,
    }
}

fn recent() -> Vec<PathBuf> {
    let Some(file) = RECENT_FILE.get() else { return Vec::new() };
    std::fs::read_to_string(file).map(|s| s.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
}

/// Remember the folder of what was chosen, most recent first.
fn remember(paths: &[PathBuf], kind: PickKind) {
    let Some(file) = RECENT_FILE.get() else { return };
    let Some(first) = paths.first() else { return };
    let folder = if matches!(kind, PickKind::Folder | PickKind::Folders) { Some(first.clone()) } else { first.parent().map(std::path::Path::to_path_buf) };
    let Some(folder) = folder else { return };
    let mut list = recent();
    list.retain(|p| p != &folder);
    list.insert(0, folder);
    list.truncate(MAX_RECENT);
    let text: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    if let Err(e) = std::fs::write(file, text.join("\n")) {
        log::warn!("craft-android: recent folders: {e}");
    }
}

/// Draw the dialog over the app (if a request is waiting) and answer it. Called by the shell
/// every frame, after the app's own pass.
pub(crate) fn show(ctx: &egui::Context) {
    let mut active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if active.is_none() {
        let next = QUEUE.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
        if let Some(pending) = next {
            let req = Request {
                mode: mode(pending.kind),
                title: pending.title.clone(),
                filters: pending.filters.clone(),
                file_name: pending.file_name.clone(),
                directory: None,
            };
            let dialog = FileDialog::new(req, Places::android(recent(), access()));
            *active = Some(Active { dialog, pending, checked: Instant::now() });
        }
    }
    let Some(current) = active.as_mut() else { return };
    // Coming back from Android's settings: look again whether access was given.
    if !current.dialog.access() && current.checked.elapsed() > Duration::from_millis(700) {
        current.checked = Instant::now();
        current.dialog.set_access(access());
        ctx.request_repaint_after(Duration::from_millis(700));
    }
    match current.dialog.show(ctx) {
        Outcome::Pending => {}
        Outcome::RequestAccess => {
            super::bridge::call("request_storage_access", "", None);
            ctx.request_repaint_after(Duration::from_millis(700));
        }
        Outcome::Chosen(paths) => {
            if let Some(done) = active.take() {
                remember(&paths, done.pending.kind);
                let _ = done.pending.tx.send(paths);
            }
        }
        Outcome::Cancelled => {
            if let Some(done) = active.take() {
                let _ = done.pending.tx.send(Vec::new());
            }
        }
        Outcome::OtherLocation => {
            if let Some(done) = active.take() {
                let p = done.pending;
                super::pickers::system_picker(p.kind, p.title.as_deref(), &p.filters, p.file_name.as_deref(), p.tx);
            }
        }
    }
}

/// A new activity: the requests the old one was showing will never be answered there.
pub(crate) fn cancel_all() {
    if let Some(done) = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        let _ = done.pending.tx.send(Vec::new());
    }
    for pending in QUEUE.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
        let _ = pending.tx.send(Vec::new());
    }
}
