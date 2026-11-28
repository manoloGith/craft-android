//! A desktop-style Open / Save dialog in egui, drawn inside the app's window: a sidebar of places
//! (favourite folders, recent folders, the device's volumes with their free space), the path as
//! breadcrumbs with back, forward and up, a list (or grid) of the folder with its columns, a
//! preview of what is selected, the file name, the type filter, and the keyboard of a desktop
//! dialog (↑↓, Enter, Backspace, Ctrl+L, Esc). It reads the file system directly, so the app needs
//! access to the folders it shows ([`Places::access`]); without it the dialog offers to ask for it
//! or to use the Android picker instead ([`Outcome::RequestAccess`], [`Outcome::OtherLocation`]).
//!
//! Its look is DexFiles' ([`crate::theme`], [`crate::icons`]), so the Dex apps and their file
//! manager share it.

use std::path::{Path, PathBuf};

use egui::{Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use crate::fileinfo::{self, Category};
use crate::i18n::{t, tf};
use crate::icons::{self, Sym};
use crate::theme::{ACCENT, Palette, palette};

/// What the dialog chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// One file to open.
    #[default]
    Open,
    /// One or more files to open.
    OpenMany,
    /// One folder.
    Folder,
    /// One or more folders.
    Folders,
    /// A file to save to (it may not exist yet).
    Save,
}

impl Mode {
    fn folders(self) -> bool {
        matches!(self, Mode::Folder | Mode::Folders)
    }

    fn many(self) -> bool {
        matches!(self, Mode::OpenMany | Mode::Folders)
    }
}

/// What the app asked for.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub mode: Mode,
    /// The window's title (the app's own: "Open PDF", "Export…"); a default when `None`.
    pub title: Option<String>,
    /// (name, extensions without the dot); `*` matches every file.
    pub filters: Vec<(String, Vec<String>)>,
    /// Save's suggested name.
    pub file_name: Option<String>,
    /// The folder to start in; the last one used, else Documents, when `None` or missing.
    pub directory: Option<PathBuf>,
}

/// One frame's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still open.
    Pending,
    /// The chosen files or folders (one for Open, Folder and Save).
    Chosen(Vec<PathBuf>),
    /// Cancelled (Esc, Cancel, the close button).
    Cancelled,
    /// The user wants the Android picker (Drive, other apps' documents, or no access to files).
    OtherLocation,
    /// The user wants to give the app access to all files (Android's settings page for it).
    RequestAccess,
}

/// A volume in the sidebar.
#[derive(Clone, Debug, Default)]
pub struct Volume {
    pub label: String,
    pub path: PathBuf,
    /// A removable card (its icon).
    pub removable: bool,
    /// (free, total) bytes, when known.
    pub space: Option<(u64, u64)>,
}

/// Where the dialog can go, and whether it can read the file system.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// The user's home folder (Android: the internal storage, `/storage/emulated/0`).
    pub home: PathBuf,
    pub volumes: Vec<Volume>,
    /// Recent folders, most recent first.
    pub recent: Vec<PathBuf>,
    /// The app can read the folders (Android: access to all files).
    pub access: bool,
    /// Offer "Other location…" (the Android picker).
    pub other_location: bool,
}

impl Places {
    /// Android's places: the internal storage and the cards under `/storage`, with their space.
    pub fn android(recent: Vec<PathBuf>, access: bool) -> Places {
        let home = PathBuf::from("/storage/emulated/0");
        let mut volumes = vec![Volume { label: t("internal").to_owned(), space: space(&home), path: home.clone(), removable: false }];
        if let Ok(entries) = std::fs::read_dir("/storage") {
            let mut cards: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n != "emulated" && n != "self") && p.is_dir())
                .collect();
            cards.sort();
            for path in cards {
                volumes.push(Volume { label: t("sd_card").to_owned(), space: space(&path), path, removable: true });
            }
        }
        Places { home, volumes, recent, access, other_location: true }
    }
}

/// A volume's (free, total) bytes.
fn space(path: &Path) -> Option<(u64, u64)> {
    let free = fs4::available_space(path).ok()?;
    let total = fs4::total_space(path).ok()?;
    (total > 0).then_some((free, total))
}

/// An entry of the folder shown.
#[derive(Clone, Debug)]
struct Item {
    name: String,
    path: PathBuf,
    is_dir: bool,
    ext: String,
    size: u64,
    modified: Option<i64>,
    category: Category,
}

/// At most this many entries of a folder are listed.
const MAX_ITEMS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortKey {
    Name,
    Modified,
    Kind,
    Size,
}

/// The lower-case extension the dialog matches (`tar.gz` for a gzipped tarball).
pub fn ext_of(name: &str) -> String {
    let lower = name.to_lowercase();
    for double in ["tar.gz", "tar.bz2", "tar.xz", "tar.zst"] {
        if lower.ends_with(&format!(".{double}")) {
            return double.to_owned();
        }
    }
    match lower.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_owned(),
        _ => String::new(),
    }
}

/// Whether a file with extension `ext` passes the filter's extensions (`*`: every file).
pub fn matches(exts: &[String], ext: &str) -> bool {
    exts.is_empty() || exts.iter().any(|e| e == "*" || e.trim_start_matches('.').eq_ignore_ascii_case(ext))
}

/// Save's file name: `name`, with the filter's first extension added when it has none of them.
pub fn save_name(name: &str, exts: &[String]) -> String {
    let name = name.trim();
    if name.is_empty() {
        return String::new();
    }
    let first = exts.iter().map(|e| e.trim_start_matches('.')).find(|e| *e != "*" && !e.is_empty());
    match first {
        Some(first) if !matches(exts, &ext_of(name)) => format!("{name}.{first}"),
        _ => name.to_owned(),
    }
}

/// The folders of the breadcrumbs from the volume (or `/`) to `path`: (label, folder).
fn crumbs(path: &Path, volumes: &[Volume]) -> Vec<(String, PathBuf)> {
    let root = volumes.iter().filter(|v| path.starts_with(&v.path)).max_by_key(|v| v.path.components().count());
    let (mut out, base) = match root {
        Some(v) => (vec![(v.label.clone(), v.path.clone())], v.path.clone()),
        None => (vec![("/".to_owned(), PathBuf::from("/"))], PathBuf::from("/")),
    };
    let mut at = base.clone();
    if let Ok(rest) = path.strip_prefix(&base) {
        for part in rest.components() {
            at.push(part);
            out.push((part.as_os_str().to_string_lossy().into_owned(), at.clone()));
        }
    }
    out
}

/// The dialog. Make it with [`FileDialog::new`] and call [`FileDialog::show`] every frame until it
/// answers something other than [`Outcome::Pending`].
pub struct FileDialog {
    req: Request,
    places: Places,
    filters: Vec<(String, Vec<String>)>,
    filter: usize,
    cwd: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    items: Vec<Item>,
    error: Option<String>,
    selected: Vec<usize>,
    anchor: Option<usize>,
    name: String,
    search: String,
    grid: bool,
    sort: (SortKey, bool),
    path_edit: Option<String>,
    new_folder: Option<String>,
    overwrite: Option<PathBuf>,
    scroll_to: bool,
    focus_name: bool,
}

impl FileDialog {
    pub fn new(req: Request, places: Places) -> FileDialog {
        let mut filters = req.filters.clone();
        filters.retain(|(_, exts)| !exts.is_empty());
        if !filters.iter().any(|(_, exts)| exts.iter().any(|e| e == "*")) {
            filters.push((t("all_files").to_owned(), vec!["*".to_owned()]));
        }
        let start = req
            .directory
            .clone()
            .filter(|d| d.is_dir())
            .or_else(|| places.recent.iter().find(|d| d.is_dir()).cloned())
            .or_else(|| Some(places.home.join("Documents")).filter(|d| d.is_dir()))
            .unwrap_or_else(|| places.home.clone());
        let name = req.file_name.clone().unwrap_or_default();
        let focus_name = req.mode == Mode::Save;
        let mut dialog = FileDialog {
            req,
            places,
            filters,
            filter: 0,
            cwd: start.clone(),
            back: Vec::new(),
            forward: Vec::new(),
            items: Vec::new(),
            error: None,
            selected: Vec::new(),
            anchor: None,
            name,
            search: String::new(),
            grid: false,
            sort: (SortKey::Name, true),
            path_edit: None,
            new_folder: None,
            overwrite: None,
            scroll_to: false,
            focus_name,
        };
        dialog.load();
        dialog
    }

    /// The app's access to the files changed (it came back from Android's settings).
    pub fn set_access(&mut self, access: bool) {
        if access != self.places.access {
            self.places.access = access;
            self.load();
        }
    }

    pub fn access(&self) -> bool {
        self.places.access
    }

    fn exts(&self) -> &[String] {
        self.filters.get(self.filter).map_or(&[], |(_, e)| e.as_slice())
    }

    /// Whether the item can be chosen (and is drawn as such).
    fn eligible(&self, item: &Item) -> bool {
        if self.req.mode.folders() { item.is_dir } else { item.is_dir || matches(self.exts(), &item.ext) }
    }

    fn load(&mut self) {
        self.items.clear();
        self.selected.clear();
        self.anchor = None;
        self.error = None;
        if !self.places.access {
            return;
        }
        match std::fs::read_dir(&self.cwd) {
            Ok(entries) => {
                for entry in entries.flatten().take(MAX_ITEMS) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let path = entry.path();
                    let meta = std::fs::metadata(&path).ok();
                    let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
                    if self.req.mode.folders() && !is_dir {
                        continue;
                    }
                    let ext = if is_dir { String::new() } else { ext_of(&name) };
                    let modified = meta
                        .as_ref()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .and_then(|d| i64::try_from(d.as_secs()).ok());
                    let size = if is_dir { 0 } else { meta.as_ref().map_or(0, std::fs::Metadata::len) };
                    let category = Category::of(&ext, is_dir);
                    self.items.push(Item { name, path, is_dir, ext, size, modified, category });
                }
            }
            Err(_) => self.error = Some(t("not_readable").to_owned()),
        }
        self.sort_items();
    }

    fn sort_items(&mut self) {
        let (key, asc) = self.sort;
        self.items.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| {
                let o = match key {
                    SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    SortKey::Modified => a.modified.cmp(&b.modified),
                    SortKey::Kind => a.ext.cmp(&b.ext).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
                    SortKey::Size => a.size.cmp(&b.size),
                };
                if asc { o } else { o.reverse() }
            })
        });
    }

    fn go(&mut self, dir: PathBuf) {
        if dir != self.cwd && dir.is_dir() {
            self.back.push(std::mem::replace(&mut self.cwd, dir));
            self.forward.clear();
            self.search.clear();
            self.load();
        }
    }

    fn go_back(&mut self) {
        if let Some(dir) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.cwd, dir));
            self.load();
        }
    }

    fn go_forward(&mut self) {
        if let Some(dir) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.cwd, dir));
            self.load();
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.cwd.parent().map(Path::to_path_buf) {
            self.go(parent);
        }
    }

    /// The items the search lets through, in order.
    fn visible(&self) -> Vec<usize> {
        let needle = self.search.trim().to_lowercase();
        (0..self.items.len()).filter(|&i| needle.is_empty() || self.items[i].name.to_lowercase().contains(&needle)).collect()
    }

    fn select(&mut self, i: usize, ctrl: bool, shift: bool) {
        let visible = self.visible();
        if self.req.mode.many() && shift && let Some(a) = self.anchor {
            let (pa, pi) = (visible.iter().position(|&v| v == a), visible.iter().position(|&v| v == i));
            if let (Some(pa), Some(pi)) = (pa, pi) {
                let (lo, hi) = (pa.min(pi), pa.max(pi));
                self.selected = visible[lo..=hi].iter().copied().filter(|&v| self.eligible(&self.items[v])).collect();
                return;
            }
        }
        if self.req.mode.many() && ctrl {
            if let Some(pos) = self.selected.iter().position(|&s| s == i) {
                self.selected.remove(pos);
            } else {
                self.selected.push(i);
            }
        } else {
            self.selected = vec![i];
        }
        self.anchor = Some(i);
        if let Some(item) = self.items.get(i)
            && !item.is_dir
            && !self.req.mode.folders()
        {
            self.name = item.name.clone();
        }
    }

    /// Double click or Enter on item `i`.
    fn activate(&mut self, i: usize) -> Outcome {
        let Some(item) = self.items.get(i).cloned() else { return Outcome::Pending };
        if item.is_dir && !(self.req.mode.folders() && self.selected.len() > 1) {
            self.go(item.path);
            return Outcome::Pending;
        }
        if !self.eligible(&item) {
            return Outcome::Pending;
        }
        match self.req.mode {
            Mode::Save => self.save(&item.name),
            _ => Outcome::Chosen(vec![item.path]),
        }
    }

    fn save(&mut self, name: &str) -> Outcome {
        let name = save_name(name, self.exts());
        if name.is_empty() {
            return Outcome::Pending;
        }
        let path = if Path::new(&name).is_absolute() { PathBuf::from(&name) } else { self.cwd.join(&name) };
        if path.is_dir() {
            self.go(path);
            self.name.clear();
            return Outcome::Pending;
        }
        if path.exists() {
            self.overwrite = Some(path);
            return Outcome::Pending;
        }
        Outcome::Chosen(vec![path])
    }

    /// The main button (Open, Save, Select).
    fn primary(&mut self) -> Outcome {
        match self.req.mode {
            Mode::Save => {
                let name = self.name.clone();
                self.save(&name)
            }
            Mode::Folder | Mode::Folders => {
                let chosen: Vec<PathBuf> = self.selected.iter().filter_map(|&i| self.items.get(i)).filter(|i| i.is_dir).map(|i| i.path.clone()).collect();
                if chosen.is_empty() { Outcome::Chosen(vec![self.cwd.clone()]) } else { Outcome::Chosen(chosen) }
            }
            Mode::Open | Mode::OpenMany => {
                let chosen: Vec<PathBuf> = self
                    .selected
                    .iter()
                    .filter_map(|&i| self.items.get(i))
                    .filter(|i| !i.is_dir && matches(self.exts(), &i.ext))
                    .map(|i| i.path.clone())
                    .collect();
                if !chosen.is_empty() {
                    return Outcome::Chosen(chosen);
                }
                // A typed name (or path): a folder goes there, a file opens.
                let typed = self.name.trim();
                if typed.is_empty() {
                    if let Some(&i) = self.selected.first() {
                        return self.activate(i);
                    }
                    return Outcome::Pending;
                }
                let path = if Path::new(typed).is_absolute() { PathBuf::from(typed) } else { self.cwd.join(typed) };
                if path.is_dir() {
                    self.go(path);
                    self.name.clear();
                    Outcome::Pending
                } else if path.is_file() {
                    Outcome::Chosen(vec![path])
                } else {
                    Outcome::Pending
                }
            }
        }
    }

    fn primary_label(&self) -> &'static str {
        match self.req.mode {
            Mode::Save => t("save"),
            Mode::Folder | Mode::Folders => t("select"),
            Mode::Open | Mode::OpenMany => t("open"),
        }
    }

    fn title(&self) -> String {
        self.req.title.clone().unwrap_or_else(|| {
            match self.req.mode {
                Mode::Save => t("save_title"),
                Mode::Folder | Mode::Folders => t("select_folder_title"),
                Mode::Open | Mode::OpenMany => t("open_title"),
            }
            .to_owned()
        })
    }

    /// Draw the dialog over the app; call it every frame while it is open.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let screen = ctx.content_rect();
        let size = vec2((screen.width() * 0.88).clamp(360.0, 1120.0), (screen.height() * 0.88).clamp(320.0, 780.0));
        let dark = ctx.global_style().visuals.dark_mode;
        let pal = palette(dark);
        let frame = egui::Frame::new().fill(pal.content).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, pal.separator)).shadow(egui::Shadow {
            offset: [0, 10],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 140 } else { 70 }),
        });
        let mut outcome = Outcome::Pending;
        egui::Modal::new(egui::Id::unique("craft_files_dialog")).frame(frame).show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            outcome = if self.places.access { self.contents(ui, &pal, dark, size) } else { self.access_panel(ui, &pal, size) };
        });
        if outcome != Outcome::Pending {
            log::info!("craft-files: dialog answered {:?}", std::mem::discriminant(&outcome));
        }
        outcome
    }

    fn access_panel(&mut self, ui: &mut Ui, pal: &Palette, size: Vec2) -> Outcome {
        let mut out = Outcome::Pending;
        ui.vertical_centered(|ui| {
            ui.add_space((size.y * 0.22).max(16.0));
            let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            icons::folder(ui.painter(), r, Category::Folder.color());
            ui.add_space(14.0);
            ui.label(RichText::new(t("access_title")).size(18.0).strong());
            ui.add_space(8.0);
            ui.allocate_ui(vec2((size.x * 0.7).min(560.0), 80.0), |ui| {
                ui.label(RichText::new(t("access_text")).color(pal.weak));
            });
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                let w = 200.0 * 2.0 + 120.0 + 16.0;
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                if ui.add_sized([120.0, 32.0], egui::Button::new(t("cancel"))).clicked() {
                    out = Outcome::Cancelled;
                }
                if ui.add_sized([200.0, 32.0], egui::Button::new(t("use_android_picker"))).clicked() {
                    out = Outcome::OtherLocation;
                }
                if ui.add_sized([200.0, 32.0], egui::Button::new(RichText::new(t("access_give")).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                    out = Outcome::RequestAccess;
                }
            });
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            out = Outcome::Cancelled;
        }
        out
    }

    fn contents(&mut self, ui: &mut Ui, pal: &Palette, dark: bool, size: Vec2) -> Outcome {
        let mut out = self.keyboard(ui);
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        // Title.
        ui.allocate_ui_with_layout(vec2(size.x, 42.0), Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(16.0);
            ui.label(RichText::new(self.title()).size(15.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(10.0);
                if icons::sym_button(ui, Sym::Close, false, t("cancel")).clicked() {
                    out = Outcome::Cancelled;
                }
            });
        });
        separator(ui, pal, size.x);
        // Navigation.
        ui.allocate_ui_with_layout(vec2(size.x, 46.0), Layout::left_to_right(Align::Center), |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, pal.toolbar);
            ui.add_space(10.0);
            merge(&mut out, self.nav_bar(ui, pal, size.x));
        });
        separator(ui, pal, size.x);
        // Body.
        let footer_h = 96.0;
        let body_h = (size.y - 42.0 - 46.0 - footer_h - 3.0).max(80.0);
        ui.allocate_ui_with_layout(vec2(size.x, body_h), Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let side_w = if size.x > 640.0 { 214.0 } else { 0.0 };
            let preview_w = if size.x > 900.0 { 200.0 } else { 0.0 };
            if side_w > 0.0 {
                ui.allocate_ui_with_layout(vec2(side_w, body_h), Layout::top_down(Align::Min), |ui| {
                    ui.painter().rect_filled(Rect::from_min_size(ui.max_rect().min, vec2(side_w, body_h)), 0.0, pal.sidebar);
                    merge(&mut out, self.sidebar(ui, pal, side_w, body_h));
                });
                vline(ui, pal, body_h);
            }
            let list_w = (size.x - side_w - preview_w - 2.0).max(120.0);
            ui.allocate_ui_with_layout(vec2(list_w, body_h), Layout::top_down(Align::Min), |ui| {
                merge(&mut out, self.list(ui, pal, dark, list_w, body_h));
            });
            if preview_w > 0.0 {
                vline(ui, pal, body_h);
                ui.allocate_ui_with_layout(vec2(preview_w, body_h), Layout::top_down(Align::Center), |ui| {
                    ui.painter().rect_filled(Rect::from_min_size(ui.max_rect().min, vec2(preview_w, body_h)), 0.0, pal.toolbar);
                    self.preview(ui, pal, dark, preview_w);
                });
            }
        });
        separator(ui, pal, size.x);
        // Footer.
        ui.allocate_ui_with_layout(vec2(size.x, footer_h), Layout::top_down(Align::Min), |ui| {
            ui.painter().rect_filled(Rect::from_min_size(ui.max_rect().min, vec2(size.x, footer_h)), 0.0, pal.toolbar);
            merge(&mut out, self.footer(ui, pal, size.x));
        });
        out
    }

    fn keyboard(&mut self, ui: &mut Ui) -> Outcome {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (esc, enter, up, down, back, ctrl_l, ctrl, shift) = ui.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Backspace),
                i.modifiers.command && i.key_pressed(Key::L),
                i.modifiers.command,
                i.modifiers.shift,
            )
        });
        if esc {
            if self.overwrite.take().is_some() || self.new_folder.take().is_some() || self.path_edit.take().is_some() {
                return Outcome::Pending;
            }
            return Outcome::Cancelled;
        }
        if ctrl_l {
            self.path_edit = Some(self.cwd.to_string_lossy().into_owned());
            return Outcome::Pending;
        }
        if typing {
            return Outcome::Pending;
        }
        let visible = self.visible();
        if up || down {
            let pos = self.selected.last().and_then(|s| visible.iter().position(|v| v == s));
            let next = match (pos, down) {
                (None, _) => Some(0),
                (Some(p), true) => Some((p + 1).min(visible.len().saturating_sub(1))),
                (Some(p), false) => Some(p.saturating_sub(1)),
            };
            if let Some(&i) = next.and_then(|n| visible.get(n)) {
                self.select(i, false, shift && !ctrl);
                self.scroll_to = true;
            }
        }
        if back {
            self.go_up();
        }
        if enter {
            if let Some(&i) = self.selected.last()
                && self.items.get(i).is_some_and(|it| it.is_dir)
            {
                return self.activate(i);
            }
            return self.primary();
        }
        Outcome::Pending
    }

    fn nav_bar(&mut self, ui: &mut Ui, pal: &Palette, width: f32) -> Outcome {
        ui.add_enabled_ui(!self.back.is_empty(), |ui| {
            if icons::sym_button(ui, Sym::Back, false, "").clicked() {
                self.go_back();
            }
        });
        ui.add_enabled_ui(!self.forward.is_empty(), |ui| {
            if icons::sym_button(ui, Sym::Forward, false, "").clicked() {
                self.go_forward();
            }
        });
        ui.add_enabled_ui(self.cwd.parent().is_some(), |ui| {
            if icons::sym_button(ui, Sym::Up, false, "").clicked() {
                self.go_up();
            }
        });
        let search_w = if width > 760.0 { 220.0 } else { 0.0 };
        let tools_w = 2.0 * 30.0 + if self.can_make_folder() { 34.0 } else { 0.0 } + search_w + 30.0;
        let crumbs_w = (ui.available_width() - tools_w).max(80.0);
        // The path: breadcrumbs, or a field (Ctrl+L, or a click on its empty part).
        let (rect, resp) = ui.allocate_exact_size(vec2(crumbs_w, 30.0), Sense::click());
        ui.painter().rect(rect, CornerRadius::same(7), pal.content, Stroke::new(1.0, pal.separator), StrokeKind::Inside);
        if let Some(mut text) = self.path_edit.take() {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
            let edit = child.add(egui::TextEdit::singleline(&mut text).frame(egui::Frame::NONE).desired_width(rect.width() - 16.0));
            edit.request_focus();
            if edit.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    let path = PathBuf::from(text.trim());
                    if path.is_dir() {
                        self.go(path);
                    } else if path.is_file() && !self.req.mode.folders() {
                        self.name = text.trim().to_owned();
                        return self.primary();
                    }
                }
            } else {
                self.path_edit = Some(text);
            }
        } else {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 2.0))).layout(Layout::left_to_right(Align::Center)));
            child.spacing_mut().item_spacing = vec2(2.0, 0.0);
            let crumbs = crumbs(&self.cwd, &self.places.volumes);
            let last = crumbs.len().saturating_sub(1);
            for (k, (label, path)) in crumbs.into_iter().enumerate() {
                if k > 0 {
                    child.label(RichText::new(" › ").color(pal.weak));
                }
                let text = if k == last { RichText::new(label).strong() } else { RichText::new(label) };
                if child.add(egui::Button::new(text).frame(false)).clicked() {
                    self.go(path);
                }
            }
            if resp.clicked() {
                self.path_edit = Some(self.cwd.to_string_lossy().into_owned());
            }
        }
        if self.can_make_folder() {
            if let Some(mut name) = self.new_folder.take() {
                let keep = ui.add(egui::TextEdit::singleline(&mut name).desired_width(140.0));
                keep.request_focus();
                if keep.lost_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter)) && !name.trim().is_empty() {
                        let path = self.cwd.join(name.trim());
                        if std::fs::create_dir(&path).is_ok() {
                            self.load();
                            if let Some(i) = self.items.iter().position(|it| it.path == path) {
                                self.select(i, false, false);
                            }
                        }
                    }
                } else {
                    self.new_folder = Some(name);
                }
            } else if icons::sym_button(ui, Sym::Plus, false, t("new_folder")).clicked() {
                self.new_folder = Some(t("new_folder").to_owned());
            }
        }
        if icons::sym_button(ui, Sym::List, !self.grid, "").clicked() {
            self.grid = false;
        }
        if icons::sym_button(ui, Sym::Grid, self.grid, "").clicked() {
            self.grid = true;
        }
        if search_w > 0.0 {
            let folder = self.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(tf("search", folder)).desired_width(search_w - 12.0));
        }
        Outcome::Pending
    }

    fn can_make_folder(&self) -> bool {
        matches!(self.req.mode, Mode::Save | Mode::Folder | Mode::Folders)
    }

    fn sidebar(&mut self, ui: &mut Ui, pal: &Palette, width: f32, height: f32) -> Outcome {
        let mut out = Outcome::Pending;
        egui::ScrollArea::vertical().id_salt("craft_files_side").max_height(height).show(ui, |ui| {
            ui.set_width(width);
            ui.add_space(6.0);
            section(ui, pal, t("favorites"));
            let home = self.places.home.clone();
            let favs = [
                (Sym::Home, t("home"), home.clone()),
                (Sym::Download, t("downloads"), home.join("Download")),
                (Sym::Document, t("documents"), home.join("Documents")),
                (Sym::Image, t("pictures"), home.join("Pictures")),
                (Sym::Music, t("music"), home.join("Music")),
            ];
            for (sym, label, path) in favs {
                if path.is_dir() && place_row(ui, pal, sym, label, self.cwd == path, None, width).clicked() {
                    self.go(path);
                }
            }
            let recent: Vec<PathBuf> = self.places.recent.iter().filter(|p| p.is_dir()).take(5).cloned().collect();
            if !recent.is_empty() {
                section(ui, pal, t("recent"));
                for path in recent {
                    let label = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
                    let resp = place_row(ui, pal, Sym::Clock, &label, self.cwd == path, None, width).on_hover_text(path.to_string_lossy());
                    if resp.clicked() {
                        self.go(path);
                    }
                }
            }
            section(ui, pal, t("devices"));
            for v in self.places.volumes.clone() {
                let sym = if v.removable { Sym::Sd } else { Sym::Drive };
                let mut resp = place_row(ui, pal, sym, &v.label, self.cwd == v.path, v.space, width);
                if let Some((free, _)) = v.space {
                    resp = resp.on_hover_text(tf("free_of", fileinfo::format_size(free)));
                }
                if resp.clicked() {
                    self.go(v.path.clone());
                }
            }
            if self.places.other_location {
                section(ui, pal, t("other"));
                if place_row(ui, pal, Sym::Share, t("other_location"), false, None, width).clicked() {
                    out = Outcome::OtherLocation;
                }
            }
        });
        out
    }

    fn list(&mut self, ui: &mut Ui, pal: &Palette, dark: bool, width: f32, height: f32) -> Outcome {
        let mut out = Outcome::Pending;
        let visible = self.visible();
        let show_kind = width > 560.0;
        let cols = Cols::new(width, show_kind);
        if !self.grid {
            // Header.
            let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
            let p = ui.painter();
            p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, pal.separator));
            let font = FontId::proportional(12.0);
            let headers = [
                (SortKey::Name, t("col_name"), rect.left() + 16.0, Align2::LEFT_CENTER),
                (SortKey::Modified, t("col_modified"), rect.left() + cols.modified, Align2::LEFT_CENTER),
                (SortKey::Kind, t("col_kind"), rect.left() + cols.kind, Align2::LEFT_CENTER),
                (SortKey::Size, t("col_size"), rect.right() - 14.0, Align2::RIGHT_CENTER),
            ];
            for (key, label, x, align) in headers {
                if key == SortKey::Kind && !show_kind {
                    continue;
                }
                let r = p.text(pos2(x, rect.center().y), align, label, font.clone(), pal.weak);
                if self.sort.0 == key {
                    // The sort direction: a small triangle beside the column's name.
                    let c = if align == Align2::RIGHT_CENTER { pos2(r.left() - 8.0, r.center().y) } else { pos2(r.right() + 8.0, r.center().y) };
                    let pts = if self.sort.1 {
                        vec![pos2(c.x - 4.0, c.y + 2.5), pos2(c.x + 4.0, c.y + 2.5), pos2(c.x, c.y - 2.5)]
                    } else {
                        vec![pos2(c.x - 4.0, c.y - 2.5), pos2(c.x + 4.0, c.y - 2.5), pos2(c.x, c.y + 2.5)]
                    };
                    p.add(egui::Shape::convex_polygon(pts, pal.weak, Stroke::NONE));
                }
                let id = ui.scope_id().with(("craft_files_sort", label));
                if ui.interact(r.expand(4.0), id, Sense::click()).clicked() {
                    self.sort = if self.sort.0 == key { (key, !self.sort.1) } else { (key, true) };
                    let chosen: Vec<PathBuf> = self.selected.iter().filter_map(|&i| self.items.get(i)).map(|i| i.path.clone()).collect();
                    self.sort_items();
                    self.selected = self.items.iter().enumerate().filter(|(_, it)| chosen.contains(&it.path)).map(|(i, _)| i).collect();
                }
            }
        }
        let list_h = if self.grid { height } else { height - 30.0 };
        egui::ScrollArea::vertical().id_salt(("craft_files_list", self.cwd.clone())).max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(width);
            if let Some(err) = &self.error {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(err).color(pal.weak)));
                return;
            }
            if visible.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(t("empty_folder")).color(pal.weak)));
                return;
            }
            let ctrl = ui.input(|i| i.modifiers.command);
            let shift = ui.input(|i| i.modifiers.shift);
            if self.grid {
                let tile = vec2(112.0, 104.0);
                let per_row = ((width - 12.0) / tile.x).floor().max(1.0) as usize;
                for chunk in visible.chunks(per_row) {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        for &i in chunk {
                            let item = &self.items[i];
                            let eligible = self.eligible(item);
                            let (rect, resp) = ui.allocate_exact_size(tile, if eligible { Sense::click() } else { Sense::hover() });
                            let sel = self.selected.contains(&i);
                            if sel {
                                ui.painter().rect_filled(rect.shrink(3.0), CornerRadius::same(8), pal.selection.gamma_multiply(0.25));
                            } else if resp.hovered() && eligible {
                                ui.painter().rect_filled(rect.shrink(3.0), CornerRadius::same(8), pal.hover);
                            }
                            let icon = Rect::from_center_size(pos2(rect.center().x, rect.top() + 38.0), vec2(52.0, 52.0));
                            icons::file_icon(ui.painter(), icon, item.category, &item.ext, dark);
                            let color = if eligible { ui.visuals().text_color() } else { pal.weak.gamma_multiply(0.7) };
                            let galley = ui.painter().layout(item.name.clone(), FontId::proportional(12.0), color, tile.x - 10.0);
                            let text_pos = pos2(rect.center().x - galley.size().x.min(tile.x - 10.0) / 2.0, rect.top() + 70.0);
                            ui.painter().with_clip_rect(rect.shrink(2.0)).galley(text_pos, galley, color);
                            if self.scroll_to && self.selected.last() == Some(&i) {
                                ui.scroll_to_rect(rect, None);
                            }
                            if resp.double_clicked() {
                                out = self.activate(i);
                            } else if resp.clicked() {
                                self.select(i, ctrl, shift);
                            }
                        }
                    });
                }
            } else {
                for (row, &i) in visible.iter().enumerate() {
                    let item = &self.items[i];
                    let eligible = self.eligible(item);
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), if eligible { Sense::click() } else { Sense::hover() });
                    let sel = self.selected.contains(&i);
                    let p = ui.painter();
                    if sel {
                        p.rect_filled(rect, 0.0, pal.selection);
                    } else if resp.hovered() && eligible {
                        p.rect_filled(rect, 0.0, pal.hover);
                    } else if row % 2 == 1 {
                        p.rect_filled(rect, 0.0, pal.stripe);
                    }
                    let text = if sel {
                        Color32::WHITE
                    } else if eligible {
                        ui.visuals().text_color()
                    } else {
                        pal.weak.gamma_multiply(0.7)
                    };
                    let weak = if sel { Color32::from_white_alpha(220) } else if eligible { pal.weak } else { pal.weak.gamma_multiply(0.7) };
                    let icon = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(20.0, 20.0));
                    icons::file_icon(p, icon, item.category, &item.ext, dark);
                    let font = FontId::proportional(13.0);
                    let name_clip = Rect::from_min_max(pos2(rect.left() + 42.0, rect.top()), pos2(rect.left() + cols.modified - 10.0, rect.bottom()));
                    p.with_clip_rect(name_clip).text(pos2(name_clip.left(), rect.center().y), Align2::LEFT_CENTER, &item.name, font.clone(), text);
                    p.text(pos2(rect.left() + cols.modified, rect.center().y), Align2::LEFT_CENTER, fileinfo::format_date(item.modified), font.clone(), weak);
                    if show_kind {
                        let kind_clip = Rect::from_min_max(pos2(rect.left() + cols.kind, rect.top()), pos2(rect.right() - 90.0, rect.bottom()));
                        p.with_clip_rect(kind_clip).text(pos2(kind_clip.left(), rect.center().y), Align2::LEFT_CENTER, fileinfo::kind_label(&item.ext, item.is_dir), font.clone(), weak);
                    }
                    let size = if item.is_dir { String::new() } else { fileinfo::format_size(item.size) };
                    p.text(pos2(rect.right() - 14.0, rect.center().y), Align2::RIGHT_CENTER, size, font, weak);
                    if self.scroll_to && self.selected.last() == Some(&i) {
                        ui.scroll_to_rect(rect, None);
                    }
                    if resp.double_clicked() {
                        out = self.activate(i);
                    } else if resp.clicked() {
                        self.select(i, ctrl, shift);
                    }
                }
            }
            self.scroll_to = false;
        });
        out
    }

    fn preview(&self, ui: &mut Ui, pal: &Palette, dark: bool, width: f32) {
        ui.add_space(24.0);
        let one = (self.selected.len() == 1).then(|| self.selected.first().and_then(|&i| self.items.get(i))).flatten();
        let (r, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
        match one {
            Some(item) => icons::file_icon(ui.painter(), r, item.category, &item.ext, dark),
            None => icons::folder(ui.painter(), r, Category::Folder.color()),
        }
        ui.add_space(12.0);
        ui.allocate_ui(vec2(width - 24.0, 200.0), |ui| {
            ui.vertical_centered(|ui| match one {
                Some(item) => {
                    ui.label(RichText::new(&item.name).strong());
                    ui.add_space(4.0);
                    ui.label(RichText::new(fileinfo::kind_label(&item.ext, item.is_dir)).color(pal.weak).size(12.0));
                    if !item.is_dir {
                        ui.label(RichText::new(fileinfo::format_size(item.size)).color(pal.weak).size(12.0));
                    }
                    ui.label(RichText::new(fileinfo::format_date_long(item.modified)).color(pal.weak).size(12.0));
                }
                None => {
                    let name = self.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".to_owned());
                    ui.label(RichText::new(name).strong());
                    ui.add_space(4.0);
                    let n = if self.selected.len() > 1 { self.selected.len() } else { self.items.len() };
                    ui.label(RichText::new(tf("items", n)).color(pal.weak).size(12.0));
                }
            });
        });
    }

    fn footer(&mut self, ui: &mut Ui, pal: &Palette, width: f32) -> Outcome {
        let mut out = Outcome::Pending;
        ui.add_space(12.0);
        // Right to left: the buttons and the type filter keep their room whatever the filter's
        // text (an app with many extensions), and the name takes what is left.
        ui.allocate_ui_with_layout(vec2(width, 34.0), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            ui.add_space(16.0);
            let primary = egui::Button::new(RichText::new(self.primary_label()).color(Color32::WHITE).strong()).fill(ACCENT);
            if ui.add_sized([130.0, 32.0], primary).clicked() {
                out = self.primary();
            }
            if ui.add_sized([120.0, 32.0], egui::Button::new(t("cancel"))).clicked() {
                out = Outcome::Cancelled;
            }
            let filter_w = if self.req.mode.folders() || width < 620.0 { 0.0 } else { (width * 0.26).clamp(170.0, 280.0) };
            if filter_w > 0.0 {
                let full = self.filters.get(self.filter).map(|(n, e)| label_of(n, e)).unwrap_or_default();
                let before = self.filter;
                egui::ComboBox::from_id_salt("craft_files_filter")
                    .selected_text(shorten(&full, filter_w - 36.0))
                    .width(filter_w)
                    .show_ui(ui, |ui| {
                        for (k, (name, exts)) in self.filters.iter().enumerate() {
                            ui.selectable_value(&mut self.filter, k, label_of(name, exts));
                        }
                    })
                    .response
                    .on_hover_text(full);
                if self.filter != before && self.req.mode == Mode::Save && !self.name.trim().is_empty() {
                    // Save: the name takes the new type's extension.
                    let stem = self.name.trim().rsplit_once('.').map_or(self.name.trim(), |(s, _)| s).to_owned();
                    self.name = save_name(&stem, self.exts());
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                ui.add_space(16.0);
                ui.label(RichText::new(t("name")).color(pal.weak));
                let name_w = (ui.available_width() - 4.0).max(60.0);
                let edit = ui.add_enabled(!self.req.mode.folders(), egui::TextEdit::singleline(&mut self.name).desired_width(name_w));
                if self.focus_name {
                    edit.request_focus();
                    self.focus_name = false;
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    out = self.primary();
                }
            });
        });
        ui.add_space(10.0);
        ui.allocate_ui_with_layout(vec2(width, 26.0), Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(16.0);
            if let Some(path) = self.overwrite.clone() {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(tf("exists", name)).color(Color32::from_rgb(0xd9, 0x3b, 0x2f)));
                ui.add_space(8.0);
                if ui.button(t("replace")).clicked() {
                    out = Outcome::Chosen(vec![path]);
                }
                if ui.button(t("cancel")).clicked() {
                    self.overwrite = None;
                }
            } else {
                ui.label(RichText::new(t("keys_hint")).color(pal.weak).size(11.5));
            }
        });
        out
    }
}

/// The filter as the combo box shows it: `PDF documents (*.pdf)`.
fn label_of(name: &str, exts: &[String]) -> String {
    if exts.iter().any(|e| e == "*") {
        return name.to_owned();
    }
    let pats: Vec<String> = exts.iter().take(6).map(|e| format!("*.{}", e.trim_start_matches('.'))).collect();
    format!("{name} ({})", pats.join(", "))
}

/// `text` cut with "…" to about `width` points (13-point text), so a long filter name never
/// widens the dialog.
fn shorten(text: &str, width: f32) -> String {
    let max = ((width / 6.6) as usize).max(8);
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// The x positions of the list's columns (from its left edge).
struct Cols {
    modified: f32,
    kind: f32,
}

impl Cols {
    fn new(width: f32, show_kind: bool) -> Cols {
        let size_w = 90.0;
        let kind_w = if show_kind { 140.0 } else { 0.0 };
        let modified_w = 130.0;
        let kind = width - size_w - kind_w;
        Cols { modified: kind - modified_w, kind }
    }
}

/// Keep the first answer that isn't [`Outcome::Pending`].
fn merge(out: &mut Outcome, b: Outcome) {
    if *out == Outcome::Pending {
        *out = b;
    }
}

fn separator(ui: &mut Ui, pal: &Palette, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.separator);
}

fn vline(ui: &mut Ui, pal: &Palette, height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.separator);
}

fn section(ui: &mut Ui, pal: &Palette, label: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.label(RichText::new(label).size(10.5).color(pal.weak).strong());
    });
    ui.add_space(4.0);
}

/// A sidebar row: its symbol, label and, for a volume, a meter of the space used.
fn place_row(ui: &mut Ui, pal: &Palette, sym: Sym, label: &str, on: bool, space: Option<(u64, u64)>, width: f32) -> egui::Response {
    let h = if space.is_some() { 38.0 } else { 30.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click());
    let row = Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 1.0), pos2(rect.right() - 8.0, rect.bottom() - 1.0));
    let p = ui.painter();
    if on {
        p.rect_filled(row, CornerRadius::same(7), pal.selection_inactive);
    } else if resp.hovered() {
        p.rect_filled(row, CornerRadius::same(7), pal.hover);
    }
    let top = if space.is_some() { row.top() + 15.0 } else { row.center().y };
    icons::sym(p, Rect::from_center_size(pos2(row.left() + 16.0, top), vec2(16.0, 16.0)), sym, ACCENT);
    let clip = Rect::from_min_max(pos2(row.left() + 32.0, row.top()), pos2(row.right() - 6.0, row.bottom()));
    p.with_clip_rect(clip).text(pos2(clip.left(), top), Align2::LEFT_CENTER, label, FontId::proportional(13.5), ui.visuals().text_color());
    if let Some((free, total)) = space {
        let used = 1.0 - (free as f64 / total.max(1) as f64) as f32;
        let bar = Rect::from_min_size(pos2(row.left() + 32.0, row.bottom() - 9.0), vec2(row.width() - 44.0, 3.0));
        p.rect_filled(bar, CornerRadius::same(2), pal.separator);
        let color = if used > 0.9 { Color32::from_rgb(0xff, 0x45, 0x3a) } else { ACCENT };
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * used.clamp(0.0, 1.0), 3.0)), CornerRadius::same(2), color);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exts(list: &[&str]) -> Vec<String> {
        list.iter().map(|e| (*e).to_owned()).collect()
    }

    #[test]
    fn extensions_and_filters() {
        assert_eq!(ext_of("Informe.PDF"), "pdf");
        assert_eq!(ext_of("copia.tar.gz"), "tar.gz");
        assert_eq!(ext_of(".bashrc"), "");
        assert!(matches(&exts(&["pdf"]), "pdf"));
        assert!(!matches(&exts(&["pdf"]), "docx"));
        assert!(matches(&exts(&["*"]), "docx"));
        assert!(matches(&exts(&[".PDF"]), "pdf"));
    }

    #[test]
    fn save_adds_the_type_extension_only_when_missing() {
        assert_eq!(save_name("Informe", &exts(&["pdf"])), "Informe.pdf");
        assert_eq!(save_name("Informe.pdf", &exts(&["pdf"])), "Informe.pdf");
        assert_eq!(save_name("Hoja", &exts(&["xlsx", "xls"])), "Hoja.xlsx");
        assert_eq!(save_name("notas.txt", &exts(&["*"])), "notas.txt");
        assert_eq!(save_name("  ", &exts(&["pdf"])), "");
    }

    #[test]
    fn a_long_filter_is_cut_to_its_room() {
        let long = "PDF, imágenes y texto (*.pdf, *.png, *.jpg, *.jpeg, *.tif, *.tiff)";
        let short = shorten(long, 200.0);
        assert!(short.chars().count() < long.chars().count());
        assert!(short.ends_with('…'));
        assert_eq!(shorten("PDF (*.pdf)", 200.0), "PDF (*.pdf)");
    }

    #[test]
    fn breadcrumbs_start_at_the_volume() {
        let vols = vec![Volume { label: "Internal".into(), path: PathBuf::from("/storage/emulated/0"), removable: false, space: None }];
        let c = crumbs(Path::new("/storage/emulated/0/Documents/Work"), &vols);
        let labels: Vec<&str> = c.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["Internal", "Documents", "Work"]);
        assert_eq!(c.last().map(|(_, p)| p.clone()), Some(PathBuf::from("/storage/emulated/0/Documents/Work")));
        let outside = crumbs(Path::new("/data/local"), &vols);
        assert_eq!(outside.first().map(|(l, _)| l.as_str()), Some("/"));
    }

    #[test]
    fn a_folder_lists_folders_first_and_hides_dot_files() {
        let dir = std::env::temp_dir().join(format!("craft-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("zeta")).unwrap();
        std::fs::write(dir.join("alpha.pdf"), b"x").unwrap();
        std::fs::write(dir.join("beta.docx"), b"y").unwrap();
        std::fs::write(dir.join(".hidden"), b"z").unwrap();
        let req = Request { mode: Mode::Open, filters: vec![("PDF".into(), exts(&["pdf"]))], directory: Some(dir.clone()), ..Default::default() };
        let places = Places { home: dir.clone(), access: true, ..Default::default() };
        let d = FileDialog::new(req, places);
        let names: Vec<&str> = d.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["zeta", "alpha.pdf", "beta.docx"]);
        assert!(d.eligible(&d.items[1]));
        assert!(!d.eligible(&d.items[2]), "a file the filter leaves out can't be chosen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_over_an_existing_file_asks_first() {
        let dir = std::env::temp_dir().join(format!("craft-files-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Informe.pdf"), b"x").unwrap();
        let req = Request { mode: Mode::Save, filters: vec![("PDF".into(), exts(&["pdf"]))], directory: Some(dir.clone()), file_name: Some("Informe".into()), ..Default::default() };
        let mut d = FileDialog::new(req, Places { home: dir.clone(), access: true, ..Default::default() });
        assert_eq!(d.primary(), Outcome::Pending, "an existing file isn't replaced without asking");
        assert_eq!(d.overwrite, Some(dir.join("Informe.pdf")));
        d.name = "Nuevo".into();
        assert_eq!(d.primary(), Outcome::Chosen(vec![dir.join("Nuevo.pdf")]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
