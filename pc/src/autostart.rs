//! "Start med Windows": the user's own Run list in the registry, the same one Task Manager shows.

use anyhow::Result;
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const NAME: &str = "ESP-skjerm";

fn command() -> Result<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}

/// False if the entry points to another copy, so ticking the box again repairs it after a move.
pub fn enabled(name: &str) -> bool {
    let saved = CURRENT_USER.open(RUN).and_then(|key| key.get_string(name));
    matches!((saved, command()), (Ok(saved), Ok(command)) if saved == command)
}

pub fn set(name: &str, on: bool) -> Result<()> {
    let key = CURRENT_USER.create(RUN)?;
    if on { key.set_string(name, command()?)? } else { key.remove_value(name)? }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_on_and_off() {
        let name = "ESP-skjerm-test";
        assert!(!enabled(name));
        set(name, true).unwrap();
        let on = enabled(name);
        set(name, false).unwrap();
        assert!(on && !enabled(name));
    }
}
