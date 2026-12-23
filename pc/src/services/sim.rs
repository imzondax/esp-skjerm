//! What the car in Assetto Corsa is doing, for plugins/40-simrig.
//! The game does not share its lights, but the app that SimHub puts in it does (apps/lua/SimHub; SimHub itself need not run).

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Service, sensors::shared_memory};

pub struct Sim {
    sequence: f32,
    changed: Instant,
}

impl Sim {
    pub fn new() -> Self {
        Self { sequence: 0.0, changed: Instant::now() }
    }
}

impl Service for Sim {
    fn name(&self) -> &'static str {
        "sim"
    }

    fn interval(&self) -> Duration {
        Duration::from_millis(100)
    }

    /// null when the game is not running.
    fn poll(&mut self) -> Value {
        let Some((sequence, lights)) = shared_memory("SimHub.AssettoCorsa.CSP.v1").and_then(|m| read(&m)) else { return Value::Null };
        if sequence != self.sequence {
            (self.sequence, self.changed) = (sequence, Instant::now());
        }
        // SimHub can keep the memory alive after the game has closed.
        if self.changed.elapsed() > Duration::from_secs(2) { Value::Null } else { json!({"lights": lights}) }
    }
}

/// A number that changes with every picture in the game, and the lights. The places are from SimHub.lua.
fn read(memory: &[u8]) -> Option<(f32, &'static str)> {
    let value = |n: usize| Some(f32::from_le_bytes(memory.get(n * 4..n * 4 + 4)?.try_into().ok()?));
    if (value(0)?, value(1)?) != (7213.0, 1.0) {
        return None;
    }
    let (on, low) = (value(368)? != 0.0, value(375)? != 0.0);
    // The low beam switch keeps its position when the lights are off.
    Some((value(2)?, if !on { "off" } else if low { "low" } else { "high" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_are_read_from_their_places() {
        let lights = |magic: f32, on: f32, low: f32| {
            let mut memory = vec![0u8; 4096];
            for (n, v) in [(0, magic), (1, 1.0), (2, 8.0), (368, on), (375, low)] {
                memory[n * 4..n * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            read(&memory).map(|(_, lights)| lights)
        };
        assert_eq!([(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)].map(|(on, low)| lights(7213.0, on, low).unwrap()), ["off", "off", "low", "high"]);
        assert!(lights(0.0, 1.0, 1.0).is_none() && read(&[]).is_none());
    }
}
