//! Everything the user can change, saved as JSON in %APPDATA%\ESP-skjerm\config.json.

use std::{collections::BTreeMap, fs, path::PathBuf, thread, time::Duration};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::{
    Hub,
    actions::Binding,
    holidays,
    lang::{Language, trf},
    services::weather::City,
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// In display order. Pages whose folder is missing stay here, so their settings are not lost.
    pub pages: Vec<PageConfig>,
    pub playing: bool,
    /// None = find the board by its USB chip.
    pub port: Option<String>,
    pub host: String,
    pub brightness: u8,
    /// Minutes between each time the sports events are fetched.
    pub sports_minutes: u32,
    pub language: Language,
    /// What the clock page counts down to: the id of a holiday, or one of the two words in `holidays`.
    pub countdown: String,
    /// For the weather page.
    pub city: City,
}

impl Default for Config {
    fn default() -> Self {
        Self { pages: Vec::new(), playing: true, port: None, host: "esp-skjerm.local".into(), brightness: 50, sports_minutes: 45, language: Language::default(), countdown: holidays::NEXT.into(), city: City::default() }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageConfig {
    pub id: String,
    /// Part of the carousel and of swiping.
    pub enabled: bool,
    pub seconds: u32,
    /// Button id -> what it does.
    pub bindings: BTreeMap<String, Binding>,
}

impl Default for PageConfig {
    fn default() -> Self {
        Self { id: String::new(), enabled: true, seconds: 15, bindings: BTreeMap::new() }
    }
}

/// A file in our folder for this user.
pub fn file(name: &str) -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("ESP-skjerm").join(name)
}

fn parse(text: &str) -> Result<Config> {
    let mut config: Config = serde_json::from_str(text)?;
    config.brightness = config.brightness.clamp(5, 100);
    config.sports_minutes = config.sports_minutes.clamp(30, 1440); // the sources are free, so go easy on them
    config.pages.iter_mut().for_each(|p| p.seconds = p.seconds.clamp(3, 3600));
    Ok(config)
}

pub fn load() -> Config {
    let path = file("config.json");
    let Ok(text) = fs::read_to_string(&path) else { return Config::default() };
    parse(&text).unwrap_or_else(|e| {
        eprintln!("[config] {e}");
        let _ = fs::rename(&path, path.with_extension("json.bak")); // keep it, so nothing is lost on the next save
        Config::default()
    })
}

pub fn save(config: &Config) -> Result<()> {
    let path = file("config.json");
    fs::create_dir_all(path.parent().unwrap())?;
    // Write and swap, so a crash can't leave half a file.
    let new = path.with_extension("json.new");
    fs::write(&new, serde_json::to_string_pretty(config)?)?;
    Ok(fs::rename(new, path)?)
}

/// Saves at most twice a second, so dragging a slider doesn't hammer the disk.
pub fn autosave(hub: &'static Hub) {
    let mut saved = hub.config.borrow().clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_millis(500));
            let now = hub.config.borrow().clone();
            if now != saved {
                if let Err(e) = save(&now) {
                    hub.log(trf!("Fikk ikke lagret innstillingene: {e}", "Could not save the settings: {e}"));
                }
                saved = now;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{Action, MediaKey};

    #[test]
    fn settings_survive_a_round_trip() {
        let mut page = PageConfig { id: "40-simrig".into(), ..Default::default() };
        let binding = Binding { action: Action::Media(MediaKey::Mute), ..Default::default() };
        page.bindings.insert("mute".into(), binding);
        let config = Config { pages: vec![page], ..Default::default() };
        assert!(parse(&serde_json::to_string(&config).unwrap()).unwrap() == config);
    }

    #[test]
    fn missing_and_wild_values_are_handled() {
        let c = parse(r#"{"brightness":0,"pages":[{"id":"a","seconds":0}]}"#).unwrap();
        assert_eq!((c.brightness, c.pages[0].seconds, c.pages[0].enabled), (5, 3, true));
        assert!(parse("{").is_err());
    }
}
