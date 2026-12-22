//! What travels between the PC and the ESP32. The other end is esp-view/src/main.cpp.
//!
//! PC -> ESP        USB (2 Mbaud)                                        WiFi (TCP 7777)
//!   picture        "\n" 0xA5, header, u32 CRC, JPEG                     header, JPEG
//!   brightness     "BRIGHT\t<0-255>\n"                                  u32 0xFF0000nn
//!   WiFi login     "WIFI\t<name>\t<password>\n"                         -
//!   sign of life   "\n" every second                                    -
//! ESP -> PC        "!<kind> <x> <y> <sum>\n" twice, or log output         u8 kind, u16 x, u16 y
//!   kinds: 0 drawn (x = number), 1 down, 2 move, 3 up, 4 alive, 5 send the whole frame again. 4 and 5 have x = VERSION.
//!
//! header: u32 JPEG length, u16 x, u16 y, u16 scroll (the column shown at the left edge afterwards, normally 0),
//!         u16 number (one more for every picture; 0 = a new start with a full picture). The CRC covers header and JPEG.
//! JPEG:   without TABLES, which the ESP32 has stored.
//!
//! Numbers are little-endian. The ESP32 reports raw coordinates; the PC knows which button is there,
//! so new pages and buttons never need new firmware.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{Phase, patch::Patch};

/// Same as kVersion in esp-view. Raise both when a message changes.
pub const VERSION: u16 = 4;

pub const BAUD: u32 = 2_000_000; // same as kBaud in esp-view
pub const PORT: u16 = 7777;
pub const MAX_FRAME: usize = 60_000; // same as kMaxFrame in esp-view

/// The start of every JPEG file and the Huffman tables, which never change.
pub const TABLES: &[u8] = include_bytes!("../../esp-view/src/tables.bin");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The picture with this number.
    Drawn(u16),
    Touch(Phase, i32, i32),
    Alive,
    Again,
    /// It speaks another version of this protocol.
    WrongVersion,
}

fn event(kind: u16, x: u16, y: u16) -> Option<Event> {
    let touch = |phase| Event::Touch(phase, x.into(), y.into());
    Some(match kind {
        0 => Event::Drawn(x),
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

fn parse_usb(line: &[u8]) -> Option<Event> {
    let line = std::str::from_utf8(line).ok()?.strip_prefix('!')?;
    let numbers: Vec<u32> = line.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
    match numbers[..] {
        [kind, x, y, sum] if u64::from(kind) + u64::from(x) + u64::from(y) == u64::from(sum) => {
            event(kind.try_into().ok()?, x.try_into().ok()?, y.try_into().ok()?)
        }
        [4 | 5, 0..4, 0] => Some(Event::WrongVersion), // before version 4 there was no sum
        _ => None,
    }
}

/// Finds the messages in what comes over USB.
#[derive(Default)]
pub struct UsbReader {
    text: Vec<u8>,
    last: Option<Event>,
}

impl UsbReader {
    pub fn push(&mut self, bytes: &[u8]) {
        self.text.extend(bytes);
    }

    /// Every message comes twice, because the cable loses characters; the second one is skipped.
    pub fn next(&mut self) -> Option<Event> {
        while let Some(end) = self.text.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.text.drain(..=end).collect();
            let Some(event) = parse_usb(&line) else { continue };
            if self.last.replace(event) != Some(event) || event == Event::Alive {
                return Some(event);
            }
        }
        None
    }
}

/// The pictures on their way to the ESP32. The next one is sent before the last is drawn, so the cable never waits.
pub struct Flow {
    flying: VecDeque<(u16, usize, Instant)>,
    next: u16,
    /// The last time something was drawn, or sent with nothing else on the way.
    moved: Instant,
    /// How long the last picture took from being sent to being drawn.
    took: Duration,
}

impl Flow {
    pub fn new() -> Self {
        Self { flying: VecDeque::new(), next: 0, moved: Instant::now(), took: Duration::ZERO }
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.flying.is_empty()
    }

    fn bytes(&self) -> usize {
        self.flying.iter().map(|f| f.1).sum()
    }

    /// Few enough on the way that they fit in the ESP32's buffer (32 KB), and a tap is not stuck behind old pictures.
    pub fn room(&self) -> bool {
        self.flying.is_empty() || self.fast() && self.flying.len() < 4 && self.bytes() < 12_000
    }

    /// False on a poor WiFi link: then only one picture at a time, so it is always the newest.
    pub fn fast(&self) -> bool {
        const FAST: Duration = Duration::from_millis(300);
        self.took < FAST && self.flying.front().is_none_or(|f| f.2.elapsed() < FAST)
    }

    /// Returns the number of the new picture.
    pub fn send(&mut self, p: &Patch) -> u16 {
        let (number, now) = (self.next, Instant::now());
        self.next = number.checked_add(1).unwrap_or(1);
        if self.flying.is_empty() {
            self.moved = now;
        }
        self.flying.push_back((number, p.jpeg.len(), now));
        number
    }

    pub fn drawn(&mut self, number: u16) {
        if let Some(at) = self.flying.iter().position(|f| f.0 == number) {
            self.took = self.flying[at].2.elapsed();
            self.flying.drain(..=at);
            self.moved = Instant::now();
        }
    }

    /// No answer in the time the cable needs. (Only for USB: TCP sends again by itself.)
    pub fn stuck(&self) -> bool {
        !self.flying.is_empty() && self.moved.elapsed() > Duration::from_millis(300 + self.bytes() as u64 / 100)
    }
}

fn head(p: &Patch, number: u16) -> Vec<u8> {
    let mut head = (p.jpeg.len() as u32).to_le_bytes().to_vec();
    head.extend(p.x.to_le_bytes());
    head.extend(p.y.to_le_bytes());
    head.extend(p.scroll.to_le_bytes());
    head.extend(number.to_le_bytes());
    head
}

pub fn wifi_patch(p: &Patch, number: u16) -> Vec<u8> {
    [head(p, number), p.jpeg.clone()].concat()
}

pub fn usb_patch(p: &Patch, number: u16) -> Vec<u8> {
    let head = head(p, number);
    let mut crc = crc32fast::Hasher::new();
    crc.update(&head);
    crc.update(&p.jpeg);
    // The line break ends any half-sent text, so the ESP32 sees 0xA5 at the start of a line.
    let mut msg = vec![b'\n', 0xA5];
    msg.extend(head);
    msg.extend(crc.finalize().to_le_bytes());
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
        assert_eq!(parse_usb(b"!1 319 12 332\n"), Some(Event::Touch(Phase::Down, 319, 12)));
        assert_eq!(parse_usb(b"!0 7 0 7\n"), Some(Event::Drawn(7)));
        assert_eq!(parse_usb(b"[wifi] up, 192.168.1.5:7777\n"), None);
        assert_eq!(parse_usb(b"!4 4 0 8\n"), Some(Event::Alive));
        assert_eq!(parse_usb(b"!4 3 0\n"), Some(Event::WrongVersion));
        assert_eq!(parse_usb(b"!1 3\n"), None);
        assert_eq!(parse_usb(b"!9 0 0 9\n"), None);
        assert_eq!(parse_usb(b"\xff\xfe!1 2 3 6\n"), None);
        assert_eq!(parse_wifi([3, 0x3f, 1, 12, 0]), Some(Event::Touch(Phase::Up, 319, 12)));
    }

    #[test]
    fn a_lost_character_never_moves_a_tap() {
        let line = b"\n!1 230 118 349\n";
        let down = Event::Touch(Phase::Down, 230, 118);
        for lost in 0..line.len() {
            let mut damaged = line.to_vec();
            damaged.remove(lost);
            for both in [[&damaged[..], line].concat(), [line, &damaged[..]].concat()] {
                let mut reader = UsbReader::default();
                reader.push(&both);
                reader.push(b"\n!3 230 118 351\n\n!3 230 118 351\n");
                let got: Vec<Event> = std::iter::from_fn(|| reader.next()).collect();
                assert_eq!(got, [down, Event::Touch(Phase::Up, 230, 118)], "lost {lost}");
            }
        }
    }

    #[test]
    fn a_few_pictures_are_on_the_way_at_once() {
        let patch = |size| Patch { x: 0, y: 0, scroll: 0, jpeg: vec![0; size] };
        let mut flow = Flow::new();
        assert!((0..4).all(|n| flow.room() && flow.send(&patch(100)) == n));
        assert!(!flow.room());
        flow.drawn(9); // from before a new start
        assert!(!flow.room());
        flow.drawn(1); // the answer to number 0 was lost
        assert_eq!(flow.flying.len(), 2);
        flow.send(&patch(20_000));
        assert!(!flow.room() && !flow.stuck());

        flow.moved -= Duration::from_secs(1);
        assert!(flow.stuck());
        flow.flying[0].2 -= Duration::from_secs(1); // a poor link
        flow.drawn(4);
        assert!(flow.room() && !flow.stuck());
        flow.took = Duration::from_secs(1);
        flow.next = u16::MAX;
        assert_eq!((flow.send(&patch(1)), flow.next), (u16::MAX, 1));
        assert!(!flow.room());
    }

    #[test]
    fn brightness_is_never_mistaken_for_a_frame() {
        assert_eq!(usb_brightness(100), "BRIGHT\t255\n");
        assert!(u32::from_le_bytes(wifi_brightness(0)) as usize > MAX_FRAME);
        assert_eq!(wifi_brightness(100)[0], 255);
    }
}
