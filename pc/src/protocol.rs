//! What travels between the PC and the ESP32. The other end is esp-view/src/main.cpp.
//!
//! PC -> ESP        USB (2 Mbaud)                                        WiFi (TCP 7777)
//!   picture        "\n" 0xA5, header, u32 CRC, JPEG                     header, JPEG
//!   brightness     "BRIGHT\t<0-255>\n"                                  u32 0xFF0000nn
//!   WiFi login     "WIFI\t<name>\t<password>\n"                         -
//!   sign of life   "\n" every second                                    -
//! ESP -> PC        "!<kind> <x> <y>\n", other lines are log output      u8 kind, u16 x, u16 y
//!   kinds: 0 drawn, 1 down, 2 move, 3 up, 4 alive, 5 send the whole frame again. 4 and 5 have x = VERSION.
//!
//! header: u32 JPEG length, u16 x, u16 y, u16 scroll (the column shown at the left edge afterwards, normally 0)
//!
//! Numbers are little-endian. The ESP32 reports raw coordinates; the PC knows which button is there,
//! so new pages and buttons never need new firmware.

use crate::{Phase, patch::Patch};

/// Same as kVersion in esp-view. Raise both when a message changes.
pub const VERSION: u16 = 3;

pub const BAUD: u32 = 2_000_000; // same as kBaud in esp-view
pub const PORT: u16 = 7777;
pub const MAX_FRAME: usize = 60_000; // same as kMaxFrame in esp-view

#[derive(Debug, PartialEq)]
pub enum Event {
    Drawn,
    Touch(Phase, i32, i32),
    Alive,
    Again,
    /// It speaks another version of this protocol.
    WrongVersion,
}

fn event(kind: u16, x: u16, y: u16) -> Option<Event> {
    let touch = |phase| Event::Touch(phase, x.into(), y.into());
    Some(match kind {
        0 => Event::Drawn,
        1 => touch(Phase::Down),
        2 => touch(Phase::Move),
        3 => touch(Phase::Up),
        4 | 5 if x != VERSION => Event::WrongVersion,
        4 => Event::Alive,
        5 => Event::Again,
        _ => return None,
    })
}

pub fn parse_wifi(m: [u8; 5]) -> Option<Event> {
    event(m[0].into(), u16::from_le_bytes([m[1], m[2]]), u16::from_le_bytes([m[3], m[4]]))
}

pub fn parse_usb(line: &[u8]) -> Option<Event> {
    let mut parts = std::str::from_utf8(line).ok()?.strip_prefix('!')?.split_whitespace();
    let mut next = || parts.next()?.parse::<u16>().ok();
    event(next()?, next()?, next()?)
}

fn head(p: &Patch) -> Vec<u8> {
    let mut head = (p.jpeg.len() as u32).to_le_bytes().to_vec();
    head.extend(p.x.to_le_bytes());
    head.extend(p.y.to_le_bytes());
    head.extend(p.scroll.to_le_bytes());
    head
}

pub fn wifi_patch(p: &Patch) -> Vec<u8> {
    [head(p), p.jpeg.clone()].concat()
}

pub fn usb_patch(p: &Patch) -> Vec<u8> {
    // The line break ends any half-sent text, so the ESP32 sees 0xA5 at the start of a line.
    let mut msg = vec![b'\n', 0xA5];
    msg.extend(head(p));
    msg.extend(crc32fast::hash(&p.jpeg).to_le_bytes());
    msg.extend(&p.jpeg);
    msg
}

pub fn usb_brightness(percent: u8) -> String {
    format!("BRIGHT\t{}\n", duty(percent))
}

pub fn wifi_brightness(percent: u8) -> [u8; 4] {
    (0xFF00_0000 | u32::from(duty(percent))).to_le_bytes()
}

fn duty(percent: u8) -> u8 {
    (u16::from(percent.min(100)) * 255 / 100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_messages_are_parsed() {
        assert_eq!(parse_usb(b"!1 319 12\n"), Some(Event::Touch(Phase::Down, 319, 12)));
        assert_eq!(parse_usb(b"!0 0 0\n"), Some(Event::Drawn));
        assert_eq!(parse_usb(b"[wifi] up, 192.168.1.5:7777\n"), None);
        assert_eq!(parse_usb(b"!4 3 0\n"), Some(Event::Alive));
        assert_eq!(parse_usb(b"!4 0 0\n"), Some(Event::WrongVersion));
        assert_eq!(parse_usb(b"!1 3\n"), None);
        assert_eq!(parse_usb(b"!9 0 0\n"), None);
        assert_eq!(parse_usb(b"\xff\xfe!1 2 3\n"), None);
        assert_eq!(parse_wifi([3, 0x3f, 1, 12, 0]), Some(Event::Touch(Phase::Up, 319, 12)));
    }

    #[test]
    fn brightness_is_never_mistaken_for_a_frame() {
        assert_eq!(usb_brightness(100), "BRIGHT\t255\n");
        assert!(u32::from_le_bytes(wifi_brightness(0)) as usize > MAX_FRAME);
        assert_eq!(wifi_brightness(100)[0], 255);
    }
}
