//! Presses keys on this PC with SendInput.
//! Windows drops them silently if the active window runs as administrator and this program does not.

use std::{mem::size_of, sync::mpsc, thread, time::Duration};

use anyhow::{Result, anyhow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::{
    actions::{Action, Executor, MediaKey},
    lang::{tr, trf},
};

/// Games read the keyboard once per frame, so a key must stay down for a few frames.
const HOLD: Duration = Duration::from_millis(50);

pub struct Keyboard {
    queue: mpsc::Sender<Vec<VIRTUAL_KEY>>,
}

impl Keyboard {
    /// Has its own thread, so holding a key never delays the display.
    pub fn start() -> Self {
        let (queue, keys) = mpsc::channel::<Vec<VIRTUAL_KEY>>();
        thread::spawn(move || {
            for chord in keys {
                chord.iter().for_each(|key| send(*key, false));
                thread::sleep(HOLD);
                chord.iter().rev().for_each(|key| send(*key, true));
                thread::sleep(HOLD / 2); // or two quick presses of the same key look like one
            }
        });
        Self { queue }
    }
}

impl Executor for Keyboard {
    fn run(&mut self, action: &Action) -> Result<()> {
        let chord = match action {
            Action::None => return Ok(()),
            Action::Keys(text) => parse(text).map_err(|e| anyhow!(e))?,
            Action::Media(key) => vec![match key {
                MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
                MediaKey::Next => VK_MEDIA_NEXT_TRACK,
                MediaKey::Previous => VK_MEDIA_PREV_TRACK,
                MediaKey::VolumeUp => VK_VOLUME_UP,
                MediaKey::VolumeDown => VK_VOLUME_DOWN,
                MediaKey::Mute => VK_VOLUME_MUTE,
            }],
        };
        Ok(self.queue.send(chord)?)
    }
}

fn send(key: VIRTUAL_KEY, up: bool) {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // The navigation keys share scan codes with the numeric keypad; this flag tells them apart.
    let extended = [
        VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_INSERT, VK_DELETE, VK_LWIN, VK_DIVIDE,
    ];
    if extended.contains(&key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // Many games only see scan codes. Media keys have none that work everywhere, so they go by key code.
    let media = (VK_VOLUME_MUTE.0..=VK_MEDIA_PLAY_PAUSE.0).contains(&key.0);
    let scan = if media { 0 } else { unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) as u16 } };
    if scan != 0 {
        flags |= KEYEVENTF_SCANCODE;
    }
    let ki = KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// "ctrl+shift+m" -> keys in the order they are pressed.
pub fn parse(text: &str) -> Result<Vec<VIRTUAL_KEY>, String> {
    text.split('+').map(|name| key(&name.trim().to_lowercase())).collect()
}

fn key(name: &str) -> Result<VIRTUAL_KEY, String> {
    let number = |prefix: &str| name.strip_prefix(prefix)?.parse::<u16>().ok();
    if let Some(n @ 1..=24) = number("f") {
        return Ok(VIRTUAL_KEY(VK_F1.0 + n - 1));
    }
    if let Some(n @ 0..=9) = number("num") {
        return Ok(VIRTUAL_KEY(VK_NUMPAD0.0 + n));
    }
    if let [c @ (b'a'..=b'z' | b'0'..=b'9')] = name.as_bytes() {
        return Ok(VIRTUAL_KEY(c.to_ascii_uppercase().into()));
    }
    Ok(match name {
        "" => return Err(tr("Skriv en tast, for eksempel ctrl+shift+m", "Write a key, for example ctrl+shift+m").into()),
        "ctrl" => VK_CONTROL,
        "shift" => VK_SHIFT,
        "alt" => VK_MENU,
        "win" => VK_LWIN,
        "enter" => VK_RETURN,
        "space" | "mellomrom" => VK_SPACE,
        "tab" => VK_TAB,
        "esc" => VK_ESCAPE,
        "backspace" => VK_BACK,
        "delete" => VK_DELETE,
        "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "up" | "opp" => VK_UP,
        "down" | "ned" => VK_DOWN,
        "left" | "venstre" => VK_LEFT,
        "right" | "høyre" => VK_RIGHT,
        "numplus" => VK_ADD,
        "numminus" => VK_SUBTRACT,
        "nummul" => VK_MULTIPLY,
        "numdiv" => VK_DIVIDE,
        _ => {
            // Punctuation and letters such as ø depend on the keyboard layout.
            let mut chars = name.encode_utf16();
            let (Some(c), None) = (chars.next(), chars.next()) else { return Err(trf!("Ukjent tast: {name}", "Unknown key: {name}")) };
            let found = unsafe { VkKeyScanW(c) };
            if !(0..0x100).contains(&found) {
                return Err(trf!("{name} er ikke en egen tast på dette tastaturet", "{name} is not a key of its own on this keyboard"));
            }
            VIRTUAL_KEY(found as u16)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_parsed() {
        assert_eq!(parse("Ctrl + Shift+m").unwrap(), [VK_CONTROL, VK_SHIFT, VK_M]);
        assert_eq!(parse("f13").unwrap(), [VK_F13]);
        assert_eq!(parse("f").unwrap(), [VK_F]);
        assert_eq!(parse("num7").unwrap(), [VK_NUMPAD7]);
        assert_eq!(parse("7").unwrap(), [VK_7]);
        for bad in ["", "ctrl+", "f25", "num10", "tull"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// Uses F24, which nothing listens to.
    #[test]
    fn keys_really_go_down_and_up() {
        let down = || unsafe { GetAsyncKeyState(VK_F24.0.into()) } < 0;
        Keyboard::start().run(&Action::Keys("f24".into())).unwrap();
        let wait = |want| (0..200).any(|_| (thread::sleep(Duration::from_millis(5)), down() == want).1);
        assert!(wait(true), "never pressed");
        assert!(wait(false), "never released");
    }
}
