# esp-skjerm

The PC draws, the ESP32 (`../esp-view`) shows the picture and sends taps back.

    cargo run --release                    # finds the ESP32 as esp-skjerm.local
    cargo run --release -- 192.168.1.50   # or give its IP address

The window shows the pictures that are sent to the ESP32 (click = tap, drag sideways = swipe). When you close it, you choose
whether the program should quit or keep running behind an icon by the clock.
After the first build you can start `target/release/esp-skjerm.exe` with a double click.
The pages are drawn by a hidden Chrome or Edge. The USB cable is used when it is plugged in, otherwise WiFi.

## New page (plugin)
See [PLUGINS.md](PLUGINS.md) for a guide with an example. Finished plugins are imported from a zip file or a folder under
**Settings**.

Shortcuts are written as `ctrl+shift+m`, `f13`, `num7`, `pageup` or `numplus`. They go to the active window, so try them from the
ESP32 and not with the mouse in the program. If the game runs as administrator, this program must too.

## Code map
- `protocol.rs`: everything sent between PC and ESP32. `serial.rs` and `wifi.rs` are the two connections.
- `patch.rs`: decides what to send next: changed areas, page slides, and lower quality in motion.
- `chrome.rs`: draws the pages, runs the rotation and finds out which button was hit.
- `pages.rs`: page folders, order and touch zones. `zones.js` reports where the buttons are.
- `import.rs`: brings in plugins from a zip file or a folder.
- `actions.rs`: actions and protection against double taps. `gesture.rs` tells taps and swipes apart. `keys.rs` presses keys on the PC.
- `lang.rs`: Norwegian and English. `tr("norsk", "English")` picks one, and `trf!` does the same with values.
- `autostart.rs`: start with Windows.
- `config.rs`: settings, saved in `%APPDATA%\ESP-skjerm\config.json`.
- `log.rs`: events and memory use, in `log.txt` in the same folder.
- `ui/`: the window (`sidebar`, `stage`, `inspector`, `statusbar`, `setup`, `settings`).

## New data source (Rust)
1. Create `src/services/name.rs`, modelled on `pc.rs`.
2. Add `mod name;` and a line in `all()` in `src/services/mod.rs`.
3. Read the data in a page with `fetch('/api/name')`.

## Build the download
`sh package.sh` (Git Bash) builds the firmware and the program, and makes `dist/esp-skjerm-windows.zip`.
