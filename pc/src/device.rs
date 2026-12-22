//! WiFi link to the ESP32, used when there is no USB link. The ESP32 is the TCP server so Windows needs no firewall opening.
//! PC -> ESP: u32 LE length + JPEG. ESP -> PC: 5 bytes: kind, x u16 LE, y u16 LE.

use std::time::Duration;

use anyhow::{Result, bail};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::Notify,
    time::{sleep, timeout},
};

use crate::{Hub, Input, Phase};

pub const PORT: u16 = 7777;
pub const MAX_FRAME: usize = 60_000; // same as kMaxFrame in esp-view

pub async fn run(hub: &Hub, host: &str) {
    loop {
        if let Ok(Ok(stream)) = timeout(Duration::from_secs(5), TcpStream::connect((host, PORT))).await {
            println!("[wifi] tilkoblet");
            hub.status.send_modify(|s| s.wifi = true);
            if let Err(e) = session(hub, stream).await {
                println!("[wifi] frakoblet: {e}");
            }
            hub.status.send_modify(|s| s.wifi = false);
        }
        sleep(Duration::from_secs(2)).await;
    }
}

async fn session(hub: &Hub, stream: TcpStream) -> Result<()> {
    stream.set_nodelay(true)?;
    let (rx, tx) = stream.into_split();
    let drawn = Notify::new();
    drawn.notify_one(); // the first frame has nothing to wait for
    tokio::select! { r = read(hub, rx, &drawn) => r, r = write(hub, tx, &drawn) => r }
}

async fn read(hub: &Hub, mut rx: OwnedReadHalf, drawn: &Notify) -> Result<()> {
    let mut m = [0u8; 5];
    loop {
        // The ESP32 sends a heartbeat every second.
        timeout(Duration::from_secs(8), rx.read_exact(&mut m)).await??;
        let phase = match m[0] {
            0 => {
                drawn.notify_one();
                continue;
            }
            1 => Phase::Down,
            2 => Phase::Move,
            3 => Phase::Up,
            4 => continue,
            k => bail!("ukjent melding {k}"),
        };
        let at = |i| u16::from_le_bytes([m[i], m[i + 1]]) as i32;
        hub.input.send(Input::Touch(phase, at(1), at(3)))?;
    }
}

async fn write(hub: &Hub, mut tx: OwnedWriteHalf, drawn: &Notify) -> Result<()> {
    let mut frames = hub.frame.subscribe();
    frames.mark_changed();
    loop {
        // Wait until the ESP32 has drawn, then send the newest frame; older ones are skipped.
        drawn.notified().await;
        hub.status.subscribe().wait_for(|s| !s.usb).await?;
        let frame = loop {
            frames.changed().await?;
            let frame = frames.borrow_and_update().clone();
            if frame.len() > MAX_FRAME {
                println!("[wifi] hopper over bilde på {} byte (for stort)", frame.len());
            } else if !frame.is_empty() {
                break frame;
            }
        };
        tx.write_all(&(frame.len() as u32).to_le_bytes()).await?;
        tx.write_all(&frame).await?;
    }
}
