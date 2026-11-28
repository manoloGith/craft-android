//! craft-android patch: Android's clipboard. arboard has no Android backend, and the system
//! clipboard is reached through the activity (Java), so the app installs one ([`set_backend`]),
//! the same shape as craft-android's `arboard-android-shim`. Without a backend the clipboard is
//! this process's own.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

#[cfg(feature = "image-data")]
use crate::common::ImageData;
use crate::common::Error;

/// What can be on the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
	Text(String),
	/// HTML with its plain-text alternative.
	Html { html: String, alt: Option<String> },
	/// RGBA8 pixels.
	Image { width: usize, height: usize, bytes: Vec<u8> },
	Files(Vec<PathBuf>),
}

/// What the app installs: the system clipboard.
pub trait Backend: Send + Sync {
	fn get(&self) -> Option<Content>;
	fn set(&self, content: Content) -> Result<(), String>;
}

static BACKEND: OnceLock<Box<dyn Backend>> = OnceLock::new();
static LOCAL: Mutex<Option<Content>> = Mutex::new(None);

/// Install the system clipboard (once, at start-up). Returns false if one was already installed.
pub fn set_backend(backend: Box<dyn Backend>) -> bool {
	BACKEND.set(backend).is_ok()
}

fn get() -> Option<Content> {
	match BACKEND.get() {
		Some(b) => b.get(),
		None => LOCAL.lock().unwrap_or_else(PoisonError::into_inner).clone(),
	}
}

fn put(content: Option<Content>) -> Result<(), Error> {
	match (BACKEND.get(), content) {
		(Some(b), Some(content)) => b.set(content).map_err(|description| Error::Unknown { description }),
		// The activity has no "clear": an empty text clears it there.
		(Some(b), None) => b.set(Content::Text(String::new())).map_err(|description| Error::Unknown { description }),
		(None, content) => {
			*LOCAL.lock().unwrap_or_else(PoisonError::into_inner) = content;
			Ok(())
		}
	}
}

pub(crate) struct Clipboard;

impl Clipboard {
	pub(crate) fn new() -> Result<Clipboard, Error> {
		Ok(Clipboard)
	}
}

pub(crate) struct Get<'clipboard> {
	_clipboard: &'clipboard mut Clipboard,
}

impl<'clipboard> Get<'clipboard> {
	pub(crate) fn new(clipboard: &'clipboard mut Clipboard) -> Self {
		Self { _clipboard: clipboard }
	}

	pub(crate) fn text(self) -> Result<String, Error> {
		match get() {
			Some(Content::Text(text)) => Ok(text),
			Some(Content::Html { alt: Some(text), .. }) => Ok(text),
			_ => Err(Error::ContentNotAvailable),
		}
	}

	pub(crate) fn html(self) -> Result<String, Error> {
		match get() {
			Some(Content::Html { html, .. }) => Ok(html),
			_ => Err(Error::ContentNotAvailable),
		}
	}

	#[cfg(feature = "image-data")]
	pub(crate) fn image(self) -> Result<ImageData<'static>, Error> {
		match get() {
			Some(Content::Image { width, height, bytes }) => Ok(ImageData { width, height, bytes: Cow::Owned(bytes) }),
			_ => Err(Error::ContentNotAvailable),
		}
	}

	pub(crate) fn file_list(self) -> Result<Vec<PathBuf>, Error> {
		match get() {
			Some(Content::Files(files)) => Ok(files),
			_ => Err(Error::ContentNotAvailable),
		}
	}
}

pub(crate) struct Set<'clipboard> {
	_clipboard: &'clipboard mut Clipboard,
}

impl<'clipboard> Set<'clipboard> {
	pub(crate) fn new(clipboard: &'clipboard mut Clipboard) -> Self {
		Self { _clipboard: clipboard }
	}

	pub(crate) fn text(self, data: Cow<'_, str>) -> Result<(), Error> {
		put(Some(Content::Text(data.into_owned())))
	}

	pub(crate) fn html(self, html: Cow<'_, str>, alt: Option<Cow<'_, str>>) -> Result<(), Error> {
		put(Some(Content::Html { html: html.into_owned(), alt: alt.map(Cow::into_owned) }))
	}

	#[cfg(feature = "image-data")]
	pub(crate) fn image(self, data: ImageData) -> Result<(), Error> {
		put(Some(Content::Image { width: data.width, height: data.height, bytes: data.bytes.into_owned() }))
	}

	pub(crate) fn file_list(self, file_list: &[impl AsRef<Path>]) -> Result<(), Error> {
		put(Some(Content::Files(file_list.iter().map(|p| p.as_ref().to_path_buf()).collect())))
	}
}

pub(crate) struct Clear<'clipboard> {
	_clipboard: &'clipboard mut Clipboard,
}

impl<'clipboard> Clear<'clipboard> {
	pub(crate) fn new(clipboard: &'clipboard mut Clipboard) -> Self {
		Self { _clipboard: clipboard }
	}

	pub(crate) fn clear(self) -> Result<(), Error> {
		put(None)
	}
}
