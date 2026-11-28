//! craft-android patch: Android's pickers and message boxes. rfd has no Android backend, and the
//! Storage Access Framework is reached through the activity (Java), so the app installs one
//! ([`set_backend`]), the same shape as craft-android's `rfd-android-shim`. Without a backend
//! every picker is cancelled and every message box answers Cancel.
//!
//! The synchronous dialogs block their thread until the activity answers: call them off the
//! interface thread (Android's pickers are other activities, and the activity's pause waits for
//! that thread).

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll, Wake, Waker};

use crate::backend::{
    AsyncFilePickerDialogImpl, AsyncFileSaveDialogImpl, AsyncFolderPickerDialogImpl, AsyncMessageDialogImpl, DialogFutureType,
    FilePickerDialogImpl, FileSaveDialogImpl, FolderPickerDialogImpl, MessageDialogImpl,
};
use crate::message_dialog::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use crate::{FileDialog, FileHandle};

/// A future the backend answers with.
pub type Answer<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Which picker to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    OpenFile,
    OpenFiles,
    Folder,
    Folders,
    Save,
}

/// Everything a dialog was given.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub title: Option<String>,
    /// (name, extensions without the dot)
    pub filters: Vec<(String, Vec<String>)>,
    pub file_name: Option<String>,
    pub directory: Option<PathBuf>,
    pub can_create_directories: bool,
}

/// A message box.
#[derive(Clone, Debug, Default)]
pub struct Message {
    pub title: String,
    pub description: String,
    pub level: MessageLevel,
    pub buttons: MessageButtons,
}

/// What the app installs: the platform's pickers and message boxes.
pub trait Backend: Send + Sync {
    /// Show the picker and answer with the chosen files as local paths (empty when cancelled).
    fn pick(&self, kind: Kind, request: Request) -> Answer<Vec<PathBuf>>;
    /// Show a message box.
    fn message(&self, message: Message) -> Answer<MessageDialogResult> {
        log::warn!("rfd: no message box on Android: {}: {}", message.title, message.description);
        Box::pin(async { MessageDialogResult::Cancel })
    }
}

static BACKEND: OnceLock<Box<dyn Backend>> = OnceLock::new();

/// Install the platform's pickers (once, at start-up). Returns false if one was already installed.
pub fn set_backend(backend: Box<dyn Backend>) -> bool {
    BACKEND.set(backend).is_ok()
}

fn request(d: &FileDialog) -> Request {
    Request {
        title: d.title.clone(),
        filters: d.filters.iter().map(|f| (f.name.clone(), f.extensions.clone())).collect(),
        file_name: d.file_name.clone(),
        directory: d.starting_directory.clone(),
        can_create_directories: d.can_create_directories.unwrap_or(true),
    }
}

fn pick(kind: Kind, d: &FileDialog) -> Answer<Vec<PathBuf>> {
    match BACKEND.get() {
        Some(b) => b.pick(kind, request(d)),
        None => {
            log::warn!("rfd: no file picker installed; {kind:?} is cancelled");
            Box::pin(async { Vec::new() })
        }
    }
}

fn message(d: &MessageDialog) -> Answer<MessageDialogResult> {
    let m = Message { title: d.title.clone(), description: d.description.clone(), level: d.level.clone(), buttons: d.buttons.clone() };
    match BACKEND.get() {
        Some(b) => b.message(m),
        None => Box::pin(async { MessageDialogResult::Cancel }),
    }
}

/// Wait for `future` on this thread.
fn block_on<T>(future: Answer<T>) -> T {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = future;
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

fn first(paths: Vec<PathBuf>) -> Option<PathBuf> {
    paths.into_iter().next()
}

fn some(paths: Vec<PathBuf>) -> Option<Vec<PathBuf>> {
    (!paths.is_empty()).then_some(paths)
}

fn handles(paths: Vec<PathBuf>) -> Option<Vec<FileHandle>> {
    some(paths).map(|p| p.into_iter().map(FileHandle::wrap).collect())
}

impl FilePickerDialogImpl for FileDialog {
    fn pick_file(self) -> Option<PathBuf> {
        first(block_on(pick(Kind::OpenFile, &self)))
    }
    fn pick_files(self) -> Option<Vec<PathBuf>> {
        some(block_on(pick(Kind::OpenFiles, &self)))
    }
}

impl FileSaveDialogImpl for FileDialog {
    fn save_file(self) -> Option<PathBuf> {
        first(block_on(pick(Kind::Save, &self)))
    }
}

impl FolderPickerDialogImpl for FileDialog {
    fn pick_folder(self) -> Option<PathBuf> {
        first(block_on(pick(Kind::Folder, &self)))
    }
    fn pick_folders(self) -> Option<Vec<PathBuf>> {
        some(block_on(pick(Kind::Folders, &self)))
    }
}

impl AsyncFilePickerDialogImpl for FileDialog {
    fn pick_file_async(self) -> DialogFutureType<Option<FileHandle>> {
        let answer = pick(Kind::OpenFile, &self);
        Box::pin(async move { first(answer.await).map(FileHandle::wrap) })
    }
    fn pick_files_async(self) -> DialogFutureType<Option<Vec<FileHandle>>> {
        let answer = pick(Kind::OpenFiles, &self);
        Box::pin(async move { handles(answer.await) })
    }
}

impl AsyncFolderPickerDialogImpl for FileDialog {
    fn pick_folder_async(self) -> DialogFutureType<Option<FileHandle>> {
        let answer = pick(Kind::Folder, &self);
        Box::pin(async move { first(answer.await).map(FileHandle::wrap) })
    }
    fn pick_folders_async(self) -> DialogFutureType<Option<Vec<FileHandle>>> {
        let answer = pick(Kind::Folders, &self);
        Box::pin(async move { handles(answer.await) })
    }
}

impl AsyncFileSaveDialogImpl for FileDialog {
    fn save_file_async(self) -> DialogFutureType<Option<FileHandle>> {
        let answer = pick(Kind::Save, &self);
        Box::pin(async move { first(answer.await).map(FileHandle::wrap) })
    }
}

impl MessageDialogImpl for MessageDialog {
    fn show(self) -> MessageDialogResult {
        block_on(message(&self))
    }
}

impl AsyncMessageDialogImpl for MessageDialog {
    fn show_async(self) -> DialogFutureType<MessageDialogResult> {
        message(&self)
    }
}
