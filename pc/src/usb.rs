//! USB link to the ESP32, preferred over WiFi. The protocol is described in esp-view/src/main.cpp.

use std::{
    io::{Read, Write},
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use serialport::SerialPort;

use crate::{Hub, Input, Phase, device::MAX_FRAME, flash};

pub const BAUD: u32 = 2_000_000; // same as kBaud in esp-view

pub fn run(hub: &Hub) {
    // Ports that never answered: another CH340 device, so leave it alone until it is plugged in again.
    let mut silent: Vec<String> = Vec::new();
    loop {
        if hub.setup.borrow().busy {
            silent.clear(); // it may get our firmware now
        } else {
            let ports = flash::usb_ports();
            silent.retain(|name| ports.iter().any(|p| p.name == *name));
            if let Some(port) = ports.iter().find(|p| p.is_board() && !silent.contains(&p.name)) {
                let _port = hub.serial.lock().unwrap();
                let answered = session(hub, &port.name);
                hub.status.send_modify(|s| s.usb = false);
                if let Ok(false) = answered {
                    silent.push(port.name.clone());
                }
            }
        }
        sleep(Duration::from_secs(1));
    }
}

/// Runs until the setup page needs the port or the ESP32 goes quiet. Returns whether it ever answered.
fn session(hub: &Hub, name: &str) -> Result<bool> {
    // DTR and RTS are wired to reset, so keep both off.
    let mut port = serialport::new(name, BAUD).timeout(Duration::from_secs(1)).dtr_on_open(false).open()?;
    port.write_request_to_send(false)?;

    let mut frames = hub.frame.subscribe();
    let mut pending = Vec::new();
    let mut heard = Instant::now();
    let mut pinged: Option<Instant> = None;
    let mut waiting: Option<Instant> = None; // since when we wait for a frame to be drawn
    let mut resend = true;
    let mut up = false;
    while !hub.setup.borrow().busy {
        let count = port.bytes_to_read()? as usize;
        if count > 0 {
            let mut buf = vec![0; count];
            port.read_exact(&mut buf)?;
            pending.extend(buf);
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let Some((kind, x, y)) = parse(&line) else { continue };
                heard = Instant::now();
                if !up {
                    up = true;
                    hub.status.send_modify(|s| s.usb = true);
                }
                let touch = |phase| hub.input.send(Input::Touch(phase, x, y));
                match kind {
                    0 => waiting = None,
                    1 => touch(Phase::Down)?,
                    2 => touch(Phase::Move)?,
                    3 => touch(Phase::Up)?,
                    5 => (waiting, resend) = (None, true),
                    _ => {}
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
        let ready = waiting.is_none_or(|t| t.elapsed() > Duration::from_secs(1));
        if up && ready && (resend || waiting.is_some() || frames.has_changed()?) {
            let frame = frames.borrow_and_update().clone();
            if !frame.is_empty() && frame.len() <= MAX_FRAME {
                write_frame(&mut *port, &frame)?;
                waiting = Some(Instant::now());
            }
            resend = false;
        }
        sleep(Duration::from_millis(2));
    }
    Ok(up)
}

fn write_frame(port: &mut dyn SerialPort, jpeg: &[u8]) -> Result<()> {
    // The line break ends any half-sent text, so the ESP32 sees 0xA5 at the start of a line.
    let mut msg = vec![b'\n', 0xA5];
    msg.extend((jpeg.len() as u32).to_le_bytes());
    msg.extend(crc32fast::hash(jpeg).to_le_bytes());
    msg.extend(jpeg);
    if port.write(&msg)? != msg.len() {
        bail!("USB-skriving stoppet");
    }
    Ok(())
}

/// "!<kind> <x> <y>"; anything else is log output.
fn parse(line: &[u8]) -> Option<(u8, i32, i32)> {
    let mut parts = std::str::from_utf8(line).ok()?.strip_prefix('!')?.split_whitespace();
    let mut next = || parts.next()?.parse::<u16>().ok();
    let (kind, x, y) = (next()?, next()?, next()?);
    Some((kind.try_into().ok()?, x.into(), y.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_messages_are_parsed() {
        assert_eq!(parse(b"!1 319 12\n"), Some((1, 319, 12)));
        assert_eq!(parse(b"[wifi] up, 192.168.1.5:7777\n"), None);
        assert_eq!(parse(b"!1 3\n"), None);
        assert_eq!(parse(b"\xff\xfe!1 2 3\n"), None);
    }

    /// cargo test -- --ignored --nocapture   (needs the board on USB, and the program closed)
    #[test]
    #[ignore]
    fn real_board_draws_frames() {
        let port = flash::usb_ports().into_iter().find(|p| p.is_board()).expect("no board");
        let mut port = serialport::new(&port.name, BAUD).timeout(Duration::from_secs(1)).dtr_on_open(false).open().unwrap();
        let jpeg = include_bytes!("../../esp-view/src/splash.jpg");
        let (mut log, start, mut drawn, mut bad) = (String::new(), Instant::now(), 0, 0);
        port.write_all(b"\n").unwrap();
        sleep(Duration::from_millis(300));
        for _ in 0..100 {
            write_frame(&mut *port, jpeg).unwrap();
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
        println!("{} bytes: {drawn} drawn, {bad} bad, {:.1} fps", jpeg.len(), 100.0 / start.elapsed().as_secs_f32());
        assert!(drawn >= 98);
    }
}
