# ESP-skjerm

A small touch screen for your PC. The PC draws the picture, an ESP32 board shows it and sends your taps back.
The USB cable is used when it is plugged in, otherwise WiFi.

**[Try the screens in your browser](https://imzondax.github.io/esp-skjerm/)** · **[Download for Windows](https://github.com/imzondax/esp-skjerm/releases/latest/download/esp-skjerm-windows.zip)**

![The program: pages on the left, live preview in the middle, button actions on the right](docs/window-simrig.png)

| | | |
| --- | --- | --- |
| ![Media page](docs/screen-media.png) | ![Sim rig page](docs/screen-simrig.png) | ![Sports page](docs/screen-sports.png) |
| ![Formula 1 page](docs/screen-formula1.png) | ![PC page](docs/screen-pc.png) | ![Clock page](docs/screen-clock.png) |

## What it does
- Shows media, sim racing buttons, upcoming sports, Formula 1 sessions, PC load and temperature, weather, sunrise and sunset, planes nearby, news and a clock.
- Buttons on the screen send media keys or shortcuts that you choose.
- Changes page by itself. You can also swipe, pause or lock a page.
- Shows a live preview in the Windows program, and can keep running in the background.
- Every page is a plain HTML file. [Make your own](pc/PLUGINS.md), or import one from a zip file.

The program and its pages are in English and Norwegian. Change the language in the settings.

## Requirements
- The **NiceMCU-32S-DEV 2.8" IPS** board (ESP32, ST7789 display, CST816D touch). Other boards do not work.
- Windows with Chrome or Edge.

## Get started
1. Unpack the zip file and connect the board with USB.
2. Start `esp-skjerm.exe` and press **Settings**.
3. Choose the COM port, add WiFi if you want it, and press **Write firmware**.

Writing the firmware replaces the program on the board. ESP-skjerm is not signed, so Windows may warn about an unknown publisher.

## In this repository
- [`pc/`](pc/README.md): the Windows program in Rust, with plugins and data sources.
- [`pc/PLUGINS.md`](pc/PLUGINS.md): how to make a plugin.
- `esp-view/`: the firmware (PlatformIO).
- `index.html` and `docs/`: the preview site.

Anyone on the same network can send pictures to the board. Use it only on a network you trust.

The display setup is based on example code from NiceMCU (MIT, see `esp-view/LICENSE-NiceMCU.txt`). JPEG decoding: [JPEGDEC](https://github.com/bitbank2/JPEGDEC).
