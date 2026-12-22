# esp-skjerm

PC-en tegner, ESP32-en (`../esp-view`) viser bildet og sender trykk tilbake.

    cargo run --release                    # finner ESP-en som esp-skjerm.local
    cargo run --release -- 192.168.1.50   # eller med IP-adresse

Vinduet viser bildene som sendes til ESP-en (klikk = trykk, dra sidelengs = sveip). Når du lukker vinduet, velger du om programmet skal avslutte eller fortsette bak et ikon ved klokka.
Etter første bygging kan `target/release/esp-skjerm.exe` startes med dobbeltklikk.
Sidene tegnes av en skjult Chrome eller Edge.

USB-kabelen brukes når den er i, ellers WiFi.

## Ny side (plugin)
Se [PLUGINS.md](PLUGINS.md) for en guide med eksempel. Ferdige plugins importeres fra zip-fil eller mappe under «Innstillinger».

Hurtigtaster skrives som `ctrl+shift+m`, `f13`, `num7`, `pageup` eller `numplus`. De går til vinduet som er aktivt, så prøv dem
fra ESP-en og ikke med musen i programmet. Kjører spillet som administrator, må dette programmet også gjøre det.

## Kodekart
- `protocol.rs`: alt som sendes mellom PC og ESP. `serial.rs` og `wifi.rs` er de to forbindelsene.
- `chrome.rs`: tegner sidene, styrer rotasjonen og finner ut hvilken knapp som ble truffet.
- `pages.rs`: sidemapper, rekkefølge og trykksoner. `zones.js` melder hvor knappene er.
- `actions.rs`: handlinger, sperre mot dobbelttrykk og `Executor`. `keys.rs` trykker taster på PC-en.
- `autostart.rs`: «Start med Windows».
- `config.rs`: innstillinger, lagret i `%APPDATA%\ESP-skjerm\config.json`.
- `ui/`: vinduet (`sidebar`, `stage`, `inspector`, `statusbar`, `setup`, `settings`).
- `import.rs`: henter plugins fra zip-fil eller mappe.

## Ny datakilde (Rust)
1. Lag `src/services/navn.rs` etter mønster av `pc.rs`.
2. Legg til `mod navn;` og en linje i `all()` i `src/services/mod.rs`.
3. Hent dataene i en side med `fetch('/api/navn')`.

## Lage nedlastingen
`sh package.sh` (Git Bash) bygger firmware og program, og lager `dist/esp-skjerm-windows.zip`.
