//! Writes the bundled firmware (../esp-view) to an ESP32 over USB and gives it the WiFi login.

use std::{
    borrow::Cow,
    io::{ErrorKind, Read, Write},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use espflash::{
    connection::{Connection, ResetAfterOperation, ResetBeforeOperation},
    flasher::Flasher,
    image_format::Segment,
    target::{Chip, ProgressCallbacks},
};
use serialport::{SerialPortType, UsbPortInfo};

use crate::{Hub, protocol::BAUD, lang::{tr, trf}};

/// The gap at 0x9000 is NVS (saved settings), which must survive an update.
const IMAGES: [(u32, &[u8]); 4] = [
    (0x1000, include_bytes!("../firmware/bootloader.bin")),
    (0x8000, include_bytes!("../firmware/partitions.bin")),
    (0xe000, include_bytes!("../firmware/boot_app0.bin")),
    (0x10000, include_bytes!("../firmware/firmware.bin")),
];

#[derive(Clone, Default)]
pub struct Progress {
    pub text: String,
    pub part: Option<f32>,
    pub busy: bool,
}

#[derive(Clone)]
pub struct UsbPort {
    pub label: String,
    pub name: String,
    info: UsbPortInfo,
}

impl UsbPort {
    /// The board has a CH340 USB chip.
    pub fn is_board(&self) -> bool {
        self.info.vid == 0x1a86
    }
}

pub fn usb_ports() -> Vec<UsbPort> {
    let ports = serialport::available_ports().unwrap_or_default().into_iter();
    ports
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(info) => {
                let product = info.product.clone().unwrap_or_default();
                // Windows already puts "(COM10)" in the product name.
                let label = if product.contains(&p.port_name) { product } else { format!("{} {product}", p.port_name) };
                Some(UsbPort { label, name: p.port_name, info })
            }
            _ => None,
        })
        .collect()
}

/// The line the firmware expects, or what is wrong with the input.
pub fn wifi_line(ssid: &str, password: &str) -> Result<String, &'static str> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err(tr("WiFi-navnet må ha 1-32 tegn.", "The WiFi name must have 1-32 characters."));
    }
    if !password.is_empty() && !(8..=63).contains(&password.len()) {
        return Err(tr("WiFi-passordet må ha 8-63 tegn (tomt for åpent nett).", "The WiFi password must have 8-63 characters (empty for an open network)."));
    }
    if ssid.chars().chain(password.chars()).any(char::is_control) {
        return Err(tr("WiFi-navn og passord kan ikke ha tabulator eller linjeskift.", "The WiFi name and password cannot have tabs or line breaks."));
    }
    Ok(format!("WIFI\t{ssid}\t{password}\n"))
}

pub fn start(hub: &'static Hub, port: UsbPort, write_firmware: bool, wifi: Option<String>) {
    let show = |text: String, part, busy| {
        hub.setup.send_replace(Progress { text, part, busy });
    };
    show(trf!("Kobler til {} …", "Connecting to {} …", port.name), None, true);
    thread::spawn(move || {
        let _port = hub.serial.lock().unwrap(); // the USB link lets go when it sees `busy`
        let run = || -> Result<String> {
            if write_firmware {
                write(hub, &port)?;
            }
            match &wifi {
                Some(line) => {
                    show(tr("Lagrer WiFi på ESP-en …", "Saving WiFi on the ESP32 …").into(), None, true);
                    let address = send_wifi(&port, line)?;
                    Ok(trf!("Ferdig! ESP-en er på WiFi ({address}).", "Done! The ESP32 is on WiFi ({address})."))
                }
                None => Ok(tr("Ferdig! Firmwaren er skrevet.", "Done! The firmware is written.").into()),
            }
        };
        let text = run().unwrap_or_else(|e| trf!("Feil: {e:#}", "Error: {e:#}"));
        show(text, None, false);
    });
}

fn write(hub: &'static Hub, port: &UsbPort) -> Result<()> {
    let serial = serialport::new(&port.name, 115_200)
        .timeout(Duration::from_secs(3))
        .open_native()
        .with_context(|| trf!("får ikke åpnet {}. Er den i bruk av et annet program?", "cannot open {}. Is another program using it?", port.name))?;
    let connection = Connection::new(
        serial,
        port.info.clone(),
        ResetAfterOperation::HardReset,
        ResetBeforeOperation::DefaultReset,
        115_200,
    );
    // Verifies what it wrote, and skips parts that are already identical.
    let mut flasher = Flasher::connect(connection, true, true, true, Some(Chip::Esp32), Some(460_800))
        .map_err(|e| anyhow!(trf!("fant ingen ESP32 på {}: {e}", "found no ESP32 on {}: {e}", port.name)))?;
    let segments = IMAGES.map(|(addr, data)| Segment { addr, data: Cow::Borrowed(data) });
    let mut bar = Bar { hub, total: 1 };
    flasher.write_bins_to_flash(&segments, &mut bar).map_err(|e| anyhow!(trf!("skrivingen feilet: {e}", "writing failed: {e}")))?;
    flasher.connection().reset().map_err(|e| anyhow!(trf!("fikk ikke startet ESP-en på nytt: {e}", "could not restart the ESP32: {e}")))
}

struct Bar {
    hub: &'static Hub,
    total: usize,
}

impl ProgressCallbacks for Bar {
    fn init(&mut self, _: u32, total: usize) {
        self.total = total.max(1);
    }
    fn update(&mut self, current: usize) {
        let part = Some(current as f32 / self.total as f32);
        let text = tr("Skriver firmware. Ikke trekk ut kabelen …", "Writing firmware. Do not unplug the cable …").into();
        self.hub.setup.send_replace(Progress { text, part, busy: true });
    }
    fn verifying(&mut self) {}
    fn finish(&mut self, _: bool) {}
}

/// Returns the address the ESP32 got.
fn send_wifi(port: &UsbPort, line: &str) -> Result<String> {
    // DTR and RTS are wired to reset, so keep both off.
    let mut serial = serialport::new(&port.name, BAUD)
        .timeout(Duration::from_secs(1))
        .dtr_on_open(false)
        .open()
        .with_context(|| trf!("får ikke åpnet {}", "cannot open {}", port.name))?;
    serial.write_request_to_send(false)?;

    let mut log = String::new();
    let mut read = |serial: &mut Box<dyn serialport::SerialPort>| -> Result<String> {
        let mut buf = [0; 256];
        match serial.read(&mut buf) {
            Ok(n) => log.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(e) if e.kind() == ErrorKind::TimedOut => {}
            Err(e) => return Err(e.into()),
        }
        Ok(log.clone())
    };

    let start = Instant::now();
    let mut last_sent = None;
    let saved_at = loop {
        // It may still be booting, so repeat until it answers.
        if last_sent.is_none_or(|t: Instant| t.elapsed() > Duration::from_secs(2)) {
            serial.write_all(line.as_bytes())?;
            last_sent = Some(Instant::now());
        }
        let log = read(&mut serial)?;
        if log.contains("[setup] failed") {
            bail!(tr("ESP-en fikk ikke lagret WiFi", "The ESP32 could not save the WiFi login"));
        }
        if let Some(i) = log.find("[setup] saved") {
            break i;
        }
        if start.elapsed() > Duration::from_secs(15) {
            bail!(tr("ESP-en svarer ikke. Skriv firmware først.", "The ESP32 does not answer. Write the firmware first."));
        }
    };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        if let Some(address) = address(&read(&mut serial)?[saved_at..]) {
            return Ok(address);
        }
    }
    bail!(tr("WiFi er lagret, men ESP-en får ikke koblet til. Sjekk navn og passord, og at nettet er 2,4 GHz.", "WiFi is saved, but the ESP32 cannot connect. Check the name and password, and that the network is 2.4 GHz."))
}

/// Finds the IP in "[wifi] up, 192.168.1.5:7777".
fn address(log: &str) -> Option<String> {
    let (ip, _) = log.split_once("[wifi] up, ")?.1.split_once(':')?;
    Some(ip.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_input_is_checked() {
        assert_eq!(wifi_line("Hjemme nett", "hemmelig1").unwrap(), "WIFI\tHjemme nett\themmelig1\n");
        assert!(wifi_line("åpent", "").is_ok());
        assert!(wifi_line("", "hemmelig1").is_err());
        assert!(wifi_line("nett", "kort").is_err());
        assert!(wifi_line("a\tb", "hemmelig1").is_err());
        assert!(wifi_line(&"x".repeat(33), "hemmelig1").is_err());
    }

    #[test]
    fn address_waits_for_the_whole_line() {
        assert_eq!(address("[wifi] up, 192.168.1.5:7777\n").as_deref(), Some("192.168.1.5"));
        assert_eq!(address("[wifi] up, 192.168"), None);
    }

    #[test]
    fn images_do_not_touch_saved_settings_or_each_other() {
        assert!(IMAGES.iter().all(|(a, d)| a + d.len() as u32 <= 0x9000 || *a >= 0xe000));
        assert!(IMAGES.windows(2).all(|w| w[0].0 + w[0].1.len() as u32 <= w[1].0));
        assert!(IMAGES[0].1[0] == 0xe9 && IMAGES[3].1[0] == 0xe9);
    }
}
