ESP-skjerm
==========

The PC draws the picture and the ESP32 board shows it. The USB cable is used when it is plugged in, otherwise WiFi.
USB is the fastest and most stable.

You need:
- The NiceMCU-32S-DEV 2.8" IPS board. Other ESP32 boards do not work.
- Windows with Chrome or Edge.
- For wireless use: a 2.4 GHz WiFi network, the same one the PC is on.

First time:
1. Unpack the whole zip file.
2. Connect the board to the PC with a USB cable that can carry data.
3. Start esp-skjerm.exe.
4. Press "Settings" at the bottom left, choose the COM port and enter your WiFi (can be empty with a cable).
5. Press "Write firmware" and wait for "Done!".
   This replaces the program on the board.

No COM port? Install the CH340 driver from wch-ic.com and press "Search".

Language: choose Norwegian or English under "Settings" ("Innstillinger" in Norwegian).

Buttons: choose a page with buttons, and pick an action for each one on the right in the window.
Shortcuts are written as ctrl+shift+m, f13 or num7, and go to the active window.
If the game runs as administrator, ESP-skjerm must too.

Turn on "Start with Windows" at the bottom left if the program should start by itself.
If you move the folder, turn it off and on again.

When you close the window, you can let the program run in the background. Click the icon by the clock (maybe behind the ^ arrow)
or start the program again to get the window back. Right-click the icon to quit.

Clock: choose the page Clock, and pick a countdown in the list on the right. The page gets a theme to match,
for example Christmas, Easter or 17 May.

Weather: choose the page Weather, and search for your city on the right.

Sun: shows sunrise and sunset in Kristiansand, Norway.

Flights: is a map of the planes within 25 km of the city you picked for the weather. For another place, save
{"name": "Home", "lat": 58.1, "lon": 7.9} as fly.json in the folder %APPDATA%\ESP-skjerm.

News: shows the latest from the Norwegian paper Fædrelandsvennen. Tap one to open it in
the browser on the PC, and tap the top for more.

Sports: shows the next event for Manchester United, UFC and Formula 1. The page Formula 1 shows all the
sessions; tap the screen for the next race weekend. "Update now" is on the right in the window.

Your own pages: press "New page", or import finished plugins under "Settings".
PLUGINS.md explains how to make your own.
Delete a page with the bin at the top right. It ends up in the recycle bin.

Anyone on the same network can send pictures to the board. Use it only on a network you trust.
