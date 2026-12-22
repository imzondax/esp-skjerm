//! Our own title bar, so the background can run all the way up. It must also do what Windows' bar did.

use eframe::egui::{self, Align, CursorIcon, Layout, ResizeDirection as Edge, Sense, ViewportCommand};

use super::{
    App,
    theme::{Icon, bold},
};

use crate::lang::tr;

impl App {
    pub fn titlebar(&mut self, ui: &mut egui::Ui) {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let bar = ui.interact(ui.max_rect(), ui.scope_id().with("drag"), Sense::click_and_drag());
        if bar.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if bar.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.horizontal_centered(|ui| {
            ui.add_space(18.0);
            ui.add(self.art.icon(Icon::Logo, 26.0));
            ui.label(bold("ESP-skjerm", 15.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                let mut button = |icon, name| {
                    let button = egui::Button::image(self.art.icon(icon, 18.0).alt_text(name)).frame_when_inactive(false);
                    ui.add(button.min_size(egui::vec2(42.0, 32.0))).on_hover_text(name).clicked()
                };
                let command = if button(Icon::Close, tr("Lukk", "Close")) {
                    ViewportCommand::Close
                } else if button(Icon::Maximize, if maximized { tr("Gjenopprett", "Restore") } else { tr("Maksimer", "Maximize") }) {
                    ViewportCommand::Maximized(!maximized)
                } else if button(Icon::Minimize, tr("Minimer", "Minimize")) {
                    ViewportCommand::Minimized(true)
                } else {
                    return;
                };
                ui.ctx().send_viewport_cmd(command);
            });
        });
    }
}

/// Dragging the window's edges to resize it.
pub fn edges(ui: &egui::Ui) {
    let (pos, pressed, maximized) =
        ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.viewport().maximized.unwrap_or(false)));
    let (Some(p), false) = (pos, maximized) else { return };
    let (window, grip) = (ui.max_rect(), 6.0);
    let (left, right) = (p.x < window.left() + grip, p.x > window.right() - grip);
    let (top, bottom) = (p.y < window.top() + grip, p.y > window.bottom() - grip);
    let (edge, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (Edge::NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (Edge::NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (Edge::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (Edge::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (Edge::West, CursorIcon::ResizeWest),
        (_, true, ..) => (Edge::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (Edge::North, CursorIcon::ResizeNorth),
        (.., true) => (Edge::South, CursorIcon::ResizeSouth),
        _ => return,
    };
    ui.ctx().set_cursor_icon(cursor);
    if pressed {
        ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(edge));
    }
}
