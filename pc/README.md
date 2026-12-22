# esp-skjerm

PC-en tegner, ESP32-en (`../esp-view`) viser bildet og sender trykk tilbake.

    cargo run --release                    # finner ESP-en som esp-skjerm.local
    cargo run --release -- 192.168.1.50   # eller med IP-adresse

Vinduet viser bildene som sendes til ESP-en (klikk = trykk, dra sidelengs = sveip). Lukk vinduet for å stoppe.
Etter første bygging kan `target/release/esp-skjerm.exe` startes med dobbeltklikk.
Sidene tegnes av en skjult Chrome eller Edge.

USB-kabelen brukes når den er i, ellers WiFi.

## Ny side (plugin)
Lag `plugins/30-navn/index.html`, 320 × 240 piksler. Siden dukker opp med en gang og oppdateres når du lagrer.
Navnet kan ha a-z, 0-9, `-` og `_`. Sidene vises i navnerekkefølge.

## Ny datakilde (Rust)
1. Lag `src/services/navn.rs` etter mønster av `pc.rs`.
2. Legg til `mod navn;` og en linje i `all()` i `src/services/mod.rs`.
3. Hent dataene i en side med `fetch('/api/navn')`.

## Lage nedlastingen
`sh package.sh` (Git Bash) bygger firmware og program, og lager `dist/esp-skjerm-windows.zip`.
