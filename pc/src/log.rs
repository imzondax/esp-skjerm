//! The events, and how much the program uses, in %APPDATA%\ESP-skjerm\log.txt. For finding out afterwards what went wrong.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    thread,
    time::Duration,
};

use chrono::Local;
use windows::Win32::System::{
    ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    Threading::{GetCurrentProcess, GetProcessHandleCount},
};

use crate::config;

/// Then it becomes log.old.txt, and a new one is started.
const MAX: u64 = 1_000_000;

/// A log that cannot be written must not stop anything.
pub fn write(line: &str) {
    let _ = append(&config::file("log.txt"), line);
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    if path.metadata().is_ok_and(|m| m.len() > MAX) {
        fs::rename(path, path.with_extension("old.txt"))?;
    }
    fs::create_dir_all(path.parent().unwrap())?;
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{} {line}\n", Local::now().format("%Y-%m-%d %H:%M:%S")).as_bytes())
}

/// A leak shows as numbers that only go up. Every thread holds a few handles.
pub fn watch() {
    thread::spawn(|| {
        write(concat!("esp-skjerm ", env!("CARGO_PKG_VERSION")));
        loop {
            write(&usage());
            thread::sleep(Duration::from_secs(600));
        }
    });
}

fn usage() -> String {
    let (mut memory, mut handles) = (PROCESS_MEMORY_COUNTERS::default(), 0);
    unsafe {
        _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        _ = GetProcessHandleCount(GetCurrentProcess(), &mut handles);
    }
    format!("{} MB, {handles} handles", memory.PagefileUsage / 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_log_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("esp-skjerm-log-{}", std::process::id()));
        let path = dir.join("log.txt");
        append(&path, "one").unwrap();
        append(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
        fs::write(&path, vec![b'x'; MAX as usize + 1]).unwrap();
        append(&path, "three").unwrap();
        assert!(fs::read_to_string(&path).unwrap().ends_with(" three\n") && dir.join("log.old.txt").exists());
        fs::remove_dir_all(dir).unwrap();
        assert!(!usage().starts_with("0 MB") && !usage().contains(" 0 handles"));
    }
}
