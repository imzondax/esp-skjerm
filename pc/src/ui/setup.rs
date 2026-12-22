//! The part of "Innstillinger" that writes the firmware and the WiFi login over USB.

use eframe::egui;

use super::{App, theme};
use crate::flash;

impl App {
    pub fn setup(&mut self, ui: &mut egui::Ui) {
        let progress = self.hub.setup.borrow().clone();
        ui.label(theme::bold("Sett opp ESP32", 15.0));
        ui.label("Passer bare til kortet NiceMCU-32S-DEV 2.8\" IPS (ESP32, ST7789-skjerm, CST816D-touch).");
        ui.add_space(12.0);
        ui.add_enabled_ui(!progress.busy, |ui| {
            egui::Grid::new("setup").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("COM-port");
                ui.horizontal(|ui| {
                    let name = |p: &flash::UsbPort| p.label.clone();
                    let none = if self.ports.is_empty() { "Fant ingen USB-port" } else { "Velg port" };
                    let selected = self.port.map_or(none.into(), |i| name(&self.ports[i]));
                    egui::ComboBox::from_id_salt("port").icon(theme::chevron).width(190.0).truncate().selected_text(selected).show_ui(ui, |ui| {
                        for (i, p) in self.ports.iter().enumerate() {
                            ui.selectable_value(&mut self.port, Some(i), name(p));
                        }
                    });
                    if ui.button("Søk").on_hover_text("Let etter porter på nytt").clicked() {
                        self.find_ports();
                    }
                });
                ui.end_row();
                let label = ui.label("WiFi-navn (2,4 GHz)");
                ui.text_edit_singleline(&mut self.ssid).labelled_by(label.id);
                ui.end_row();
                let label = ui.label("WiFi-passord");
                ui.add(egui::TextEdit::singleline(&mut self.password).password(true)).labelled_by(label.id);
                ui.end_row();
            });
            ui.add_space(12.0);
            let wifi = flash::wifi_line(&self.ssid, &self.password);
            let port = self.port.map(|i| &self.ports[i]);
            ui.horizontal(|ui| {
                let no_wifi = self.ssid.is_empty() && self.password.is_empty();
                let write = ui.add_enabled(port.is_some() && (no_wifi || wifi.is_ok()), egui::Button::new("Skriv firmware"));
                if let (true, Some(port)) = (write.clicked(), port) {
                    flash::start(self.hub, port.clone(), true, wifi.clone().ok());
                }
                let save = ui.add_enabled(port.is_some() && wifi.is_ok(), egui::Button::new("Lagre bare WiFi"));
                if let (true, Some(port)) = (save.clicked(), port) {
                    flash::start(self.hub, port.clone(), false, wifi.clone().ok());
                }
            });
            if let (Err(e), false) = (&wifi, self.ssid.is_empty() && self.password.is_empty()) {
                ui.label(*e);
            }
            ui.label("«Skriv firmware» erstatter programmet som ligger på ESP-en.");
            ui.label("Tomme WiFi-felt beholder nettverket som er lagret fra før.");
        });
        ui.add_space(12.0);
        if let Some(part) = progress.part {
            ui.add(egui::ProgressBar::new(part).show_percentage());
        }
        ui.label(&progress.text);
    }
}
