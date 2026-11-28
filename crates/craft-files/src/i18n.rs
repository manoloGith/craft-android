//! The text of the shared files UI, in English and Spanish. The language follows `LANG` (the
//! system's, which craft-android puts there) unless the app chooses one ([`set_spanish`]).

use std::sync::atomic::{AtomicU8, Ordering};

/// 0: follow `LANG`; 1: English; 2: Spanish.
static CHOICE: AtomicU8 = AtomicU8::new(0);

/// Choose the language (`None`: follow `LANG`). DexFiles calls it with its own setting.
pub fn set_spanish(spanish: Option<bool>) {
    CHOICE.store(
        match spanish {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Ordering::Relaxed,
    );
}

pub fn is_spanish() -> bool {
    match CHOICE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => std::env::var("LANG").or_else(|_| std::env::var("LC_ALL")).unwrap_or_default().starts_with("es"),
    }
}

/// Spanish writes 1,5 MB and 31/12/2026.
pub fn decimal_comma() -> bool {
    is_spanish()
}

/// The text for `key` (the key itself if missing, so a gap shows but never breaks).
pub fn t(key: &str) -> &str {
    let es = is_spanish();
    match STRINGS.binary_search_by(|(k, _, _)| k.cmp(&key)) {
        Ok(i) => {
            let (_, en, spanish) = STRINGS[i];
            if es { spanish } else { en }
        }
        Err(_) => key,
    }
}

/// `t(key)` with `{}` replaced by `arg`.
pub fn tf(key: &str, arg: impl std::fmt::Display) -> String {
    t(key).replacen("{}", &arg.to_string(), 1)
}

/// (key, English, Spanish), sorted by key (a test checks).
static STRINGS: &[(&str, &str, &str)] = &[
    ("access_give", "Allow access", "Dar acceso"),
    ("access_text", "To show your folders here, this app needs access to all files (Android asks once, in its settings). Without it, the Android picker opens instead.", "Para mostrar aquí tus carpetas, esta app necesita acceso a todos los archivos (Android lo pregunta una vez, en sus ajustes). Sin él, se abre el selector de Android."),
    ("access_title", "Access to files", "Acceso a los archivos"),
    ("all_files", "All files", "Todos los archivos"),
    ("cancel", "Cancel", "Cancelar"),
    ("cat_app", "App", "Aplicación"),
    ("cat_archive", "Archive", "Archivo comprimido"),
    ("cat_audio", "Audio", "Audio"),
    ("cat_code", "Code", "Código"),
    ("cat_document", "Document", "Documento"),
    ("cat_folder", "Folder", "Carpeta"),
    ("cat_image", "Image", "Imagen"),
    ("cat_other", "File", "Archivo"),
    ("cat_pdf", "PDF document", "Documento PDF"),
    ("cat_presentation", "Presentation", "Presentación"),
    ("cat_spreadsheet", "Spreadsheet", "Hoja de cálculo"),
    ("cat_text", "Text", "Texto"),
    ("cat_video", "Video", "Vídeo"),
    ("col_kind", "Kind", "Tipo"),
    ("col_modified", "Modified", "Modificado"),
    ("col_name", "Name", "Nombre"),
    ("col_size", "Size", "Tamaño"),
    ("create", "Create", "Crear"),
    ("devices", "DEVICES", "DISPOSITIVOS"),
    ("documents", "Documents", "Documentos"),
    ("downloads", "Downloads", "Descargas"),
    ("empty_folder", "This folder is empty", "Esta carpeta está vacía"),
    ("exists", "“{}” already exists. Replace it?", "«{}» ya existe. ¿Reemplazarlo?"),
    ("favorites", "FAVOURITES", "FAVORITOS"),
    ("free_of", "{} free", "{} libres"),
    ("home", "Home", "Inicio"),
    ("internal", "Internal storage", "Almacenamiento interno"),
    ("items", "{} items", "{} elementos"),
    ("keys_hint", "Arrows choose · Enter open · Backspace up · Ctrl+L type a path · Esc cancel", "Flechas elegir · Intro abrir · Retroceso subir · Ctrl+L escribir ruta · Esc cancelar"),
    ("music", "Music", "Música"),
    ("name", "Name:", "Nombre:"),
    ("new_folder", "New folder", "Nueva carpeta"),
    ("not_readable", "This folder can't be read", "No se puede leer esta carpeta"),
    ("open", "Open", "Abrir"),
    ("open_title", "Open", "Abrir"),
    ("other", "OTHER", "OTRAS"),
    ("other_location", "Other location…", "Otra ubicación…"),
    ("pictures", "Pictures", "Imágenes"),
    ("recent", "RECENT", "RECIENTES"),
    ("replace", "Replace", "Reemplazar"),
    ("save", "Save", "Guardar"),
    ("save_title", "Save as", "Guardar como"),
    ("sd_card", "SD card", "Tarjeta SD"),
    ("search", "Search in {}", "Buscar en {}"),
    ("select", "Select", "Seleccionar"),
    ("select_folder_title", "Select a folder", "Elegir carpeta"),
    ("today", "Today", "Hoy"),
    ("use_android_picker", "Use the Android picker", "Usar el selector de Android"),
    ("yesterday", "Yesterday", "Ayer"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_unique() {
        for w in STRINGS.windows(2) {
            assert!(w[0].0 < w[1].0, "{} / {}", w[0].0, w[1].0);
        }
    }
}
