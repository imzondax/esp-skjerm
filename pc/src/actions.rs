//! What a touch button does on the PC.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::lang::tr;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Action {
    #[default]
    None,
    Media(MediaKey),
    /// A shortcut such as "ctrl+shift+m".
    Keys(String),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Binding {
    pub action: Action,
    /// Ignore new presses for this long after one that counted.
    pub cooldown_ms: u32,
    /// The finger must stay down this long. 0 = a normal tap.
    pub hold_ms: u32,
}

impl Default for Binding {
    fn default() -> Self {
        Self { action: Action::None, cooldown_ms: 50, hold_ms: 0 }
    }
}

/// Carries out actions. `keys::Keyboard` is the only one; a virtual gamepad would be another.
pub trait Executor: Send {
    fn run(&mut self, action: &Action) -> Result<()>;
}

/// Stops double taps and accidental touches.
#[derive(Default)]
pub struct Guard {
    last: HashMap<(String, String), Instant>,
}

impl Guard {
    pub fn check(&mut self, page: &str, btn: &str, b: &Binding, down: Instant, up: Instant) -> Result<(), &'static str> {
        if up - down < Duration::from_millis(b.hold_ms.into()) {
            return Err(tr("må holdes lenger", "must be held longer"));
        }
        let key = (page.to_owned(), btn.to_owned());
        if self.last.get(&key).is_some_and(|t| up - *t < Duration::from_millis(b.cooldown_ms.into())) {
            return Err(tr("for tett på forrige", "too soon after the last one"));
        }
        self.last.insert(key, up);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_enforces_cooldown_and_hold() {
        let (mut g, t, ms) = (Guard::default(), Instant::now(), Duration::from_millis);
        let tap = Binding { cooldown_ms: 100, ..Default::default() };
        assert!(g.check("p", "a", &tap, t, t).is_ok());
        assert!(g.check("p", "a", &tap, t, t + ms(50)).is_err());
        assert!(g.check("p", "b", &tap, t, t + ms(50)).is_ok());
        assert!(g.check("p", "a", &tap, t, t + ms(100)).is_ok());
        let hold = Binding { hold_ms: 500, ..Default::default() };
        assert!(g.check("p", "c", &hold, t, t + ms(400)).is_err());
        assert!(g.check("p", "c", &hold, t, t + ms(500)).is_ok());
    }
}
