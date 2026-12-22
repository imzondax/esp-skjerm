//! Left: the pages, in the order they are shown.

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, vec2};

use super::{
    App,
    theme::{self, Icon, bold},
};
use crate::{Input, autostart, pages, lang::{tr, trf}};

pub fn icon(id: &str) -> Icon {
    let icons = [
        ("klokke", Icon::Clock),
        ("vaer", Icon::Sun),
        ("pc", Icon::Monitor),
        ("media", Icon::Music),
        ("simrig", Icon::Gamepad),
        ("nyheter", Icon::Log),
        ("apper", Icon::Signal),
        ("sport", Icon::Trophy),
        ("formel", Icon::Flag),
    ];
    icons.iter().find(|(name, _)| id.contains(name)).map_or(Icon::Page, |(_, icon)| *icon)
}

impl App {
    pub fn delete_question(&mut self, ctx: &egui::Context, id: &str) {
        let art = self.art;
        let modal = egui::Modal::new(egui::Id::unique("delete")).show(ctx, |ui| {
            egui::Frame::new().inner_margin(14).show(ui, |ui| {
                ui.set_width(400.0);
                ui.label(bold(trf!("Slette {}?", "Delete {}?", pages::title(id)), 17.0));
                ui.label(tr("Mappen flyttes til papirkurven, så du kan hente den tilbake. Valgene for knappene på siden blir borte.", "The folder is moved to the recycle bin, so you can get it back. The choices for the buttons on the page are lost."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(art.button(Icon::Trash, tr("Slett", "Delete"))).clicked() {
                        match pages::delete(id) {
                            // Or a new page with the same name would get the old buttons.
                            Ok(()) => {
                                self.config.pages.retain(|p| p.id != id);
                                self.hub.log(trf!("Slettet {id}", "Deleted {id}"));
                            }
                            Err(e) => self.hub.log(trf!("Fikk ikke slettet {id}: {e}", "Could not delete {id}: {e}")),
                        }
                        ui.close();
                    }
                    if ui.button(tr("Avbryt", "Cancel")).clicked() {
                        ui.close();
                    }
                });
            });
        });
        if modal.should_close() {
            self.ask_delete = None;
        }
    }

    pub fn sidebar(&mut self, ui: &mut egui::Ui) {
        let art = self.art;
        ui.horizontal(|ui| {
            ui.add(art.icon(Icon::Layers, 24.0));
            ui.add_space(6.0);
            ui.label(bold(tr("Sider", "Pages"), 16.0));
        });
        ui.add_space(4.0);
        let shown: Vec<usize> =
            (0..self.config.pages.len()).filter(|i| self.status.found.contains(&self.config.pages[*i].id)).collect();
        let mut swap = None;
        let room = ui.available_height() - 170.0;
        egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
            for (n, &i) in shown.iter().enumerate() {
                let page = &mut self.config.pages[i];
                ui.horizontal(|ui| {
                    ui.set_min_height(38.0);
                    ui.checkbox(&mut page.enabled, "").on_hover_text(tr("Med i rotasjon og sveip", "Part of the rotation and swiping"));
                    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
                    let active = page.id == self.status.active;
                    if active {
                        art.glow(ui, row);
                    }
                    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.spacing_mut().button_padding.x = 7.0;
                    let mut arrow = |icon, name, on: bool| {
                        let button = egui::Button::image(art.icon(icon, 14.0).alt_text(name)).min_size(vec2(28.0, 28.0));
                        ui.add_enabled(on, button).on_hover_text(name).clicked()
                    };
                    if arrow(Icon::Down, tr("Flytt ned", "Move down"), n + 1 < shown.len()) {
                        swap = Some((i, shown[n + 1]));
                    }
                    if arrow(Icon::Up, tr("Flytt opp", "Move up"), n > 0) {
                        swap = Some((i, shown[n - 1]));
                    }
                    let color = if active { Color32::WHITE } else if page.enabled { theme::TEXT } else { theme::MUTED };
                    let content = (art.icon(icon(&page.id), 22.0), RichText::new(pages::title(&page.id)).color(color), egui::Atom::grow());
                    let item = egui::Button::new(content).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE);
                    let size = ui.available_size();
                    if ui.add(item.min_size(size).truncate()).clicked() {
                        let _ = self.hub.input.send(Input::Show(page.id.clone()));
                    }
                });
            }
            ui.add_space(4.0);
            let new = ui.add(art.button(Icon::Plus, tr("Ny side", "New page")));
            if new.on_hover_text(tr("Lager en mappe med en enkel mal du kan endre", "Makes a folder with a simple template you can change")).clicked() {
                match pages::create() {
                    Ok(name) => self.hub.log(trf!("Laget {}", "Created {}", pages::dir().join(name).join("index.html").display())),
                    Err(e) => self.hub.log(trf!("Fikk ikke laget ny side: {e}", "Could not make a new page: {e}")),
                }
            }
        });
        if let Some((a, b)) = swap {
            self.config.pages.swap(a, b);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let settings = art.button(Icon::Gear, tr("Innstillinger", "Settings")).min_size(vec2(ui.available_width(), 42.0));
            if ui.add(settings).clicked() {
                self.show_settings = true;
                self.pressed = false;
                self.find_ports();
            }
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::left_to_right(Align::Center), |ui| {
                ui.add(art.icon(Icon::Windows, 20.0));
                ui.label(tr("Start med Windows", "Start with Windows"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if art.toggle(ui, &mut self.autostart, tr("Start med Windows", "Start with Windows")).changed()
                        && let Err(e) = autostart::set(autostart::NAME, self.autostart)
                    {
                        self.hub.log(trf!("Fikk ikke endret oppstart: {e}", "Could not change the startup setting: {e}"));
                        self.autostart = !self.autostart;
                    }
                });
            });
            ui.add_space(4.0);
            ui.separator();
        });
    }
}
