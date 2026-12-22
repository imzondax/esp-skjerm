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
    protocol::{self, BAUD, Event, Flow, UsbReader},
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
    let mut reader = UsbReader::default();
    let mut heard = Instant::now();
    let mut pinged: Option<Instant> = None;
    let (mut painter, mut flow) = (Painter::default(), Flow::new());
    let mut version_ok = false;
    let mut brightness = None;
    let mut up = false;
    while !hub.setup.borrow().busy && !reconnect.has_changed()? {
        let count = port.bytes_to_read()? as usize;
        if count > 0 {
            let mut buf = vec![0; count];
            port.read_exact(&mut buf)?;
            reader.push(&buf);
            while let Some(event) = reader.next() {
                heard = Instant::now();
                if !up {
                    up = true;
                    hub.status.send_modify(|s| s.usb = true);
                    hub.log(trf!("USB: koblet til {name}", "USB: connected to {name}"));
                }
                match event {
                    Event::Drawn(number) => {
                        hub.drawn.fetch_add(1, Ordering::Relaxed);
                        flow.drawn(number);
                    }
                    Event::Touch(phase, x, y) => hub.input.send(Input::Touch(phase, x, y))?,
                    // It may have restarted, so it needs everything again.
                    Event::Again => {
                        (painter, flow, brightness, version_ok) = (Painter::default(), Flow::new(), None, true);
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
        if flow.stuck() {
            (painter, flow) = (Painter::default(), Flow::new()); // no answer, so send everything again
            frames.mark_changed();
        }
        if version_ok && flow.room() {
            let newest = if painter.busy() || !frames.has_changed()? { None } else { frames.borrow_and_update().clone() };
            if let Some(patch) = painter.next(newest, true, Instant::now())? {
                port.write_all(&protocol::usb_patch(&patch, flow.send(&patch)))?;
                continue; // there may be room for one more
            }
        }
        sleep(Duration::from_millis(2));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::patch::{Frame, Shot};

    struct Board {
        port: Box<dyn serialport::SerialPort>,
        reader: UsbReader,
        painter: Painter,
        flow: Flow,
        restarts: u32,
    }

    impl Board {
        /// Sends until everything is drawn, and until it is sharp if `sharp`. Returns the time in ms.
        /// `harm` can spoil a message on its way.
        fn show(&mut self, shot: Shot, sharp: bool, mut harm: impl FnMut(&mut Vec<u8>)) -> u128 {
            let start = Instant::now();
            let mut newest = Some(shot.clone());
            loop {
                let mut buf = vec![0; self.port.bytes_to_read().unwrap() as usize];
                self.port.read_exact(&mut buf).unwrap();
                self.reader.push(&buf);
                let mut again = self.flow.stuck();
                while let Some(event) = self.reader.next() {
                    match event {
                        Event::Drawn(number) => self.flow.drawn(number),
                        Event::Again => again = true,
                        Event::WrongVersion => panic!("old firmware"),
                        _ => {}
                    }
                }
                if again {
                    self.restarts += 1;
                    (self.painter, self.flow, newest) = (Painter::default(), Flow::new(), Some(shot.clone()));
                }
                let more = newest.is_some() || self.painter.busy() || sharp && self.painter.unfinished();
                if !more && self.flow.is_empty() {
                    return start.elapsed().as_millis();
                }
                assert!(start.elapsed().as_secs() < 5, "the board does not answer");
                if more && self.flow.room() {
                    let newest = if self.painter.busy() { None } else { newest.take() };
                    if let Some(patch) = self.painter.next(newest, true, Instant::now()).unwrap() {
                        let mut message = protocol::usb_patch(&patch, self.flow.send(&patch));
                        harm(&mut message);
                        self.port.write_all(&message).unwrap();
                        continue;
                    }
                }
                sleep(Duration::from_millis(2));
            }
        }
    }

    fn middle(name: &str, mut ms: Vec<u128>) {
        ms.sort();
        println!("{name}: median {} ms, worst {} ms", ms[ms.len() / 2], ms[ms.len() - 1]);
    }

    /// cargo test --release -- --ignored --nocapture   (needs the board on USB, and the program closed)
    #[test]
    #[ignore]
    fn real_board_is_fast_and_recovers() {
        let port = flash::usb_ports().into_iter().find(|p| p.is_board()).expect("no board");
        let mut port = serialport::new(&port.name, BAUD).timeout(Duration::from_secs(1)).dtr_on_open(false).open().unwrap();
        port.write_all(b"\n").unwrap();
        sleep(Duration::from_millis(300));
        let mut board = Board { port, reader: UsbReader::default(), painter: Painter::default(), flow: Flow::new(), restarts: 0 };
        let page = |name| Frame::new(image::open(format!("../docs/screen-{name}.png")).unwrap().to_rgb8());
        let pages = [page("simrig"), page("sports")];
        let shot = |image: &Frame, turn: u32| Shot { image: image.clone(), turn, dir: 1 };
        let fine = |_: &mut Vec<u8>| {};
        board.show(shot(&pages[0], 0), true, fine);

        board.restarts = 0;
        middle("slide", (1..=100).map(|n| board.show(shot(&pages[n % 2], n as u32), false, fine)).collect());
        middle("slide until sharp", (101..=110).map(|n| board.show(shot(&pages[n % 2], n as u32), true, fine)).collect());

        let mut pressed = (*pages[0]).clone();
        for (x, y) in [(20, 20), (230, 180)] {
            image::imageops::invert(&mut *image::imageops::crop(&mut pressed, x, y, 60, 40));
        }
        let pressed = Arc::new(pressed);
        middle("two buttons", (0..40).map(|n| board.show(shot([&pressed, &pages[0]][n % 2], 110), false, fine)).collect());
        middle("full motion", (0..60).map(|n| board.show(shot(&pages[n % 2], 110), false, fine)).collect());
        println!("lost on the way: {}", board.restarts);
        assert!(board.restarts <= 3);

        let mut count = 0usize;
        let mut spoil = |m: &mut Vec<u8>| {
            count += 1;
            let at = count * 7919 % m.len();
            match count % 9 {
                2 => m[at] ^= 0x10,
                5 => _ = m.drain(at..(at + 80).min(m.len())),
                8 => m.clear(),
                _ => {}
            }
        };
        middle("with spoiled messages", (111..=170).map(|n| board.show(shot(&pages[n % 2], n as u32), true, &mut spoil)).collect());
        println!("started over {} times", board.restarts);
    }
}
