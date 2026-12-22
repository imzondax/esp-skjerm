# ESP-skjerm

PC-en tegner bildet, og et ESP32-kort viser det og sender trykk tilbake. USB-kabelen brukes når den er i, ellers WiFi.

**[Last ned for Windows](https://github.com/imzondax/esp-skjerm/releases/latest/download/esp-skjerm-windows.zip)**

Passer bare til kortet **NiceMCU-32S-DEV 2.8" IPS** (ESP32, ST7789-skjerm, CST816D-touch). Trenger Chrome eller Edge på PC-en.

## Kom i gang
1. Pakk ut zip-filen og koble kortet til med USB.
2. Start `esp-skjerm.exe` og trykk «Innstillinger».
3. Velg COM-port, skriv inn WiFi hvis du vil bruke det, og trykk «Skriv firmware».

«Skriv firmware» erstatter programmet som ligger på kortet. Programmet er ikke signert, så Windows kan advare om ukjent utgiver.

## Innhold
- [`pc/`](pc/README.md): Windows-programmet i Rust, med plugins og datakilder.
- [Lag en plugin](pc/PLUGINS.md): guide med eksempel.
- `esp-view/`: firmwaren (PlatformIO).

Alle på samme nettverk kan sende bilder til kortet. Bruk det bare på et nett du stoler på.

Skjermoppsettet bygger på eksempelkode fra NiceMCU (MIT, se `esp-view/LICENSE-NiceMCU.txt`). JPEG-dekoding: [JPEGDEC](https://github.com/bitbank2/JPEGDEC).
