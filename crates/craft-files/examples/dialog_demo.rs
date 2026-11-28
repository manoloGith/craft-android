//! The dialog in a desktop window, over a sample folder, to look at it without a device:
//! `cargo run -p craft-files --example dialog_demo -- [open|save]`.

use std::path::PathBuf;

use craft_files::dialog::Volume;
use craft_files::{FileDialog, Mode, Outcome, Places, Request};

fn sample() -> PathBuf {
    let root = std::env::temp_dir().join("craft-files-demo");
    let docs = root.join("Documents").join("Trabajo");
    let _ = std::fs::create_dir_all(docs.join("Facturas"));
    let _ = std::fs::create_dir_all(docs.join("Presupuestos"));
    for dir in ["Download", "Pictures", "Music"] {
        let _ = std::fs::create_dir_all(root.join(dir));
    }
    for (name, size) in [
        ("Contrato firmado.pdf", 412_000),
        ("Informe trimestral Q3.pdf", 2_400_000),
        ("Manual de usuario.pdf", 8_100_000),
        ("Plano oficina.pdf", 1_200_000),
        ("Notas reunión.docx", 36_000),
        ("Ventas 2026.xlsx", 88_000),
    ] {
        let path = docs.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, vec![0u8; size]);
        }
    }
    root
}

struct Demo {
    dialog: FileDialog,
    answer: String,
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("DexPdfCraft");
            ui.label(&self.answer);
        });
        match self.dialog.show(ui.ctx()) {
            Outcome::Pending => {}
            other => self.answer = format!("{other:?}"),
        }
    }
}

fn main() -> eframe::Result {
    let root = sample();
    let save = std::env::args().nth(1).as_deref() == Some("save");
    let many = std::env::args().nth(2).as_deref() == Some("many");
    let req = Request {
        mode: if save { Mode::Save } else { Mode::Open },
        title: None,
        filters: if many {
            // As PdfCraft's Open asks: PDF, then images and text it converts, with many extensions.
            let convertible = ["png", "jpg", "jpeg", "tif", "tiff", "gif", "bmp", "jp2", "j2k", "jpx", "pcx", "txt", "text"];
            vec![
                ("PDF, imágenes y texto".into(), std::iter::once("pdf").chain(convertible).map(String::from).collect()),
                ("PDF".into(), vec!["pdf".into()]),
                ("Imágenes y texto (convertidos a PDF)".into(), convertible.iter().map(|e| (*e).to_owned()).collect()),
            ]
        } else {
            vec![("Documentos PDF".into(), vec!["pdf".into()])]
        },
        file_name: save.then(|| "Informe final".to_owned()),
        directory: Some(root.join("Documents").join("Trabajo")),
    };
    let places = Places {
        home: root.clone(),
        volumes: vec![
            Volume { label: craft_files::i18n::t("internal").to_owned(), path: root.clone(), removable: false, space: Some((41_000_000_000, 128_000_000_000)) },
            Volume { label: craft_files::i18n::t("sd_card").to_owned(), path: root.join("Music"), removable: true, space: Some((44_000_000_000, 64_000_000_000)) },
        ],
        recent: vec![root.join("Documents").join("Trabajo"), root.join("Download")],
        access: true,
        other_location: true,
    };
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([std::env::var("DEMO_W").ok().and_then(|v| v.parse().ok()).unwrap_or(1280.0), std::env::var("DEMO_H").ok().and_then(|v| v.parse().ok()).unwrap_or(800.0)]), ..Default::default() };
    eframe::run_native("craft-files demo", options, Box::new(move |cc| {
        let dialog = FileDialog::new(req, places);
        egui_extras_less_fonts(&cc.egui_ctx);
        Ok(Box::new(Demo { dialog, answer: String::new() }))
    }))
}

fn egui_extras_less_fonts(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::light());
}
