//! Left: the pages, in the order they are shown.

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, vec2};

use super::{
    App,
    theme::{self, Icon, bold},
};
use crate::{Input, autostart, pages, lang::{tr, trf}};

/// The picture and colour of a page.
pub fn look(id: &str) -> (Icon, Color32) {
    let looks = [
        ("klokke", Icon::Clock, 0xD9501F),
        ("sol", Icon::Sun, 0xB87400),
        ("vaer", Icon::Cloud, 0x1F6FD0),
        ("pc", Icon::Monitor, 0x0B8A6C),
        ("media", Icon::Music, 0xDB2B62),
        ("fly", Icon::Plane, 0x2B7FA8),
        ("simrig", Icon::Gamepad, 0x6B4DE0),
        ("nyheter", Icon::Log, 0xC2372A),
        ("apper", Icon::Signal, 0x4F7F35),
        ("sport", Icon::Trophy, 0x1B8746),
        ("formel", Icon::Flag, 0xD00600),
        ("plex", Icon::Play, 0xA87400),
    ];
    let (icon, rgb) = looks.iter().find(|(name, ..)| id.contains(name)).map_or((Icon::Page, 0x5A5A62), |(_, icon, rgb)| (*icon, *rgb));
    let [_, r, g, b] = u32::to_be_bytes(rgb);
    (icon, Color32::from_rgb(r, g, b))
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
            ui.label(bold(tr("Sider", "Pages"), 20.0));
        });
        ui.add_space(4.0);
        let shown: Vec<usize> =
            (0..self.config.pages.len()).filter(|i| self.status.found.contains(&self.config.pages[*i].id)).collect();
        let mut swap = None;
        let room = ui.available_height() - 124.0;
        egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (n, &i) in shown.iter().enumerate() {
                let page = &mut self.config.pages[i];
                ui.horizontal(|ui| {
                    ui.set_min_height(36.0);
                    ui.checkbox(&mut page.enabled, "").on_hover_text(tr("Med i rotasjon og sveip", "Part of the rotation and swiping"));
                    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                    let active = page.id == self.status.active;
                    let hovered = ui.rect_contains_pointer(row);
                    if active || hovered {
                        ui.painter().rect_filled(row, 12, if active { theme::BORDER } else { theme::PILL.gamma_multiply(0.5) });
                    }
                    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.spacing_mut().button_padding.x = 7.0;
                    // Always on the page that is shown, so they can be reached without a mouse.
                    let mut arrow = |icon, name, on: bool| {
                        if !active && !hovered {
                            return false;
                        }
                        let button = egui::Button::image(art.icon(icon, 14.0).alt_text(name)).min_size(vec2(26.0, 26.0)).corner_radius(8);
                        ui.add_enabled(on, button).on_hover_text(name).clicked()
                    };
                    if arrow(Icon::Down, tr("Flytt ned", "Move down"), n + 1 < shown.len()) {
                        swap = Some((i, shown[n + 1]));
                    }
                    if arrow(Icon::Up, tr("Flytt opp", "Move up"), n > 0) {
                        swap = Some((i, shown[n - 1]));
                    }
                    let color = if active { Color32::WHITE } else if page.enabled { theme::TEXT } else { theme::MUTED };
                    let (icon, back) = look(&page.id);
                    let square = egui::Rect::from_min_size(row.left_center() + vec2(5.0, -14.0), egui::Vec2::splat(28.0));
                    art.tile(&ui, square, icon, if page.enabled { back } else { theme::PILL });
                    // Room for the square, which is already painted.
                    let content = (art.icon(icon, 33.0).tint(Color32::TRANSPARENT), RichText::new(pages::title(&page.id)).color(color), egui::Atom::grow());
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
