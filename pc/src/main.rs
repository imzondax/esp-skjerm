// No console window next to the previewer in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chrome;
mod device;
mod flash;
mod gesture;
mod server;
mod services;
mod usb;
mod window;

use std::{collections::HashMap, path::PathBuf, sync::Mutex, time::Duration};

use anyhow::{Context, Result, anyhow};
use axum::body::Bytes;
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
    Go(usize),
}

#[derive(Clone, Default)]
pub struct Status {
    pub plugins: Vec<String>,
    pub active: usize,
    pub wifi: bool,
    pub usb: bool,
    pub error: Option<String>,
}

/// The only thing the modules share.
pub struct Hub {
    pub frame: watch::Sender<Bytes>,
    pub status: watch::Sender<Status>,
    pub input: mpsc::UnboundedSender<Input>,
    pub data: Mutex<HashMap<&'static str, Value>>,
    pub setup: watch::Sender<flash::Progress>,
    /// Held by whoever has the serial port open.
    pub serial: Mutex<()>,
}

/// Next to the exe in a download; further up (pc/plugins) when run from target/.
pub fn plugin_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.ancestors().skip(1).map(|dir| dir.join("plugins")).find(|p| p.is_dir()).unwrap_or_else(|| "plugins".into())
}

fn main() -> Result<()> {
    let (input, input_rx) = mpsc::unbounded_channel();
    let hub: &'static Hub = Box::leak(Box::new(Hub {
        frame: watch::Sender::new(Bytes::new()),
        status: watch::Sender::new(Status::default()),
        input,
        data: Mutex::default(),
        setup: watch::Sender::new(flash::Progress::default()),
        serial: Mutex::default(),
    }));

    let rt = tokio::runtime::Runtime::new()?;
    rt.spawn(async move {
        if let Err(e) = run(hub, input_rx).await {
            eprintln!("{e:#}");
            hub.status.send_modify(|s| s.error = Some(format!("{e:#}")));
        }
    });
    let window = window::run(hub, &rt);
    rt.shutdown_timeout(Duration::from_secs(2)); // drops the Chrome child, which kills it
    window.map_err(|e| anyhow!("{e}"))
}

async fn run(hub: &'static Hub, input: mpsc::UnboundedReceiver<Input>) -> Result<()> {
    let esp = std::env::args().nth(1).unwrap_or_else(|| "esp-skjerm.local".into());
    let listener = tokio::net::TcpListener::bind(server::ADDR)
        .await
        .with_context(|| format!("{} er opptatt. Kjører programmet allerede?", server::ADDR))?;
    services::start(hub);
    std::thread::spawn(move || usb::run(hub));
    tokio::select! {
        r = server::serve(listener, hub) => r,
        r = chrome::run(hub, input) => r,
        _ = device::run(hub, &esp) => Ok(()),
    }
}
