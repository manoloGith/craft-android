//! The files UI the Dex apps share: DexFiles' file icons ([`icons`]), palette ([`theme`]) and
//! file kinds ([`fileinfo`]), and a desktop-style Open / Save dialog in egui ([`dialog`]) that
//! craft-android shows in place of the Android picker.

pub mod dialog;
pub mod fileinfo;
pub mod i18n;
pub mod icons;
pub mod theme;

pub use dialog::{FileDialog, Mode, Outcome, Places, Request};
