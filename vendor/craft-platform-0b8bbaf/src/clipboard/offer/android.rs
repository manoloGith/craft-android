//! craft-android patch: the offer on Android. arboard's Android backend (craft-android's
//! vendored arboard) hands the bitmap, the HTML with its text, the text or the file list to the
//! activity, which puts it on the system clipboard. There is no second writer for the formats it
//! doesn't hold (RTF, MathML), no owner marker and no list of the formats on offer.

use super::{Plan, arboard_write};
use crate::clipboard::types::ClipboardError;

pub(super) struct State;

impl State {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn forget(&mut self) {}
}

pub(super) fn write(handle: &mut arboard::Clipboard, _state: &mut State, plan: &Plan<'_>, _owner: &[u8]) -> Result<usize, ClipboardError> {
    arboard_write(handle, plan).map(|(index, _)| index)
}

pub(super) fn rtf(_state: &mut State, _limit: u64) -> Result<Option<Vec<u8>>, ClipboardError> {
    Ok(None)
}

pub(super) fn formats(_state: &mut State) -> Vec<String> {
    Vec::new()
}

pub(super) fn owns(_state: &mut State, _owner: &[u8]) -> Option<bool> {
    None
}
