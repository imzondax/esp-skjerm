//! The window: title bar, pages on the left, live preview in the middle, settings on the right, status at the bottom.

mod inspector;
mod settings;
mod setup;
mod sidebar;
mod stage;
mod statusbar;
mod theme;
mod titlebar;
mod tray;

use std::{
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use eframe::egui;
use tokio::sync::watch;

use crate::{HEIGHT, Hub, Status, WIDTH, autostart, config::Config, flash, patch::Shot, lang::{self, trf}, services::weather::City};

/// What the search for a city has found.
#[derive(Default)]
enum Cities {
    #[default]
    None,
    Searching(mpsc::Receiver<anyhow::Result<Vec<(String, City)>>>),
    Found(Vec<(String, City)>),
    Failed,
}

pub struct App {
    hub: &'static Hub,
    /// Copies for this redraw. Changes to `config` are published when the redraw is done.
    config: Config,
    status: Status,
    frames: watch::Receiver<Option<Shot>>,
    screen: egui::TextureHandle,
    /// The page that slides out.
    old_screen: egui::TextureHandle,
    turn: u32,
    slide: (Instant, i32),
    pressed: bool,
    show_zones: bool,
    art: theme::Art,
    _textures: Vec<egui::TextureHandle>,
    autostart: bool,
    fps: (Instant, u32),
    // The settings page
    show_settings: bool,
    ports: Vec<flash::UsbPort>,
    port: Option<usize>,
    ssid: String,
    password: String,
    importing: Option<mpsc::Receiver<settings::Imported>>,
    import_text: String,
    // The weather page
    city_text: String,
    cities: Cities,
    // Closing
    tray: Option<tray::Tray>,
    ask_close: bool,
    ask_delete: Option<String>,
    quit: bool,
}

/// Blocks until the window is closed.
pub fn run(hub: &'static Hub, rt: &tokio::runtime::Runtime) -> eframe::Result {
    let sheet = image::load_from_memory(include_bytes!("../../assets/icons.png")).expect("bundled picture");
    let logo = sheet.crop_imm(12, 12, 72, 72).to_rgba8(); // the first square, without its empty edge
    let icon = egui::IconData { width: logo.width(), height: logo.height(), rgba: logo.into_raw() };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 790.0])
            .with_min_inner_size([1160.0, 660.0])
            .with_decorations(false)
            .with_icon(icon.clone()),
        ..Default::default()
    };
    let handle = rt.handle().clone();
    let start = move |cc: &eframe::CreationContext<'_>| {
        let (art, textures) = theme::load(&cc.egui_ctx);
        // egui only redraws on input, so wake it when there is something new to show.
        let ctx = cc.egui_ctx.clone();
        let (mut frame, mut status, mut setup) =
            (hub.frame.subscribe(), hub.status.subscribe(), hub.setup.subscribe());
        handle.spawn(async move {
            let mut show = hub.show.subscribe();
            while tokio::select! { r = frame.changed() => r, r = status.changed() => r, r = setup.changed() => r, r = show.changed() => { tray::show(&ctx); r } }.is_ok() {
                ctx.request_repaint();
            }
        });
        let black = egui::ColorImage::filled([WIDTH as usize, HEIGHT as usize], egui::Color32::BLACK);
        let tray = tray::Tray::new(&cc.egui_ctx, icon.clone())
            .inspect_err(|e| hub.log(trf!("Fikk ikke laget ikon ved klokka: {e}", "Could not make the icon by the clock: {e}")))
            .ok();
        let mut frames = hub.frame.subscribe();
        frames.mark_changed();
        Ok(Box::new(App {
            hub,
            config: hub.config.borrow().clone(),
            status: hub.status.borrow().clone(),
            frames,
            old_screen: cc.egui_ctx.load_texture("old screen", black.clone(), egui::TextureOptions::LINEAR),
            turn: 0,
            slide: (Instant::now(), 0),
            screen: cc.egui_ctx.load_texture("screen", black, egui::TextureOptions::LINEAR),
            pressed: false,
            show_zones: true,
            art,
            _textures: textures,
            autostart: autostart::enabled(autostart::NAME),
            fps: (Instant::now(), 0),
            show_settings: false,
            ports: flash::usb_ports(),
            port: None,
            ssid: String::new(),
            password: String::new(),
            importing: None,
            import_text: String::new(),
            city_text: String::new(),
            cities: Cities::default(),
            tray,
            ask_close: false,
            ask_delete: None,
            quit: false,
        }) as Box<dyn eframe::App>)
    };
    eframe::run_native("ESP-skjerm", options, Box::new(start))
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.closing(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.status = self.hub.status.borrow().clone();
        self.config = self.hub.config.borrow().clone();
        if self.frames.has_changed().unwrap_or(false) {
            let shot = self.frames.borrow_and_update().clone();
            if let Some(Shot { image: img, turn, dir }) = shot {
                if std::mem::replace(&mut self.turn, turn) != turn {
                    std::mem::swap(&mut self.screen, &mut self.old_screen);
                    self.slide = (Instant::now(), dir);
                }
                let size = [img.width() as usize, img.height() as usize];
                self.screen.set(egui::ColorImage::from_rgb(size, &img), egui::TextureOptions::LINEAR);
            }
        }
        if self.fps.0.elapsed() >= Duration::from_secs(1) {
            self.fps = (Instant::now(), self.hub.drawn.swap(0, Ordering::Relaxed));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1)); // keeps the FPS readout honest

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.layout(ui));
        if self.ask_close {
            self.close_question(ui.ctx());
        }
        if let Some(id) = self.ask_delete.clone() {
            self.delete_question(ui.ctx(), &id);
        }

        if self.config.language != self.hub.config.borrow().language {
            lang::set(self.config.language);
            self.tray.iter().for_each(tray::Tray::translate);
        }
        self.hub.config.send_if_modified(|config| {
            let changed = *config != self.config;
            if changed {
                *config = self.config.clone();
            }
            changed
        });
    }
}

impl App {
    fn layout(&mut self, ui: &mut egui::Ui) {
        let (art, window, gap) = (self.art, ui.max_rect(), 14.0);
        ui.painter().image(art.background, window, theme::FULL, egui::Color32::WHITE);
        let line = egui::Stroke::new(1.0, theme::BORDER);
        let (title, rest) = window.split_top_bottom_at_y(window.top() + 46.0);
        let (middle, bottom) = rest.split_top_bottom_at_y(rest.bottom() - 58.0);
        ui.painter().hline(window.x_range(), title.bottom(), line);
        ui.painter().hline(window.x_range(), bottom.top(), line);

        let middle = middle.shrink(gap);
        let (left, rest) = middle.split_left_right_at_x(middle.left() + 262.0);
        let (center, right) = rest.split_left_right_at_x(rest.right() - 288.0);
        let center = center.shrink2(egui::vec2(gap, 0.0));

        let area = |ui: &mut egui::Ui, id: &str, rect: egui::Rect| {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
            child.set_clip_rect(rect.expand(4.0));
            child
        };
        self.titlebar(&mut area(ui, "title", title));
        self.sidebar(&mut area(ui, "pages", art.card(ui, left)));
        let inside = art.card(ui, center);
        if self.show_settings {
            self.settings(&mut area(ui, "settings", inside));
        } else {
            self.waves(ui, center);
            self.stage(&mut area(ui, "stage", inside));
        }
        self.inspector(&mut area(ui, "inspector", art.card(ui, right)));
        self.statusbar(&mut area(ui, "status", bottom.shrink2(egui::vec2(20.0, 0.0))));
        titlebar::edges(ui);
    }

    fn find_ports(&mut self) {
        self.ports = flash::usb_ports();
        // Never preselect another device: it could get overwritten by mistake.
        self.port = self.ports.iter().position(flash::UsbPort::is_board);
    }
}
