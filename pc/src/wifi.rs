//! WiFi link to the ESP32, used when there is no USB link. The ESP32 is the TCP server, so Windows needs no
//! firewall opening.

use std::{sync::atomic::Ordering, time::Duration};

use anyhow::{Context, Result};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::Notify,
    time::{sleep, timeout},
};

use crate::{
    Hub, Input,
    patch::{self, Frame},
    protocol::{self, Event, MAX_FRAME, PORT},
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
    let (drawn, version_ok) = (Notify::new(), Notify::new());
    let mut reconnect = hub.reconnect.subscribe();
    tokio::select! {
        r = read(hub, rx, &drawn, &version_ok) => r,
        r = async { version_ok.notified().await; write(hub, tx, &drawn).await } => r,
        _ = reconnect.changed() => Ok(()),
    }
}

async fn read(hub: &Hub, mut rx: OwnedReadHalf, drawn: &Notify, version_ok: &Notify) -> Result<()> {
    let mut m = [0u8; 5];
    loop {
        // The ESP32 sends a heartbeat every second.
        timeout(Duration::from_secs(8), rx.read_exact(&mut m)).await??;
        match protocol::parse_wifi(m).context(tr("ukjent melding", "unknown message"))? {
            Event::Drawn => {
                hub.drawn.fetch_add(1, Ordering::Relaxed);
                drawn.notify_one();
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

async fn write(hub: &Hub, mut tx: OwnedWriteHalf, drawn: &Notify) -> Result<()> {
    let (mut frames, mut config, mut status) =
        (hub.frame.subscribe(), hub.config.subscribe(), hub.status.subscribe());
    frames.mark_changed();
    config.mark_changed();
    let mut brightness = None;
    let mut shown: Option<Frame> = None;
    let mut ready = true; // the last frame is drawn; newer frames replace each other while we wait
    loop {
        let usb = status.borrow_and_update().usb;
        if usb {
            shown = None; // its screen now follows the USB link
            frames.mark_changed(); // so WiFi starts with a full picture when it takes over
        }
        tokio::select! {
            _ = drawn.notified(), if !ready => ready = true,
            r = config.changed() => {
                r?;
                let new = config.borrow_and_update().brightness;
                if brightness.replace(new) != Some(new) {
                    tx.write_all(&protocol::wifi_brightness(new)).await?;
                }
            }
            r = frames.changed(), if ready && !usb => {
                r?;
                // No sliding here: 20 strips, each with an answer, stutter on a poor WiFi link.
                let Some(frame) = frames.borrow_and_update().clone().map(|shot| shot.image) else { continue };
                if let Some(patch) = patch::between(shown.as_ref(), &frame)? && patch.jpeg.len() <= MAX_FRAME {
                    tx.write_all(&protocol::wifi_patch(&patch)).await?;
                    shown = Some(frame);
                    ready = false;
                }
            }
            r = status.changed() => r?, // USB may have come or gone
        }
    }
}
