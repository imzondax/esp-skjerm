//! Right: settings for the page that is shown.

use std::{sync::{atomic::Ordering, mpsc}, thread};

use chrono::{DateTime, Datelike, Local, NaiveDate};
use eframe::egui::{self, RichText};

use super::{
    App, Cities,
    theme::{self, Icon, bold},
};
use crate::{
    actions::{Action, Binding, MediaKey},
    holidays, keys, pages,
    lang::{self, tr, trf},
    services::weather::{self, City},
};

const MEDIA: [(MediaKey, &str, &str); 6] = [
    (MediaKey::PlayPause, "Spill/pause", "Play/pause"),
    (MediaKey::Next, "Neste spor", "Next track"),
    (MediaKey::Previous, "Forrige spor", "Previous track"),
    (MediaKey::VolumeUp, "Volum opp", "Volume up"),
    (MediaKey::VolumeDown, "Volum ned", "Volume down"),
    (MediaKey::Mute, "Demp lyd", "Mute"),
];

fn name(action: &Action) -> &'static str {
    match action {
        Action::None => tr("Ingen", "None"),
        Action::Keys(_) => tr("Hurtigtast", "Shortcut"),
        Action::Media(key) => MEDIA.iter().find(|(k, ..)| k == key).map_or("?", |(_, no, en)| tr(no, en)),
    }
}

impl App {
    pub fn inspector(&mut self, ui: &mut egui::Ui) {
        let art = self.art;
        let Some(page) = self.config.pages.iter_mut().find(|p| p.id == self.status.active) else { return };
        ui.horizontal(|ui| {
            ui.add(art.icon(Icon::Shown, 26.0));
            ui.add_space(6.0);
            ui.label(bold(pages::title(&page.id), 18.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let last = self.status.found.len() < 2; // something must be left to show
                let button = egui::Button::image(art.icon(Icon::Trash, 18.0).alt_text(tr("Slett siden", "Delete page")));
                if ui.add_enabled(!last, button).on_hover_text(tr("Slett siden", "Delete page")).clicked() {
                    self.ask_delete = Some(page.id.clone());
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(tr("Vises i", "Shown for"));
            let menu = egui::ComboBox::from_id_salt("seconds").width(84.0).selected_text(format!("{} s", page.seconds));
            menu.icon(theme::chevron).show_ui(ui, |ui| {
                for seconds in [5, 10, 15, 20, 30, 60, 120, 300] {
                    ui.selectable_value(&mut page.seconds, seconds, format!("{seconds} s"));
                }
            });
        });
        if page.id.contains("sport") || page.id.contains("formel") {
            let data = self.hub.data.lock().unwrap().get("sports").cloned().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(tr("Hentes hvert", "Update every"));
                let minutes = &mut self.config.sports_minutes;
                let menu = egui::ComboBox::from_id_salt("sports").width(84.0).selected_text(format!("{minutes} min"));
                menu.icon(theme::chevron).show_ui(ui, |ui| {
                    for choice in [30, 45, 60] {
                        ui.selectable_value(minutes, choice, format!("{choice} min"));
                    }
                });
            });
            let busy = data["presses"] != self.hub.refresh_sports.load(Ordering::Relaxed);
            if ui.add_enabled(!busy, art.button(Icon::Refresh, tr("Oppdater nå", "Update now"))).clicked() {
                self.hub.refresh_sports.fetch_add(1, Ordering::Relaxed);
            }
            let fetched = data["fetched"].as_str().and_then(|t| t.parse::<DateTime<Local>>().ok());
            let failed: Vec<_> = data["failed"].as_array().into_iter().flatten().filter_map(|f| f.as_str()).collect();
            let text = match fetched {
                _ if busy => tr("Henter …", "Updating …").into(),
                Some(t) => trf!("Sist hentet {}", "Last updated {}", t.format(tr("%d.%m kl. %H:%M", "%d %b, %H:%M"))),
                None => tr("Ikke hentet ennå", "Not updated yet").into(),
            };
            ui.label(RichText::new(text).color(theme::MUTED).small());
            if !busy && !failed.is_empty() {
                let text = trf!("Ingen svar fra {}. Viser det som er lagret.", "No answer from {}. Showing what is saved.", failed.join(", "));
                ui.label(RichText::new(text).color(theme::BAD).small());
            }
        }
        if page.id.contains("klokke") {
            countdown(ui, &mut self.config.countdown);
        }
        if page.id.contains("vaer") {
            city(ui, &mut self.config.city, &mut self.city_text, &mut self.cities);
        }
        ui.separator();
        let heading = |ui: &mut egui::Ui, icon, text| {
            ui.horizontal(|ui| {
                ui.add(art.icon(icon, 22.0));
                ui.add_space(4.0);
                ui.label(bold(text, 15.0));
            });
        };
        heading(ui, Icon::Wrench, tr("Knapper", "Buttons"));
        if self.status.zones.is_empty() {
            ui.label(RichText::new(tr("Denne siden har ingen knapper.", "This page has no buttons.")).color(theme::MUTED));
        }
        let room = ui.available_height() - 210.0;
        egui::ScrollArea::vertical().id_salt("buttons").max_height(room.max(80.0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for zone in &self.status.zones {
                let mut b = pages::binding(page, zone);
                let before = b.clone();
                let header = egui::CollapsingHeader::new(format!("{} – {}", zone.label, name(&b.action)));
                let arrow = move |ui: &mut egui::Ui, open: f32, response: &egui::Response| {
                    let turn = egui::emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
                    let points = [(-2.0, -4.0), (2.0, 0.0), (-2.0, 4.0)];
                    let at = |(x, y)| response.rect.center() + turn * egui::vec2(x, y);
                    ui.painter().line(points.map(at).to_vec(), egui::Stroke::new(1.8, theme::TEXT));
                };
                header.id_salt(&zone.btn).icon(arrow).show(ui, |ui| binding(ui, &mut b));
                if b != before {
                    page.bindings.insert(zone.btn.clone(), b);
                }
            }
        });
        ui.separator();
        heading(ui, Icon::Log, tr("Hendelser", "Events"));
        egui::Frame::new().fill(ui.visuals().extreme_bg_color).stroke(egui::Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(10).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("log").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                for line in &self.status.log {
                    ui.label(RichText::new(line).size(11.5));
                }
            });
        });
    }
}

/// "tor. 24. des."
fn short_date(date: NaiveDate) -> String {
    if lang::english() {
        return date.format("%a %-d %b").to_string();
    }
    let days = ["man.", "tir.", "ons.", "tor.", "fre.", "lør.", "søn."];
    let months = ["jan.", "feb.", "mars", "apr.", "mai", "juni", "juli", "aug.", "sep.", "okt.", "nov.", "des."];
    format!("{} {}. {}", days[date.weekday() as usize], date.day(), months[date.month0() as usize])
}

/// The holidays of the next year. A click chooses what the clock page counts down to.
fn countdown(ui: &mut egui::Ui, choice: &mut String) {
    ui.add_space(4.0);
    ui.label(bold(tr("Nedtelling", "Countdown"), 15.0));
    ui.horizontal(|ui| {
        ui.selectable_value(choice, holidays::NEXT.into(), tr("Neste høytid", "Next holiday"));
        ui.selectable_value(choice, holidays::NONE.into(), tr("Ingen", "None"));
    });
    ui.label(RichText::new(tr("Eller velg en dag. Røde dager er røde.", "Or choose a day. Days off are red.")).color(theme::MUTED).small());
    let room = (ui.available_height() - 230.0).max(120.0);
    egui::ScrollArea::vertical().id_salt("holidays").max_height(room).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for day in holidays::upcoming(Local::now().naive_local()) {
            let selected = *choice == day.id;
            let color = if day.red && !selected { theme::BAD } else { theme::TEXT };
            let faint = if selected { theme::TEXT } else { theme::MUTED };
            let text = (RichText::new(day.name).color(color), egui::Atom::grow(), RichText::new(short_date(day.start.date())).color(faint).small());
            let row = egui::Button::selectable(selected, text).min_size(egui::vec2(ui.available_width(), 26.0));
            if ui.add(row).clicked() {
                *choice = day.id.into();
            }
        }
    });
}

/// Search, and click the right one.
fn city(ui: &mut egui::Ui, choice: &mut City, text: &mut String, cities: &mut Cities) {
    ui.add_space(4.0);
    ui.label(bold(trf!("By: {}", "City: {}", choice.name), 15.0));
    let clicked = ui.horizontal(|ui| {
        let field = ui.add(egui::TextEdit::singleline(text).hint_text(tr("Skriv en by", "Type a city")).desired_width(150.0));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.button(tr("Søk", "Search")).clicked() || enter
    });
    if clicked.inner && !text.trim().is_empty() {
        let ((send, answer), text, ctx) = (mpsc::channel(), text.trim().to_owned(), ui.ctx().clone());
        thread::spawn(move || {
            let _ = send.send(weather::search(&text));
            ctx.request_repaint();
        });
        *cities = Cities::Searching(answer);
    }
    if let Cities::Searching(answer) = cities
        && let Ok(answer) = answer.try_recv()
    {
        *cities = answer.map_or(Cities::Failed, Cities::Found);
    }
    let say = |ui: &mut egui::Ui, text| ui.label(RichText::new(text).color(theme::MUTED).small());
    let mut done = false;
    match cities {
        Cities::None => {}
        Cities::Searching(_) => _ = say(ui, tr("Søker …", "Searching …")),
        Cities::Failed => _ = say(ui, tr("Fikk ikke svar. Prøv igjen.", "No answer. Try again.")),
        Cities::Found(found) if found.is_empty() => _ = say(ui, tr("Fant ingen by med det navnet.", "Found no city with that name.")),
        Cities::Found(found) => {
            let room = (ui.available_height() - 230.0).max(120.0);
            egui::ScrollArea::vertical().id_salt("cities").max_height(room).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (long, city) in found {
                    let row = egui::Button::selectable(city == choice, long.as_str()).truncate().min_size(egui::vec2(ui.available_width(), 26.0));
                    if ui.add(row).on_hover_text(long.as_str()).clicked() {
                        *choice = city.clone();
                        done = true;
                    }
                }
            });
        }
    }
    if done {
        (*text, *cities) = (String::new(), Cities::None);
    }
    say(ui, tr("Vær: MET Norge (Yr). Byer: Open-Meteo, GeoNames.", "Weather: MET Norway (Yr). Cities: Open-Meteo, GeoNames."));
}

fn binding(ui: &mut egui::Ui, b: &mut Binding) {
    egui::ComboBox::from_id_salt("action").icon(theme::chevron).width(190.0).selected_text(name(&b.action)).show_ui(ui, |ui| {
        ui.selectable_value(&mut b.action, Action::None, tr("Ingen", "None"));
        for (key, no, en) in MEDIA {
            ui.selectable_value(&mut b.action, Action::Media(key), tr(no, en));
        }
        if ui.selectable_label(matches!(b.action, Action::Keys(_)), tr("Hurtigtast", "Shortcut")).clicked() {
            b.action = Action::Keys(String::new());
        }
    });
    if let Action::Keys(keys) = &mut b.action {
        ui.add(egui::TextEdit::singleline(keys).hint_text("ctrl+shift+m"));
        if let Err(e) = keys::parse(keys) {
            ui.label(RichText::new(e).color(theme::BAD).small());
        }
    }
    ui.horizontal(|ui| {
        ui.label(tr("Pause mellom trykk", "Pause between taps"));
        ui.add(egui::DragValue::new(&mut b.cooldown_ms).range(0..=10_000).suffix(" ms"));
    });
    ui.horizontal(|ui| {
        ui.label(tr("Må holdes i", "Must be held for"));
        ui.add(egui::DragValue::new(&mut b.hold_ms).range(0..=5_000).suffix(" ms"));
    });
}
