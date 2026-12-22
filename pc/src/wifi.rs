//! WiFi link to the ESP32, used when there is no USB link. The ESP32 is the TCP server, so Windows needs no
//! firewall opening.

use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{Notify, mpsc},
    time::{sleep, timeout},
};

use crate::{
    Hub, Input,
    patch::Painter,
    protocol::{self, Event, Flow, PORT},
    serial::set_old_firmware,
    lang::{tr, trf},
};

pub async fn run(hub: &Hub) {
    loop {
        let host = hub.config.borrow().host.clone();
        if let Ok(Ok(stream)) = timeout(Duration::from_secs(5), TcpStream::connect((host.as_str(), PORT))).await {
            hub.status.send_modify(|s| s.wifi = true);
            hub.log(trf!("WiFi: koblet til {host}", "WiFi: connected to {host}"));
            if let Err(e) = session(hub, stream).await {
                hub.log(trf!("WiFi: frakoblet ({e})", "WiFi: disconnected ({e})"));
            }
            hub.status.send_modify(|s| s.wifi = false);
        }
        sleep(Duration::from_secs(2)).await;
    }
}

async fn session(hub: &Hub, stream: TcpStream) -> Result<()> {
    stream.set_nodelay(true)?;
    let (rx, tx) = stream.into_split();
    let version_ok = Notify::new();
    let (drawn, answers) = mpsc::unbounded_channel();
    let mut reconnect = hub.reconnect.subscribe();
    tokio::select! {
        r = read(hub, rx, &drawn, &version_ok) => r,
        r = async { version_ok.notified().await; write(hub, tx, answers).await } => r,
        _ = reconnect.changed() => Ok(()),
    }
}

async fn read(hub: &Hub, mut rx: OwnedReadHalf, drawn: &mpsc::UnboundedSender<u16>, version_ok: &Notify) -> Result<()> {
    let mut m = [0u8; 5];
    loop {
        // The ESP32 sends a heartbeat every second.
        timeout(Duration::from_secs(8), rx.read_exact(&mut m)).await??;
        match protocol::parse_wifi(m).context(tr("ukjent melding", "unknown message"))? {
            Event::Drawn(number) => {
                hub.drawn.fetch_add(1, Ordering::Relaxed);
                drawn.send(number)?;
            }
            Event::Touch(phase, x, y) => hub.input.send(Input::Touch(phase, x, y))?,
            Event::Alive | Event::Again => {
                set_old_firmware(hub, false);
                version_ok.notify_one();
            }
            Event::WrongVersion => set_old_firmware(hub, true),
        }
    }
}

async fn write(hub: &Hub, mut tx: OwnedWriteHalf, mut drawn: mpsc::UnboundedReceiver<u16>) -> Result<()> {
    let (mut frames, mut config, mut status) =
        (hub.frame.subscribe(), hub.config.subscribe(), hub.status.subscribe());
    frames.mark_changed();
    config.mark_changed();
    let mut brightness = None;
    let (mut painter, mut flow) = (Painter::default(), Flow::new());
    loop {
        let usb = status.borrow_and_update().usb;
        if usb {
            painter = Painter::default(); // its screen now follows the USB link
            frames.mark_changed(); // so WiFi starts with a full picture when it takes over
        }
        tokio::select! {
            Some(number) = drawn.recv() => flow.drawn(number),
            r = config.changed() => {
                r?;
                let new = config.borrow_and_update().brightness;
                if brightness.replace(new) != Some(new) {
                    tx.write_all(&protocol::wifi_brightness(new)).await?;
                }
            }
            newest = async {
                if painter.busy() {
                    return Ok(None);
                }
                tokio::select! {
                    r = frames.changed() => r.map(|()| frames.borrow_and_update().clone()),
                    _ = sleep(Duration::from_millis(50)), if painter.unfinished() => Ok(None),
                }
            }, if flow.room() && !usb => {
                if let Some(patch) = painter.next(newest?, flow.fast(), Instant::now())? {
                    tx.write_all(&protocol::wifi_patch(&patch, flow.send(&patch))).await?;
                }
            }
            r = status.changed() => r?, // USB may have come or gone
        }
    }
}
