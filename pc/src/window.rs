//! The previewer: a native window showing the frames sent to the ESP32. Mouse = finger.

use axum::body::Bytes;
use eframe::egui;
use tokio::sync::watch;

use crate::{HEIGHT, Hub, Input, Phase, WIDTH, flash};

const SCALE: f32 = 2.0;

struct Preview {
    hub: &'static Hub,
    frames: watch::Receiver<Bytes>,
    screen: egui::TextureHandle,
    pressed: bool,
    show_setup: bool,
    ports: Vec<flash::UsbPort>,
    port: Option<usize>,
    ssid: String,
    password: String,
}

/// Blocks until the window is closed.
pub fn run(hub: &'static Hub, rt: &tokio::runtime::Runtime) -> eframe::Result {
    let size = egui::vec2(WIDTH as f32 * SCALE + 16.0, HEIGHT as f32 * SCALE + 110.0);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size(size),
        ..Default::default()
    };
    let handle = rt.handle().clone();
    let start = move |cc: &eframe::CreationContext<'_>| {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        // egui only redraws on input, so wake it when there is something new to show.
        let ctx = cc.egui_ctx.clone();
        let (mut frame, mut status) = (hub.frame.subscribe(), hub.status.subscribe());
        let mut setup = hub.setup.subscribe();
        handle.spawn(async move {
            while tokio::select! { r = frame.changed() => r, r = status.changed() => r, r = setup.changed() => r }.is_ok() {
                ctx.request_repaint();
            }
        });
        let black = egui::ColorImage::filled([WIDTH as usize, HEIGHT as usize], egui::Color32::BLACK);
        let mut frames = hub.frame.subscribe();
        frames.mark_changed();
        let screen = cc.egui_ctx.load_texture("screen", black, egui::TextureOptions::NEAREST);
        Ok(Box::new(Preview {
            hub,
            frames,
            screen,
            pressed: false,
            show_setup: false,
            ports: Vec::new(),
            port: None,
            ssid: String::new(),
            password: String::new(),
        }) as Box<dyn eframe::App>)
    };
    eframe::run_native("ESP-skjerm", options, Box::new(start))
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.frames.has_changed().unwrap_or(false) {
            let jpeg = self.frames.borrow_and_update().clone();
            if let Ok(img) = image::load_from_memory(&jpeg) {
                let size = [img.width() as usize, img.height() as usize];
                let pixels = egui::ColorImage::from_rgb(size, &img.to_rgb8());
                self.screen.set(pixels, egui::TextureOptions::NEAREST);
            }
        }
        let status = self.hub.status.borrow().clone();

        egui::CentralPanel::default().show(ui, |ui| {
            if self.show_setup {
                self.setup(ui);
                return;
            }
            let size = egui::vec2(WIDTH as f32, HEIGHT as f32) * SCALE;
            let screen = ui.add(egui::Image::new(&self.screen).fit_to_exact_size(size)).rect;
            self.mouse(ui, screen);

            ui.horizontal_wrapped(|ui| {
                for (i, name) in status.plugins.iter().enumerate() {
                    if ui.selectable_label(i == status.active, name).clicked() {
                        let _ = self.hub.input.send(Input::Go(i));
                    }
                }
            });
            if ui.button("Sett opp ESP32 …").clicked() {
                self.show_setup = true;
                self.pressed = false;
                self.find_ports();
            }
            if let Some(error) = &status.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            } else if status.usb {
                ui.colored_label(egui::Color32::LIGHT_GREEN, "ESP tilkoblet med USB");
            } else if status.wifi {
                ui.colored_label(egui::Color32::LIGHT_GREEN, "ESP tilkoblet med WiFi");
            } else {
                ui.label("ESP ikke tilkoblet (previeweren virker likevel)");
            }
        });
    }
}

impl Preview {
    fn find_ports(&mut self) {
        self.ports = flash::usb_ports();
        // Never preselect another device: it could get overwritten by mistake.
        self.port = self.ports.iter().position(flash::UsbPort::is_board);
    }

    fn setup(&mut self, ui: &mut egui::Ui) {
        let progress = self.hub.setup.borrow().clone();
        ui.heading("Sett opp ESP32");
        ui.label("Passer bare til kortet NiceMCU-32S-DEV 2.8\" IPS (ESP32, ST7789-skjerm, CST816D-touch).");
        ui.add_space(12.0);
        ui.add_enabled_ui(!progress.busy, |ui| {
            egui::Grid::new("setup").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("COM-port");
                ui.horizontal(|ui| {
                    let name = |p: &flash::UsbPort| p.label.clone();
                    let none = if self.ports.is_empty() { "Fant ingen USB-port" } else { "Velg port" };
                    let selected = self.port.map_or(none.into(), |i| name(&self.ports[i]));
                    egui::ComboBox::from_id_salt("port").width(280.0).selected_text(selected).show_ui(ui, |ui| {
                        for (i, p) in self.ports.iter().enumerate() {
                            ui.selectable_value(&mut self.port, Some(i), name(p));
                        }
                    });
                    if ui.button("Søk på nytt").clicked() {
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
        ui.add_space(12.0);
        if ui.button("Tilbake").clicked() {
            self.show_setup = false;
        }
    }

    /// Reads every event, not the state once per redraw, so a quick tap is never lost.
    fn mouse(&mut self, ui: &egui::Ui, screen: egui::Rect) {
        let at = |pos: egui::Pos2| {
            let p = (pos - screen.min) / SCALE;
            ((p.x as i32).clamp(0, WIDTH - 1), (p.y as i32).clamp(0, HEIGHT - 1))
        };
        for event in ui.input(|i| i.events.clone()) {
            let (phase, (x, y)) = match event {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } => {
                    if pressed && screen.contains(pos) {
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
