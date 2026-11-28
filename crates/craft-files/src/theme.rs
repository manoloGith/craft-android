//! The look: light and dark palettes in the spirit of a modern desktop file manager (soft
//! sidebar, rounded selections, one accent colour). From DexFiles (`apps/dexfiles/src/ui/theme.rs`).

use egui::Color32;

pub const ACCENT: Color32 = Color32::from_rgb(0x0a, 0x7a, 0xff);

#[derive(Clone, Copy)]
pub struct Palette {
    pub sidebar: Color32,
    pub content: Color32,
    pub toolbar: Color32,
    pub selection: Color32,
    pub selection_inactive: Color32,
    pub hover: Color32,
    pub separator: Color32,
    pub weak: Color32,
    pub stripe: Color32,
    pub drop: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            sidebar: Color32::from_rgb(0x26, 0x27, 0x2b),
            content: Color32::from_rgb(0x1c, 0x1c, 0x1f),
            toolbar: Color32::from_rgb(0x2b, 0x2c, 0x30),
            selection: Color32::from_rgb(0x0a, 0x5c, 0xc8),
            selection_inactive: Color32::from_rgb(0x46, 0x48, 0x4e),
            hover: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            separator: Color32::from_rgb(0x3a, 0x3b, 0x40),
            weak: Color32::from_rgb(0x9a, 0x9c, 0xa3),
            stripe: Color32::from_rgba_unmultiplied(255, 255, 255, 6),
            drop: Color32::from_rgba_unmultiplied(0x0a, 0x7a, 0xff, 60),
        }
    } else {
        Palette {
            sidebar: Color32::from_rgb(0xf0, 0xf0, 0xf3),
            content: Color32::from_rgb(0xff, 0xff, 0xff),
            toolbar: Color32::from_rgb(0xf7, 0xf7, 0xf9),
            selection: Color32::from_rgb(0x0a, 0x7a, 0xff),
            selection_inactive: Color32::from_rgb(0xdc, 0xdc, 0xe1),
            hover: Color32::from_rgba_unmultiplied(0, 0, 0, 10),
            separator: Color32::from_rgb(0xe0, 0xe0, 0xe5),
            weak: Color32::from_rgb(0x6e, 0x6e, 0x75),
            stripe: Color32::from_rgba_unmultiplied(0, 0, 0, 7),
            drop: Color32::from_rgba_unmultiplied(0x0a, 0x7a, 0xff, 40),
        }
    }
}
