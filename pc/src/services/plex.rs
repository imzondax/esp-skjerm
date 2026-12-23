//! Who is watching Plex and what is new there, from PlexVault, for plugins/60-plex.
//! The address and PlexVault's "Display API key" are in %APPDATA%\ESP-skjerm\plex.json, where no page can read them: {"url": "http://…:8585", "key": "…"}

use std::{collections::HashMap, fs, time::Duration};

use anyhow::{Result, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use jpeg_encoder::{ColorType, Encoder};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Service;
use crate::config;

/// The largest PlexVault gives.
const POSTER: (u16, u16) = (64, 96);

#[derive(Deserialize)]
struct Settings {
    url: String,
    key: String,
}

/// The posters in use, by their path in Plex.
#[derive(Default)]
pub struct Plex(HashMap<String, String>);

impl Service for Plex {
    fn name(&self) -> &'static str {
        "plex"
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn poll(&mut self) -> Value {
        // Read every time, so a change works at once.
        let text = fs::read_to_string(config::file("plex.json")).unwrap_or_default();
        let Ok(settings) = serde_json::from_str(&text) else { return json!({"error": "setup"}) };
        self.summary(&settings).unwrap_or_else(|_| json!({"error": "offline"}))
    }
}

impl Plex {
    fn summary(&mut self, settings: &Settings) -> Result<Value> {
        let mut data: Value = serde_json::from_slice(&get(settings, "/api/display/summary")?)?;
        let mut used = HashMap::new();
        for list in ["streams", "recent"] {
            for item in data[list].as_array_mut().into_iter().flatten() {
                let path = item["thumb"].as_str().unwrap_or_default().to_owned();
                let (w, h) = POSTER;
                let known = used.get(&path).or_else(|| self.0.get(&path)).cloned();
                let poster = known.or_else(|| {
                    // PlexVault only gives paths that need no escaping.
                    let pixels = (!path.is_empty()).then(|| get(settings, &format!("/api/display/poster?w={w}&h={h}&img={path}")))?;
                    picture(&pixels.ok()?).ok()
                });
                item["thumb"] = json!(&poster);
                used.extend(poster.map(|p| (path, p)));
            }
        }
        self.0 = used;
        Ok(data)
    }
}

fn get(settings: &Settings, path: &str) -> Result<Vec<u8>> {
    let request = ureq::get(format!("{}{path}", settings.url.trim_end_matches('/'))).header("X-API-Key", &settings.key);
    Ok(request.config().timeout_global(Some(Duration::from_secs(5))).build().call()?.body_mut().read_to_vec()?)
}

/// From the display's own format (RGB565, low byte first) to something a page can show.
fn picture(pixels: &[u8]) -> Result<String> {
    let (w, h) = POSTER;
    ensure!(pixels.len() == usize::from(w) * usize::from(h) * 2, "wrong size");
    let rgb: Vec<u8> = pixels.chunks_exact(2).flat_map(|p| rgb(u16::from_le_bytes([p[0], p[1]]))).collect();
    let mut jpeg = Vec::new();
    Encoder::new(&mut jpeg, 95).encode(&rgb, w, h, ColorType::Rgb)?;
    Ok(format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(jpeg)))
}

fn rgb(p: u16) -> [u8; 3] {
    let full = |value: u16, max: u16| (value * 255 / max) as u8;
    [full(p >> 11, 31), full(p >> 5 & 63, 63), full(p & 31, 31)]
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    #[test]
    fn colors_keep_their_place() {
        assert_eq!([0xF800, 0x07E0, 0x001F, 0xFFFF, 0].map(rgb), [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3], [0; 3]]);
    }

    #[test]
    fn posters_are_fetched_once_and_a_missing_one_does_no_harm() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let settings = Settings { url: format!("http://{}/", server.local_addr().unwrap()), key: "k1".into() };
        let asked = thread::spawn(move || {
            let mut asked = vec![];
            // Two summaries, and only one poster: the same path is used three times.
            for _ in 0..3 {
                let mut link = server.accept().unwrap().0;
                let mut text = [0; 2000];
                let n = link.read(&mut text).unwrap();
                let text = String::from_utf8_lossy(&text[..n]).to_lowercase();
                assert!(text.contains("x-api-key: k1"));
                let poster = text.contains("/poster?");
                let body = if poster { vec![0; 64 * 96 * 2] } else { br#"{"streams":[{"thumb":"/library/1"}],"recent":[{"thumb":"/library/1"},{"thumb":""}]}"#.to_vec() };
                write!(link, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
                link.write_all(&body).unwrap();
                asked.push(poster);
            }
            asked
        });
        let mut plex = Plex::default();
        for _ in 0..2 {
            let data = plex.summary(&settings).unwrap();
            assert!(data["streams"][0]["thumb"].as_str().unwrap().starts_with("data:image/jpeg"));
            assert_eq!(data["streams"][0], data["recent"][0]);
            assert!(data["recent"][1]["thumb"].is_null());
        }
        assert_eq!(asked.join().unwrap(), [false, true, false]);
        assert!(plex.summary(&settings).is_err()); // PlexVault is off
    }
}
