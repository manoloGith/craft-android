//! The pickers: craft-android's desktop-style dialog ([`super::file_dialog`]), or the Storage
//! Access Framework's, through CraftActivity, as local paths.
//!
//! A picker request gets an id and a channel; the activity shows the system picker, copies what
//! was chosen to local mirrors (DocumentStore.kt, which writes saves back to the documents) and
//! answers with a `picked` event carrying the id and the local paths. The future [`pick`] returns
//! is meant to be awaited on a worker thread (rfd-style pickers are): it blocks until the answer.
//! Apps that hand the interface its files themselves use [`pick_then`], which does that wait.
//!
//! Apps whose interface uses `rfd` connect it with the rfd shim (`crates/rfd-android-shim`):
//! a `rfd::Backend` whose `pick` calls [`pick`] (see `docs/integrate.md`).

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};

pub use crate::protocol::PickKind;
use crate::protocol::pick_request;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static WAITING: Mutex<Option<HashMap<u64, Sender<Vec<PathBuf>>>>> = Mutex::new(None);

/// What a picker answers: the chosen documents or folders as local paths (empty: cancelled).
pub type Picked = Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>>;

/// Show a picker: craft-android's desktop-style dialog ([`super::file_dialog`]) on Android 11 and
/// later, else the system picker. `filters`: (name, extensions without the dot); `file_name`:
/// Save's suggested name. Call it from any thread; await the answer off the interface thread.
pub fn pick(kind: PickKind, title: Option<&str>, filters: &[(String, Vec<String>)], file_name: Option<&str>) -> Picked {
    if !super::bridge::available() {
        log::warn!("craft-android: no activity for the picker");
        return Box::pin(async { Vec::new() });
    }
    let (tx, rx) = channel();
    if super::file_dialog::enabled() {
        super::file_dialog::request(kind, title, filters, file_name, tx);
    } else {
        system_picker(kind, title, filters, file_name, tx);
    }
    Box::pin(async move { rx.recv().unwrap_or_default() })
}

/// The Storage Access Framework's picker, answering `tx` with local mirrors of what was chosen.
pub(crate) fn system_picker(kind: PickKind, title: Option<&str>, filters: &[(String, Vec<String>)], file_name: Option<&str>, tx: Sender<Vec<PathBuf>>) {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    WAITING.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(id, tx);
    super::bridge::call("pick", &pick_request(id, kind, title, filters, file_name), None);
}

/// Show the system picker and hand its answer to `then` on a worker thread (empty: cancelled),
/// then wake the interface. For apps whose interface can't wait for the answer: a picker is
/// another activity, and the activity's pause waits for the interface thread, so waiting on it
/// would hang the app. Call it on the interface thread; `then` usually sends the paths through a
/// channel the app reads on its next frame.
pub fn pick_then(
    kind: PickKind,
    title: Option<&str>,
    filters: &[(String, Vec<String>)],
    file_name: Option<&str>,
    then: impl FnOnce(Vec<PathBuf>) + Send + 'static,
) {
    wait(pick(kind, title, filters, file_name), then);
}

/// Wait for `picked` on a worker thread, hand the answer to `then`, then wake the interface.
pub fn wait(picked: Picked, then: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    let spawned = std::thread::Builder::new().name("picker".into()).spawn(move || {
        then(block_on(picked));
        super::events::wake();
    });
    if let Err(e) = spawned {
        log::error!("craft-android: picker thread: {e}");
    }
}

/// [`pick`]'s futures block inside `poll` until the answer comes, so one poll is the whole wait.
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::yield_now();
    }
}

/// The activity's answer to request `id`.
pub(crate) fn complete(id: u64, paths: Vec<PathBuf>) {
    let sender = WAITING.lock().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|w| w.remove(&id));
    match sender {
        Some(tx) => {
            let _ = tx.send(paths);
        }
        None => log::warn!("craft-android: an answer for unknown picker {id}"),
    }
}

/// A new activity: pickers the old one was showing will never be answered, so cancel them (the
/// apps show one picker at a time and would otherwise wait for ever).
pub(crate) fn cancel_all() {
    super::file_dialog::cancel_all();
    let waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner).take().unwrap_or_default();
    for (_, tx) in waiting {
        let _ = tx.send(Vec::new());
    }
}
