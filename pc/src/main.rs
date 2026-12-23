// No console window next to the previewer in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod autostart;
mod chrome;
mod config;
mod flash;
mod gesture;
mod holidays;
mod import;
mod keys;
mod lang;
mod log;
mod pages;
mod patch;
mod protocol;
mod serial;
mod server;
mod services;
mod ui;
mod wifi;

use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, atomic::AtomicU32},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use tokio::sync::{mpsc, watch};

pub const WIDTH: i32 = 320;
pub const HEIGHT: i32 = 240;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
}

/// Anything that controls the screen; sent by both the ESP32 and the window.
pub enum Input {
    Touch(Phase, i32, i32),
    Show(String),
    Step(isize),
}

#[derive(Clone, Default)]
pub struct Status {
    /// Page folders that exist right now. Their order and settings are in the config.
    pub found: Vec<String>,
    pub active: String,
    pub zones: Vec<pages::Zone>,
    pub pinned: bool,
    /// When the wait before the next automatic change of page began.
    pub shown_at: Option<Instant>,
    pub wifi: bool,
    pub usb: bool,
    /// The ESP32 speaks another version of the protocol and must get our firmware.
    pub old_firmware: bool,
    pub last_touch: String,
    pub log: VecDeque<String>,
    pub error: Option<String>,
}

/// The only thing the modules share.
pub struct Hub {
    /// What the active page looks like now.
    pub frame: watch::Sender<Option<patch::Shot>>,
    pub status: watch::Sender<Status>,
    pub config: watch::Sender<config::Config>,
    pub input: mpsc::UnboundedSender<Input>,
    pub data: Mutex<HashMap<&'static str, Value>>,
    pub setup: watch::Sender<flash::Progress>,
    /// Bumped to make both links drop and connect again.
    pub reconnect: watch::Sender<u32>,
    /// Bumped when the program is started again, to bring back a hidden window.
    pub show: watch::Sender<u32>,
    /// Counts presses on "Oppdater nå" for the sports page.
    pub refresh_sports: AtomicU32,
    /// Frames the ESP32 has drawn, for the FPS readout.
    pub drawn: AtomicU32,
    /// Held by whoever has the serial port open.
    pub serial: Mutex<()>,
}

impl Hub {
    pub fn log(&self, line: String) {
        println!("{line}");
        log::write(&line);
        self.status.send_modify(|s| {
            s.log.push_front(line);
            s.log.truncate(50);
        });
    }
}

fn main() -> Result<()> {
    if server::show_running() {
        return Ok(());
    }
    let mut config = config::load();
    if let Some(host) = std::env::args().nth(1) {
        config.host = host;
    }
    lang::set(config.language);
    let (input, input_rx) = mpsc::unbounded_channel();
    let hub: &'static Hub = Box::leak(Box::new(Hub {
        frame: watch::Sender::new(None),
        status: watch::Sender::new(Status::default()),
        config: watch::Sender::new(config),
        input,
        data: Mutex::default(),
        setup: watch::Sender::new(flash::Progress::default()),
        reconnect: watch::Sender::new(0),
        show: watch::Sender::new(0),
        refresh_sports: AtomicU32::new(0),
        drawn: AtomicU32::new(0),
        serial: Mutex::default(),
    }));

    let rt = tokio::runtime::Runtime::new()?;
    rt.spawn(async move {
        if let Err(e) = run(hub, input_rx).await {
            eprintln!("{e:#}");
            hub.status.send_modify(|s| s.error = Some(format!("{e:#}")));
        }
    });
    let window = ui::run(hub, &rt);
    rt.shutdown_timeout(Duration::from_secs(2)); // drops the Chrome child, which kills it
    if hub.status.borrow().error.is_none() {
        config::save(&hub.config.borrow())?; // the last half second
    }
    window.map_err(|e| anyhow!("{e}"))
}

async fn run(hub: &'static Hub, mut input: mpsc::UnboundedReceiver<Input>) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(server::ADDR)
        .await
        .with_context(|| lang::trf!("{} er opptatt. Kjører programmet allerede?", "{} is in use. Is the program already running?", server::ADDR))?;
    config::autosave(hub);
    log::watch();
    services::start(hub);
    std::thread::spawn(move || serial::run(hub));
    tokio::select! {
        r = server::serve(listener, hub) => r,
        _ = draw(hub, &mut input) => Ok(()),
        _ = wifi::run(hub) => Ok(()),
    }
}

/// Starts Chrome again if it stops, so the display comes back by itself.
async fn draw(hub: &Hub, input: &mut mpsc::UnboundedReceiver<Input>) {
    let keyboard = keys::Keyboard::start();
    loop {
        if let Err(e) = chrome::run(hub, input, &keyboard).await {
            let text = lang::trf!("{e}. Prøver igjen …", "{e}. Trying again …");
            if hub.status.borrow().error.is_none() {
                hub.log(text.clone());
            }
            hub.status.send_modify(|s| s.error = Some(text));
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
