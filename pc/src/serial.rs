//! USB link to the ESP32, preferred over WiFi. Runs on its own thread, so a slow port never freezes the window.

use std::{
    io::{Read, Write},
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::Result;

use crate::{
    Hub, Input, flash,
    patch::Painter,
    protocol::{self, BAUD, Event, MAX_FRAME},
    lang::trf,
};

pub fn run(hub: &Hub) {
    // Ports that never answered: another CH340 device, so leave it alone until it is plugged in again.
    let mut silent: Vec<String> = Vec::new();
    let mut told = String::new(); // the last error in the log, so it is not repeated every second
    let mut reconnect = hub.reconnect.subscribe();
    loop {
        if hub.setup.borrow().busy || reconnect.has_changed().unwrap_or(false) {
            reconnect.mark_unchanged();
            told.clear();
            silent.clear(); // it may get our firmware now, or the user asked for a new try
        }
        if !hub.setup.borrow().busy {
            let chosen = hub.config.borrow().port.clone();
            let ports = flash::usb_ports();
            silent.retain(|name| ports.iter().any(|p| p.name == *name));
            let wanted = |p: &&flash::UsbPort| chosen.as_ref().map_or(p.is_board(), |name| p.name == *name);
            if let Some(port) = ports.iter().filter(wanted).find(|p| !silent.contains(&p.name)) {
                let _port = hub.serial.lock().unwrap();
                let answered = session(hub, &port.name);
                let was_up = hub.status.borrow().usb;
                hub.status.send_modify(|s| s.usb = false);
                match answered {
                    Ok(false) => silent.push(port.name.clone()),
                    _ if was_up => {
                        told.clear();
                        hub.log(trf!("USB: frakoblet {}", "USB: disconnected {}", port.name));
                    }
                    Err(e) => {
                        let text = trf!("USB: kan ikke bruke {}. Er den åpen i et annet program? ({e})", "USB: cannot use {}. Is it open in another program? ({e})", port.name);
                        if text != told {
                            hub.log(text.clone());
                            told = text;
                        }
                    }
                    _ => {}
                }
            }
        }
        sleep(Duration::from_secs(1));
    }
}

/// Changes the status only when needed, so the heartbeat doesn't redraw the window.
pub fn set_old_firmware(hub: &Hub, old: bool) {
    hub.status.send_if_modified(|s| std::mem::replace(&mut s.old_firmware, old) != old);
}

/// Runs until someone else needs the port or the ESP32 goes quiet. False = it never answered.
fn session(hub: &Hub, name: &str) -> Result<bool> {
    // DTR and RTS are wired to reset, so keep both off.
    let mut port = serialport::new(name, BAUD).timeout(Duration::from_secs(1)).dtr_on_open(false).open()?;
    port.write_request_to_send(false)?;

    let reconnect = hub.reconnect.subscribe();
    let mut frames = hub.frame.subscribe();
    let mut pending = Vec::new();
    let mut heard = Instant::now();
    let mut pinged: Option<Instant> = None;
    let mut waiting: Option<Instant> = None; // since when we wait for a frame to be drawn
    let mut painter = Painter::default();
    let mut version_ok = false;
    let mut brightness = None;
    let mut up = false;
    while !hub.setup.borrow().busy && !reconnect.has_changed()? {
        let count = port.bytes_to_read()? as usize;
        if count > 0 {
            let mut buf = vec![0; count];
            port.read_exact(&mut buf)?;
            pending.extend(buf);
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let Some(event) = protocol::parse_usb(&line) else { continue };
                heard = Instant::now();
                if !up {
                    up = true;
                    hub.status.send_modify(|s| s.usb = true);
                    hub.log(trf!("USB: koblet til {name}", "USB: connected to {name}"));
                }
                match event {
                    Event::Drawn => {
                        hub.drawn.fetch_add(1, Ordering::Relaxed);
                        waiting = None;
                    }
                    Event::Touch(phase, x, y) => hub.input.send(Input::Touch(phase, x, y))?,
                    // It may have restarted, so it needs everything again.
                    Event::Again => {
                        (waiting, painter, brightness, version_ok) = (None, Painter::default(), None, true);
                        frames.mark_changed();
                    }
                    Event::Alive => version_ok = true,
                    Event::WrongVersion => version_ok = false,
                }
            }
        }
        if heard.elapsed() > Duration::from_secs(5) {
            return Ok(up);
        }
        if pinged.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            port.write_all(b"\n")?;
            pinged = Some(Instant::now());
        }
        let wanted = hub.config.borrow().brightness;
        if up && brightness != Some(wanted) {
            port.write_all(protocol::usb_brightness(wanted).as_bytes())?;
            brightness = Some(wanted);
        }
        if up {
            set_old_firmware(hub, !version_ok);
        }
        if waiting.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
            (waiting, painter) = (None, Painter::default()); // no answer, so send everything again
            frames.mark_changed();
        }
        if version_ok && waiting.is_none() && (painter.busy() || frames.has_changed()?) {
            let newest = if painter.busy() { None } else { frames.borrow_and_update().clone() };
            if let Some(patch) = painter.next(newest)?
                && patch.jpeg.len() <= MAX_FRAME
            {
                port.write_all(&protocol::usb_patch(&patch))?;
                waiting = Some(Instant::now());
            }
        }
        sleep(Duration::from_millis(2));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// cargo test -- --ignored --nocapture   (needs the board on USB, and the program closed)
    #[test]
    #[ignore]
    fn real_board_draws_frames() {
        let port = flash::usb_ports().into_iter().find(|p| p.is_board()).expect("no board");
        let mut port = serialport::new(&port.name, BAUD).timeout(Duration::from_secs(1)).dtr_on_open(false).open().unwrap();
        let patch = crate::patch::Patch { x: 0, y: 0, scroll: 0, jpeg: include_bytes!("../../esp-view/src/splash.jpg").to_vec() };
        let (mut log, start, mut drawn, mut bad) = (String::new(), Instant::now(), 0, 0);
        port.write_all(b"\n").unwrap();
        sleep(Duration::from_millis(300));
        for _ in 0..100 {
            port.write_all(&protocol::usb_patch(&patch)).unwrap();
            let sent = Instant::now();
            while !log.contains("!0 ") && !log.contains("!5 ") && sent.elapsed() < Duration::from_secs(1) {
                let mut buf = vec![0; port.bytes_to_read().unwrap() as usize];
                port.read_exact(&mut buf).unwrap();
                log.push_str(&String::from_utf8_lossy(&buf));
                sleep(Duration::from_millis(1));
            }
            if log.contains("!0 ") { drawn += 1 } else { bad += 1 }
            log.clear();
        }
        println!("{} bytes: {drawn} drawn, {bad} bad, {:.1} fps", patch.jpeg.len(), 100.0 / start.elapsed().as_secs_f32());
        assert!(drawn >= 98);
    }
}
