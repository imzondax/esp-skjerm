//! The part of "Innstillinger" that writes the firmware and the WiFi login over USB.

use eframe::egui;

use super::{App, theme};
use crate::{flash, lang::tr};

impl App {
    pub fn setup(&mut self, ui: &mut egui::Ui) {
        let progress = self.hub.setup.borrow().clone();
        ui.label(theme::bold(tr("Sett opp ESP32", "Set up the ESP32"), 15.0));
        ui.label(tr(
            "Passer bare til kortet NiceMCU-32S-DEV 2.8\" IPS (ESP32, ST7789-skjerm, CST816D-touch).",
            "Works only with the NiceMCU-32S-DEV 2.8\" IPS board (ESP32, ST7789, CST816D).",
        ));
        ui.add_space(12.0);
        ui.add_enabled_ui(!progress.busy, |ui| {
            egui::Grid::new("setup").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label(tr("COM-port", "COM port"));
                ui.horizontal(|ui| {
                    let name = |p: &flash::UsbPort| p.label.clone();
                    let none = if self.ports.is_empty() { tr("Fant ingen USB-port", "No USB port found") } else { tr("Velg port", "Choose port") };
                    let selected = self.port.map_or(none.into(), |i| name(&self.ports[i]));
                    egui::ComboBox::from_id_salt("port").icon(theme::chevron).width(190.0).truncate().selected_text(selected).show_ui(ui, |ui| {
                        for (i, p) in self.ports.iter().enumerate() {
                            ui.selectable_value(&mut self.port, Some(i), name(p));
                        }
                    });
                    if ui.button(tr("Søk", "Search")).on_hover_text(tr("Let etter porter på nytt", "Look for ports again")).clicked() {
                        self.find_ports();
                    }
                });
                ui.end_row();
                let label = ui.label(tr("WiFi-navn (2,4 GHz)", "WiFi name (2.4 GHz)"));
                ui.text_edit_singleline(&mut self.ssid).labelled_by(label.id);
                ui.end_row();
                let label = ui.label(tr("WiFi-passord", "WiFi password"));
                ui.add(egui::TextEdit::singleline(&mut self.password).password(true)).labelled_by(label.id);
                ui.end_row();
            });
            ui.add_space(12.0);
            let wifi = flash::wifi_line(&self.ssid, &self.password);
            let port = self.port.map(|i| &self.ports[i]);
            ui.horizontal(|ui| {
                let no_wifi = self.ssid.is_empty() && self.password.is_empty();
                let write = ui.add_enabled(port.is_some() && (no_wifi || wifi.is_ok()), self.art.white(theme::Icon::Down, tr("Skriv firmware", "Write firmware")));
                if let (true, Some(port)) = (write.clicked(), port) {
                    flash::start(self.hub, port.clone(), true, wifi.clone().ok());
                }
                let save = ui.add_enabled(port.is_some() && wifi.is_ok(), self.art.button(theme::Icon::Check, tr("Lagre bare WiFi", "Save only WiFi")));
                if let (true, Some(port)) = (save.clicked(), port) {
                    flash::start(self.hub, port.clone(), false, wifi.clone().ok());
                }
            });
            if let (Err(e), false) = (&wifi, self.ssid.is_empty() && self.password.is_empty()) {
                ui.label(*e);
            }
            ui.label(tr("«Skriv firmware» erstatter programmet som ligger på ESP-en.", "“Write firmware” replaces the program on the ESP32."));
            ui.label(tr("Tomme WiFi-felt beholder nettverket som er lagret fra før.", "Empty WiFi fields keep the network that is already saved."));
        });
        ui.add_space(12.0);
        if let Some(part) = progress.part {
            let text = egui::RichText::new(format!("{:.0} %", part * 100.0)).color(theme::TEXT);
            ui.add(egui::ProgressBar::new(part).fill(egui::Color32::from_gray(0x62)).text(text));
        }
        ui.label(&progress.text);
    }
}
