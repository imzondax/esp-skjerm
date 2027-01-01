//! Middle: the frames sent to the ESP32. The mouse works as a finger.

use eframe::egui::{self, Color32, RichText, Stroke, StrokeKind, epaint::RectShape};

use super::{
    App,
    theme::{self, Icon},
};
use std::time::Duration;

use crate::{HEIGHT, Input, Phase, WIDTH, pages, lang::tr};

const FULL: egui::Rect = egui::Rect { min: egui::Pos2::ZERO, max: egui::Pos2 { x: 1.0, y: 1.0 } };
/// The frame around the display, like the real one.
const EDGE: f32 = 16.0;

/// A grid of faint dots behind the display.
pub fn dots(ui: &egui::Ui, area: egui::Rect) {
    let (columns, rows) = ((area.width() / 22.0) as usize, (area.height() / 22.0) as usize);
    let start = area.center() - egui::vec2(columns as f32, rows as f32) * 11.0;
    for n in 0..(columns + 1) * (rows + 1) {
        let at = egui::vec2((n % (columns + 1)) as f32, (n / (columns + 1)) as f32) * 22.0;
        ui.painter().circle_filled(start + at, 1.0, theme::BORDER);
    }
}

impl App {
    pub fn stage(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = &self.status.error {
            ui.colored_label(theme::BAD, error);
        }
        if self.status.old_firmware {
            let text = tr("Kortet har en annen utgave av firmwaren. Trykk «Innstillinger», og så «Skriv firmware».", "The board has another version of the firmware. Press “Settings”, then “Write firmware”.");
            ui.colored_label(theme::BAD, text);
        }
        let room = ui.available_size() - egui::vec2(2.0 * EDGE, 100.0 + 2.0 * EDGE);
        let scale = (room.x / WIDTH as f32).min(room.y / HEIGHT as f32).clamp(1.0, 3.0);
        ui.add_space(((room.y - HEIGHT as f32 * scale) / 2.0).max(0.0));
        ui.vertical_centered(|ui| {
            let size = egui::vec2(WIDTH as f32, HEIGHT as f32) * scale;
            let (device, _) = ui.allocate_exact_size(size + egui::Vec2::splat(2.0 * EDGE), egui::Sense::hover());
            let screen = device.shrink(EDGE);
            let painter = ui.painter();
            painter.rect_filled(device, 30, Color32::BLACK);
            painter.rect_stroke(device, 30, Stroke::new(1.5, Color32::from_gray(0x42)), StrokeKind::Inside);
            let (since, dir) = self.slide;
            let left = 1.0 - (since.elapsed().as_secs_f32() / 0.4).min(1.0);
            let left = if dir == 0 { 0.0 } else { left * left * left }; // fast at first, then slows down
            let painter = &painter.with_clip_rect(screen);
            for (texture, at) in [(&self.old_screen, left - 1.0), (&self.screen, left)] {
                let rect = screen.translate(egui::vec2(at * size.x * dir as f32, 0.0));
                painter.add(RectShape::filled(rect, 14, Color32::WHITE).with_texture(texture.id(), FULL));
            }
            let painter = ui.painter();
            if left > 0.0 {
                ui.ctx().request_repaint_after(Duration::from_millis(8));
            } else if self.show_zones {
                let pointer = ui.input(|i| i.pointer.latest_pos());
                for z in &self.status.zones {
                    let min = screen.min + egui::vec2(z.x, z.y) * scale;
                    let rect = egui::Rect::from_min_size(min, egui::vec2(z.w, z.h) * scale);
                    if pointer.is_some_and(|p| rect.contains(p)) {
                        painter.rect_stroke(rect, 10.0 * scale, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
                        let font = egui::FontId::monospace(12.0);
                        let at = rect.left_top() + egui::vec2(14.0, 8.0);
                        painter.text(at, egui::Align2::LEFT_TOP, &z.btn, font, theme::MUTED);
                    } else {
                        let faint = Color32::WHITE.gamma_multiply(0.3);
                        painter.rect_stroke(rect, 10.0 * scale, Stroke::new(1.0, faint), StrokeKind::Inside);
                    }
                }
            }
            self.mouse(ui, screen, scale);
        });

        ui.add_space(12.0);
        let art = self.art;
        // The row's width is known from the last redraw; that is what centres it.
        let id = ui.scope_id().with("controls");
        let width = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            let start = ui.cursor().left();
            let step = |dir| {
                let _ = self.hub.input.send(Input::Step(dir));
            };
            let choice = |icon, text: &str, on: bool| if on { art.white(icon, text) } else { art.button(icon, text) };
            if ui.add(art.button(Icon::Previous, tr("Forrige", "Previous"))).clicked() {
                step(-1);
            }
            let playing = self.config.playing;
            let (icon, text) = if playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Auto") };
            if ui.add(choice(icon, text, playing)).on_hover_text(if playing { tr("Bli på denne siden", "Stay on this page") } else { tr("Bytt side automatisk", "Change page automatically") }).clicked() {
                self.config.playing = !playing;
            }
            // Shows how long is left before the next page slides in.
            let status = &self.status;
            let page = self.config.pages.iter().find(|p| p.id == status.active);
            let more = pages::step(&self.config.pages, &status.found, &status.active, 1).is_some();
            let part = match (page, status.shown_at) {
                (Some(page), Some(since)) if playing && !status.pinned && more => {
                    ui.ctx().request_repaint_after(Duration::from_millis(33));
                    since.elapsed().as_secs_f32() / page.seconds as f32
                }
                _ => 0.0,
            };
            if art.filling(ui, Icon::Next, tr("Neste", "Next"), part).clicked() {
                step(1);
            }
            // The text changes too, because hovering looks like being selected.
            let pinned = self.status.pinned;
            let pin = ui.add(choice(Icon::Pin, if pinned { tr("Låst", "Locked") } else { tr("Lås siden", "Lock page") }, pinned));
            if pin.on_hover_text(tr("Stopper rotasjon og sveip. Knappene reagerer straks du tar på dem.", "Stops the rotation and swiping. Buttons react as soon as you touch them.")).clicked() {
                self.hub.status.send_modify(|s| s.pinned = !s.pinned);
            }
            let text = if self.show_zones { tr("Skjul knapper", "Hide buttons") } else { tr("Vis knapper", "Show buttons") };
            if ui.add(choice(Icon::Check, text, self.show_zones)).on_hover_text(tr("Marker knappene i bildet", "Mark the buttons in the picture")).clicked() {
                self.show_zones = !self.show_zones;
            }
            ui.data_mut(|d| d.insert_temp(id, ui.min_rect().right() - start));
        });
        if let Some(line) = self.status.log.front() {
            ui.vertical_centered(|ui| ui.label(RichText::new(line).color(theme::MUTED).small()));
        }
    }

    /// Reads every event, not the state once per redraw, so a quick tap is never lost.
    fn mouse(&mut self, ui: &egui::Ui, screen: egui::Rect, scale: f32) {
        let at = |pos: egui::Pos2| {
            let p = (pos - screen.min) / scale;
            ((p.x as i32).clamp(0, WIDTH - 1), (p.y as i32).clamp(0, HEIGHT - 1))
        };
        for event in ui.input(|i| i.events.clone()) {
            let (phase, (x, y)) = match event {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } => {
                    // An open menu may cover the screen.
                    let on_top = ui.ctx().layer_id_at(pos).is_none_or(|layer| layer == ui.layer_id());
                    if pressed && screen.contains(pos) && on_top {
                        self.pressed = true;
                        (Phase::Down, at(pos))
                    } else if !pressed && self.pressed {
                        self.pressed = false;
                        (Phase::Up, at(pos))
                    } else {
                        continue;
                    }
                }
                egui::Event::PointerMoved(pos) if self.pressed => (Phase::Move, at(pos)),
                _ => continue,
            };
            let _ = self.hub.input.send(Input::Touch(phase, x, y)); // fails only while shutting down
        }
    }
}
