//! Bottom: the link to the ESP32 and the backlight.

use eframe::egui::{self, RichText};

use super::{
    App,
    theme::{self, Icon},
};
use crate::{flash, protocol::BAUD, lang::{tr, trf}};

impl App {
    pub fn statusbar(&mut self, ui: &mut egui::Ui) {
        let mut reconnect = false;
        ui.horizontal_centered(|ui| {
            let (color, text) = match (self.status.usb, self.status.wifi) {
                (true, _) => (theme::GOOD, "USB"),
                (_, true) => (theme::GOOD, "WiFi"),
                _ => (theme::BAD, tr("Ikke tilkoblet", "Not connected")),
            };
            let (dot, _) = ui.allocate_exact_size(egui::Vec2::splat(12.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.5, color);
            ui.label(text);

            let auto = tr("Finn kortet selv", "Find the board");
            let selected = self.config.port.clone();
            let menu = egui::ComboBox::from_id_salt("port").icon(theme::chevron).width(130.0).selected_text(selected.as_deref().unwrap_or(auto));
            let menu = menu.show_ui(ui, |ui| {
                ui.selectable_value(&mut self.config.port, None, auto);
                for p in &self.ports {
                    ui.selectable_value(&mut self.config.port, Some(p.name.clone()), &p.label);
                }
            });
            if menu.response.clicked() {
                self.ports = flash::usb_ports();
            }
            reconnect |= self.config.port != selected;

            ui.add_space(6.0);
            ui.add(self.art.icon(Icon::Signal, 22.0));
            let host = egui::TextEdit::singleline(&mut self.config.host).desired_width(120.0);
            reconnect |= ui.add(host).on_hover_text(tr("WiFi-adresse, brukes uten kabel. Trykk Enter for å koble til", "WiFi address, used without a cable. Press Enter to connect")).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add(self.art.button(Icon::Refresh, tr("Koble til på nytt", "Reconnect"))).clicked() {
                reconnect = true;
            }
            let speed = if self.status.usb { format!("{} Mbaud · ", BAUD / 1_000_000) } else { String::new() };
            ui.label(RichText::new(trf!("{speed}{} bilder/s", "{speed}{} frames/s", self.fps.1)).color(theme::MUTED));
            if !self.status.last_touch.is_empty() {
                ui.label(RichText::new(trf!("Trykk: {}", "Tap: {}", self.status.last_touch)).color(theme::MUTED));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Slider::new(&mut self.config.brightness, 5..=100).suffix(" %"));
                ui.add(self.art.icon(Icon::Sun, 24.0).alt_text(tr("Lysstyrke", "Brightness"))).on_hover_text(tr("Lysstyrke", "Brightness"));
            });
        });
        if reconnect {
            self.hub.reconnect.send_modify(|n| *n += 1);
        }
    }
}
