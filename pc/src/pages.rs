//! A page is a folder in plugins/ with an index.html: it draws itself and marks its buttons with data-btn.

use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use windows::{Win32::UI::Shell::*, core::PCWSTR};

use crate::{
    actions::{Action, Binding, MediaKey},
    config::PageConfig,
    lang::{english, tr, trf},
};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Zone {
    pub btn: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// From data-media: what the button does until the user picks something else.
    pub media: Option<MediaKey>,
}

/// The user's choice for a button, or else the page's own default.
pub fn binding(page: &PageConfig, zone: &Zone) -> Binding {
    let default = || Binding { action: zone.media.map_or(Action::None, Action::Media), ..Default::default() };
    page.bindings.get(&zone.btn).cloned().unwrap_or_else(default)
}

/// What zones.js reports.
#[derive(Deserialize)]
pub struct Zones {
    pub page: String,
    pub zones: Vec<Zone>,
}

/// A finger is wide, and near the edge of the screen it often lands beside the button. So many pixels away still count.
const SLACK: i32 = 12;

impl Zone {
    /// The point in the button that is closest to x, y.
    pub fn nearest(&self, x: i32, y: i32) -> (i32, i32) {
        let into = |at: i32, start: f32, size: f32| {
            let first = start.ceil() as i32;
            at.clamp(first, first.max((start + size).ceil() as i32 - 1))
        };
        (into(x, self.x, self.w), into(y, self.y, self.h))
    }
}

/// The closest button. Of those that cover the point, the last one, which is drawn on top.
pub fn hit(zones: &[Zone], x: i32, y: i32) -> Option<&Zone> {
    let away = |z: &Zone| {
        let (nx, ny) = z.nearest(x, y);
        (nx - x).pow(2) + (ny - y).pow(2)
    };
    zones.iter().rev().filter(|z| away(z) <= SLACK * SLACK).min_by_key(|z| away(z))
}

/// Next to the exe in a download; further up (pc/plugins) when run from target/.
pub fn dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.ancestors().skip(1).map(|dir| dir.join("plugins")).find(|p| p.is_dir()).unwrap_or_else(|| "plugins".into())
}

/// The name to show. A page that is not ours is called what its folder is called.
pub fn title(id: &str) -> &str {
    match id {
        "10-klokke" => tr("Klokke", "Clock"),
        "15-sol" => tr("Sol", "Sun"),
        "20-pc" => "PC",
        "25-vaer" => tr("Vær", "Weather"),
        "30-media" => "Media",
        "35-fly" => tr("Fly", "Flights"),
        "40-simrig" => "Sim rig",
        "45-nyheter" => tr("Nyheter", "News"),
        "50-apper" => tr("Apper", "Apps"),
        "50-sports" => tr("Sport", "Sports"),
        "55-formel1" => tr("Formel 1", "Formula 1"),
        "60-plex" => "Plex",
        _ => id,
    }
}

/// Adds settings for new folders. Returns whether anything changed.
pub fn merge(configs: &mut Vec<PageConfig>, found: &[String]) -> bool {
    let before = configs.len();
    for id in found {
        if !configs.iter().any(|p| p.id == *id) {
            configs.push(PageConfig { id: id.clone(), ..Default::default() });
        }
    }
    configs.len() != before
}

/// The next enabled page in a direction (+1 or -1), or None if there is no other.
pub fn step(configs: &[PageConfig], found: &[String], active: &str, dir: isize) -> Option<String> {
    let all: Vec<_> = configs.iter().filter(|p| found.contains(&p.id)).collect();
    let count = all.len() as isize;
    let at = all.iter().position(|p| p.id == active)? as isize;
    let next = (1..count).map(|i| all[(at + i * dir).rem_euclid(count) as usize]).find(|p| p.enabled)?;
    Some(next.id.clone())
}

/// Creates a folder from the template and returns its name.
pub fn create() -> Result<String> {
    let dir = dir();
    let name = (1..100).map(|n| trf!("90-ny-side-{n}", "90-new-page-{n}")).find(|n| !dir.join(n).exists()).context(tr("for mange nye sider", "too many new pages"))?;
    fs::create_dir(dir.join(&name))?;
    fs::write(dir.join(&name).join("index.html"), if english() { include_str!("template.en.html") } else { include_str!("template.html") })?;
    Ok(name)
}

/// Moves a page to the recycle bin, so it can be brought back.
pub fn delete(id: &str) -> Result<()> {
    // Windows wants a full path that ends with two zeros.
    let path = std::path::absolute(dir().join(id))?;
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT | FOF_NOERRORUI;
    let mut job =
        SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: flags.0 as u16, ..Default::default() };
    let code = unsafe { SHFileOperationW(&mut job) };
    if code != 0 || path.exists() {
        bail!(trf!("Windows svarte med kode {code}", "Windows answered with code {code}"));
    }
    Ok(())
}

pub type Scan = (Vec<String>, Vec<(PathBuf, SystemTime)>);

/// Plugin folders in name order, plus every file's timestamp so any edit is noticed.
pub fn scan(dir: &Path) -> Result<Scan> {
    let mut names = Vec::new();
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| trf!("finner ikke mappen {}", "cannot find the folder {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Names go straight into URLs.
        let safe = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if safe && entry.path().join("index.html").is_file() {
            names.push(name);
        }
        stamps(&entry.path(), &mut files)?;
    }
    if names.is_empty() {
        bail!(trf!("ingen plugins i {}", "no plugins in {}", dir.display()));
    }
    names.sort();
    files.sort();
    Ok((names, files))
}

fn stamps(path: &Path, out: &mut Vec<(PathBuf, SystemTime)>) -> Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            stamps(&entry?.path(), out)?;
        }
    } else {
        out.push((path.to_owned(), path.metadata()?.modified()?));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_skips_disabled_and_missing_pages() {
        let found: Vec<String> = ["a", "b", "c"].map(Into::into).into();
        let mut configs = vec![PageConfig { id: "gone".into(), ..Default::default() }];
        assert!(merge(&mut configs, &found) && !merge(&mut configs, &found));
        assert_eq!(step(&configs, &found, "a", 1).as_deref(), Some("b"));
        assert_eq!(step(&configs, &found, "a", -1).as_deref(), Some("c"));
        configs[2].enabled = false;
        assert_eq!(step(&configs, &found, "a", 1).as_deref(), Some("c"));
        configs[3].enabled = false;
        assert_eq!(step(&configs, &found, "a", 1), None);
        assert_eq!(step(&configs, &found, "b", 1).as_deref(), Some("a"));
    }

    #[test]
    fn the_users_choice_beats_the_pages_default() {
        let json = r#"{"btn":"play","label":"","x":0,"y":0,"w":1,"h":1,"media":"PlayPause"}"#;
        let zone: Zone = serde_json::from_str(json).unwrap();
        let mut page = PageConfig::default();
        assert_eq!(binding(&page, &zone).action, Action::Media(MediaKey::PlayPause));
        page.bindings.insert("play".into(), Binding::default());
        assert_eq!(binding(&page, &zone).action, Action::None);
    }

    #[test]
    fn touches_hit_the_right_zone() {
        let zone = |btn: &str, x| Zone { btn: btn.into(), label: String::new(), x, y: 0.0, w: 50.0, h: 50.0, media: None };
        let zones = [zone("a", 0.0), zone("b", 50.0)];
        assert_eq!(hit(&zones, 49, 10).unwrap().btn, "a");
        assert_eq!(hit(&zones, 50, 10).unwrap().btn, "b");
        // Beside a button counts, for the closest one.
        let zones = [zone("a", 0.0), zone("b", 58.0)];
        assert_eq!(hit(&zones, 52, 10).unwrap().btn, "a");
        assert_eq!(hit(&zones, 55, 60).unwrap().btn, "b");
        assert!(hit(&zones, 20, 62).is_none());
        assert_eq!(zones[1].nearest(55, 60), (58, 49));
        // The one on top wins.
        assert_eq!(hit(&[zone("under", 0.0), zone("over", 0.0)], 10, 10).unwrap().btn, "over");
    }
}
