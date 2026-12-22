//! Checks whether the apps listed in plugins/50-apper/apps.json answer.

use std::{
    fs,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    thread,
    time::Duration,
};

use serde::Deserialize;
use serde_json::{Value, json};

use super::Service;
use crate::pages;

const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Deserialize)]
struct App {
    name: String,
    url: String,
    logo: String,
}

pub struct Apps;

impl Service for Apps {
    fn name(&self) -> &'static str {
        "apps"
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn poll(&mut self) -> Value {
        // Read every time, so a change in the list works at once.
        let text = fs::read_to_string(pages::dir().join("50-apper").join("apps.json")).unwrap_or_default();
        let apps: Vec<App> = serde_json::from_str(&text).unwrap_or_default();
        thread::scope(|s| {
            let checks: Vec<_> = apps.iter().map(|app| s.spawn(|| answers(&app.url).is_some())).collect();
            let results = apps.iter().zip(checks);
            results.map(|(a, c)| json!({"name": a.name, "logo": a.logo, "online": c.join().unwrap_or(false)})).collect()
        })
    }
}

/// Any HTTP answer counts, also "log in first".
/// shortcut: for https only the port is tried, so a hung app looks fine; add a TLS client if that matters.
fn answers(url: &str) -> Option<()> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split('/').next()?;
    let tls = scheme == "https";
    let target = if host.contains(':') { host.to_owned() } else { format!("{host}:{}", if tls { 443 } else { 80 }) };
    let mut link = TcpStream::connect_timeout(&target.to_socket_addrs().ok()?.next()?, TIMEOUT).ok()?;
    if tls {
        return Some(());
    }
    link.set_read_timeout(Some(TIMEOUT)).ok()?;
    // In one piece: write! sends every part on its own, and a server may answer and hang up after the first.
    link.write_all(format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut start = [0; 5];
    link.read_exact(&mut start).ok()?;
    (&start == b"HTTP/").then_some(())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn tells_running_stopped_and_hung_apps_apart() {
        let open = || {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            (listener, address)
        };
        let (running, at) = open();
        thread::spawn(move || {
            let mut link = running.accept().unwrap().0;
            let _ = link.read(&mut [0; 500]);
            link.write_all(b"HTTP/1.1 401 Unauthorized\r\n\r\n").unwrap();
        });
        assert!(answers(&format!("http://{at}/")).is_some());

        let (hung, at) = open();
        assert!(answers(&format!("http://{at}/")).is_none());
        assert!(answers(&format!("https://{at}/")).is_some());
        drop(hung);
        assert!(answers(&format!("https://{at}")).is_none());
        assert!(answers("tull").is_none());
    }
}
