//! Closing the window can leave the program running behind an icon next to the clock.

use std::sync::mpsc;

use eframe::egui::{self, ViewportCommand};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

use super::{
    App,
    theme::{Icon, bold},
};

use crate::lang::tr;

pub enum Command {
    Show,
    Pause,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon, // removed from the taskbar on drop
    items: [MenuItem; 3],
    commands: mpsc::Receiver<Command>,
}

fn texts() -> [&'static str; 3] {
    [tr("Vis vinduet", "Show the window"), tr("Pause/fortsett sidebytte", "Pause/resume page changes"), tr("Avslutt", "Quit")]
}

impl Tray {
    pub fn new(ctx: &egui::Context, logo: egui::IconData) -> anyhow::Result<Self> {
        let items = texts().map(|text| MenuItem::new(text, true, None));
        let [show, pause, quit] = &items;
        let menu = Menu::with_items(&[show, pause, quit])?;
        let icon = TrayIconBuilder::new()
            .with_tooltip("ESP-skjerm")
            .with_icon(tray_icon::Icon::from_rgba(logo.rgba, logo.width, logo.height)?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        let (tx, commands) = mpsc::channel();
        let send = {
            let ctx = ctx.clone();
            move |command| {
                let _ = tx.send(command);
                ctx.request_repaint();
            }
        };
        let (from_menu, pause, quit) = (send.clone(), pause.id().clone(), quit.id().clone());
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            from_menu(if e.id == quit {
                Command::Quit
            } else if e.id == pause {
                Command::Pause
            } else {
                Command::Show
            })
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                send(Command::Show);
            }
        }));
        Ok(Self { _icon: icon, items, commands })
    }

    pub fn translate(&self) {
        self.items.iter().zip(texts()).for_each(|(item, text)| item.set_text(text));
    }
}

pub fn show(ctx: &egui::Context) {
    for command in [ViewportCommand::Visible(true), ViewportCommand::Minimized(false), ViewportCommand::Focus] {
        ctx.send_viewport_cmd(command);
    }
}

impl App {
    /// Also runs while the window is hidden or minimized.
    pub fn closing(&mut self, ctx: &egui::Context) {
        while let Some(command) = self.tray.as_ref().and_then(|t| t.commands.try_recv().ok()) {
            match command {
                Command::Show => show(ctx),
                Command::Pause => self.hub.config.send_modify(|c| c.playing = !c.playing),
                Command::Quit => {
                    self.quit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        // Without an icon there is no way back, and after an error there is nothing to keep running.
        let can_hide = self.tray.is_some() && self.hub.status.borrow().error.is_none();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit && can_hide {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false)); // closed from the taskbar
            self.ask_close = true;
        }
    }

    pub fn close_question(&mut self, ctx: &egui::Context) {
        let modal = egui::Modal::new(egui::Id::unique("close")).show(ctx, |ui| {
            egui::Frame::new().inner_margin(14).show(ui, |ui| self.close_choices(ui));
        });
        if modal.should_close() {
            self.ask_close = false;
        }
    }

    fn close_choices(&mut self, ui: &mut egui::Ui) {
        let art = self.art;
        ui.set_width(400.0);
        ui.label(bold(tr("Kjøre videre i bakgrunnen?", "Keep running in the background?"), 17.0));
        ui.label(tr("ESP-en virker da som før. Du finner programmet igjen som et ikon nede til høyre, ved klokka.", "The ESP32 then works as before. You find the program again as an icon at the bottom right, by the clock."));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(art.white(Icon::Down, tr("Kjør i bakgrunnen", "Run in the background"))).clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Visible(false));
                ui.close();
            }
            if ui.add(art.button(Icon::Close, tr("Avslutt", "Quit"))).clicked() {
                self.quit = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            if ui.button(tr("Avbryt", "Cancel")).clicked() {
                ui.close();
            }
        });
    }
}
