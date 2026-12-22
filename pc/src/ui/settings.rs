//! "Innstillinger": importing plugins, and setting up the ESP32.

use std::{sync::mpsc, thread};

use eframe::egui;

use super::{
    App,
    theme::{Icon, bold},
};
use crate::{import, pages};

/// The names of the new pages, or None when the user cancelled.
pub type Imported = anyhow::Result<Option<Vec<String>>>;

impl App {
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        if let Some(result) = self.importing.as_ref().map(mpsc::Receiver::try_recv)
            && !matches!(result, Err(mpsc::TryRecvError::Empty))
        {
            self.importing = None;
            self.import_text = match result {
                Ok(Ok(Some(names))) => format!("Importert: {}. Du finner det nederst i listen over sider.", names.join(", ")),
                Ok(Ok(None)) => String::new(),
                Ok(Err(e)) => format!("Ikke importert: {e}."),
                Err(_) => "Ikke importert: noe gikk galt.".into(),
            };
        }

        ui.horizontal(|ui| {
            ui.label(bold("Innstillinger", 18.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Tilbake").clicked() {
                    self.show_settings = false;
                }
            });
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.sections(ui));
    }

    fn sections(&mut self, ui: &mut egui::Ui) {
        ui.label(bold("Importer plugins", 15.0));
        ui.label("En plugin er en mappe med index.html. Velg en zip-fil eller en mappe, med én eller flere plugins i.");
        ui.label("En plugin kan bruke internett og se det sidene viser. Importer bare fra noen du stoler på.");
        ui.add_space(8.0);
        let mut pick = None;
        ui.add_enabled_ui(self.importing.is_none(), |ui| {
            ui.horizontal(|ui| {
                if ui.add(self.art.button(Icon::Plus, "Velg zip-fil …")).clicked() {
                    pick = Some(false);
                }
                if ui.add(self.art.button(Icon::Plus, "Velg mappe …")).clicked() {
                    pick = Some(true);
                }
            });
        });
        if let Some(folder) = pick {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            self.importing = Some(rx);
            self.import_text.clear();
            // The window for choosing a file blocks its thread.
            thread::spawn(move || {
                let run = || import::pick(folder)?.map(|path| import::import(&path, &pages::dir())).transpose();
                let _ = tx.send(run());
                ctx.request_repaint();
            });
        }
        ui.label(&self.import_text);
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);
        self.setup(ui);
    }
}
