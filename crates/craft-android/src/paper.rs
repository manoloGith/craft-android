//! Dark paper: in the dark theme, documents are drawn on dark grey instead of glaring white.
//!
//! The Crafting Apps follow the theme in their interface, but a document's page (a PDF page, a
//! word-processor page, a sheet's cells) is drawn as the document says: white paper. In the dark
//! theme that leaves a white block in the middle of the window. Every app uses the same palette
//! here, and the same rule for when to switch it on and off ([`on_theme_change`]); how the page
//! gets those colours is the app's (PdfCraft: its reading colours).
//!
//! [`crate::Shell::on_theme_change`] calls the app when the theme turns dark or light (at start,
//! and when it follows the system and the system changes).

/// The paper in the dark theme: dark grey, as pdfcraft-android's night mode.
pub const DARK_PAPER: [u8; 3] = [0x1E, 0x1E, 0x1E];

/// The ink on [`DARK_PAPER`]: light grey, softer than white.
pub const LIGHT_INK: [u8; 3] = [0xD6, 0xD6, 0xD6];

/// What to do with the app's page colours when the theme becomes `dark` (or light).
///
/// - `current`: the page colours now.
/// - `original`: the colours meaning "as the document says" (off).
/// - `dark_paper`: the app's own colours built from [`DARK_PAPER`] and [`LIGHT_INK`].
///
/// Dark theme on original colours → `Some(dark_paper)`; light theme on the dark paper →
/// `Some(original)`. Anything else is the user's choice and is left alone (`None`): colours
/// picked in the app's settings, or the original ones the user went back to while dark (they
/// stay until the theme changes again).
pub fn on_theme_change<T: PartialEq + Clone>(dark: bool, current: &T, original: &T, dark_paper: &T) -> Option<T> {
    if dark && current == original {
        Some(dark_paper.clone())
    } else if !dark && current == dark_paper {
        Some(original.clone())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: &str = "off";
    const DARK: &str = "dark paper";

    #[test]
    fn dark_theme_on_original_colours_gets_dark_paper() {
        assert_eq!(on_theme_change(true, &OFF, &OFF, &DARK), Some(DARK));
    }

    #[test]
    fn light_theme_removes_only_the_dark_paper() {
        assert_eq!(on_theme_change(false, &DARK, &OFF, &DARK), Some(OFF));
        assert_eq!(on_theme_change(false, &"sepia", &OFF, &DARK), None);
        assert_eq!(on_theme_change(false, &OFF, &OFF, &DARK), None);
    }

    #[test]
    fn the_users_colours_are_kept_in_the_dark_theme() {
        assert_eq!(on_theme_change(true, &"green on black", &OFF, &DARK), None);
        assert_eq!(on_theme_change(true, &DARK, &OFF, &DARK), None);
    }
}
