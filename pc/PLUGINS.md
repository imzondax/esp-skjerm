# Make a plugin

A plugin is an ordinary web page of 320 × 240 pixels. The PC draws it, the ESP32 shows it and sends taps back.
All you need is HTML, CSS and a little JavaScript. You do not have to build the program again.

## Get started
1. Press **New page** on the left in the program. It creates `plugins/90-new-page-1/index.html` next to `esp-skjerm.exe`.
2. Open the file in Notepad or VS Code.
3. Change something and save. The display updates at once.
4. Give the folder a name of its own, for example `60-coffee`. Only `a-z`, `A-Z`, `0-9`, `-` and `_` are allowed.

New pages are added at the bottom of the list. Change the order with the arrows.

## A complete example
Save this as `plugins/60-coffee/index.html`. The page counts cups, shows the CPU load and has a button for music.

```html
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<style>
  body { margin: 0; width: 320px; height: 240px; box-sizing: border-box; padding: 12px; display: grid; gap: 10px;
         grid-template-rows: 1fr 1fr auto; background: #0f0f11;
         color: #fff; font-family: "Segoe UI", sans-serif; }
  button { border: 0; border-radius: 16px; background: #1e1e21;
           color: inherit; font: 600 22px "Segoe UI", sans-serif; }
  button:active { background: #fff; color: #0f0f11; }
  #cpu { color: #a3a3ab; font-size: 16px; text-align: center; }
</style>

<!-- A button that only the page itself uses -->
<button id="cup"></button>
<!-- A button that controls the PC -->
<button data-btn="music" data-media="PlayPause">Play / pause</button>
<div id="cpu"></div>

<script>
  const cup = document.getElementById('cup'), cpu = document.getElementById('cpu');
  const show = () => cup.textContent = `Coffee: ${localStorage.getItem('coffee') || 0}`;
  cup.onclick = () => {
    localStorage.setItem('coffee', Number(localStorage.getItem('coffee') || 0) + 1);
    show();
  };
  async function update() {
    try {
      const pc = await (await fetch('/api/pc')).json();
      cpu.textContent = `CPU ${Math.round(pc.cpu)} %`;
    } catch {
      cpu.textContent = 'No data';
    }
  }
  show();
  update();
  setInterval(update, 2000);
</script>
</html>
```

## Buttons
| Write this in the HTML | What happens |
| --- | --- |
| `data-btn="my_button"` | The button appears on the right in the program, where the user picks an action: a media key or a shortcut. |
| `data-media="PlayPause"` | The action the button has until the user picks another. Also `Next`, `Previous`, `VolumeUp`, `VolumeDown` and `Mute`. |
| `data-toggle` | An on/off button. `aria-pressed` switches between `true` and `false` on every tap. |
| `aria-label="Name"` | The name in the program when the button has only an icon. |

- `data-media` and `data-toggle` only work together with `data-btn`. Every `data-btn` on a page needs its own name.
- A plugin cannot choose shortcuts itself. The user does that in the program.
- Show that an on/off button is on with CSS: `[aria-pressed=true] { background: #2b86ff; }`. It counts taps and does not know
  what is really on in the game.
- Ordinary `click` and `pointerdown` also work, for buttons that only the page uses.
- `espOpen('https://example.com')` opens a web page in the browser on the PC. It only works right after a tap, once for each tap.
- A long sideways drag (80 pixels) changes page. Avoid wide sliders.
- Make buttons at least 44 × 44 pixels, so they are easy to hit. A tap up to 12 pixels beside a button counts too.

## Two languages
The program can be in Norwegian or English. A plugin does not need to care, but it can follow along:
- `<span data-en="Lights">Lys</span>` shows “Lights” when the program is in English. On an element with `aria-label`, it replaces
  the label instead.
- `window.espLang` is `'no'` or `'en'` in your script. The page loads again when the user changes language.
- `/api/sports` uses the chosen language in `title` and `subtitle`.

## Data from the PC
Read it with `fetch('/api/name')`. The answer is JSON.

| Address | Content | Updated |
| --- | --- | --- |
| `/api/pc` | `cpu` and `gpu` (percent), `cpu_temp` and `gpu_temp` (°C), `ram_used` and `ram_total` (bytes). `gpu` and the temperatures are `null` when they cannot be read. `cpu_temp` needs [HWiNFO](https://www.hwinfo.com/) running with **Shared Memory Support** on. | every second |
| `/api/media` | `title`, `artist`, `art` (a picture for `img.src`, or `null`), `playing`, `position` and `length` (seconds). The whole answer is `null` when nothing is playing. | twice a second |
| `/api/clock` | The holiday to count down to: `name`, `greeting`, `theme` and `start` (milliseconds, for `new Date()`). `null` when the user wants no countdown. | twice a second |
| `/api/weather` | The forecast from MET Norway for the city chosen in the program: `place`, `now` and `hours` (`time` in milliseconds, `temp` in °C, `wind` in m/s, `rain` in mm, `symbol`) and `days` (`date`, `max`, `min`, `symbol`). Only `place` and `error` without a forecast. The symbols are the names of the pictures in `25-vaer/icons`. | when MET has a new one, about every half hour |
| `/api/flights` | Planes in the air within 50 km: `place`, `lat` and `lon` (rounded to about 1 km) and `planes`, the closest first (`hex`, `name`, `reg`, `type`, `altitude` in metres, `speed` in km/h, `distance` in km, `direction` to look and `track` it flies, in degrees). `error` in place of `planes` without an answer. `null` when the page `35-fly` is not on the display. | every 10 seconds |
| `/api/news` | `rss`: the news feed from Fædrelandsvennen as text, for `DOMParser`. `null` when it could not be read. | every 10 minutes |
| `/api/sim` | `lights` in Assetto Corsa: `off`, `low` or `high`. `null` when the game is not running. Needs Custom Shaders Patch and the SimHub app in the game. | ten times a second |
| `/api/sports` | `events`: a list with `category` (`ManUtd`, `Ufc`, `Formula1`), `title`, `subtitle`, `start_time_utc` and `venue` (may be `null`) | every 45 minutes, can be changed |

- Right after the program starts, the answer can be 404. Use `try`/`catch`, as in the example.
- `new Date(event.start_time_utc)` gives the time in the PC's time zone.
- You can also read from the internet if the site allows it (CORS). Do it rarely, and show something sensible without a connection.
- Other data from the PC has to be added in Rust. See “New data source” in the
  [README](https://github.com/imzondax/esp-skjerm/blob/main/pc/README.md).

## Good to know
- The page loads again every time it is shown. Use `localStorage` for anything it must remember.
- All plugins share `localStorage`, so use names of your own. It can be lost if Windows cleans up temporary files.
- Put pictures and other files in the same folder and use ordinary addresses: `<img src="logo.png">`.
- Only what changes is sent to the display. Small changes are fast. Full-screen animations get about 9 pictures a second in
  lower quality, and the picture turns sharp when it stands still.
- Text below 13 pixels is hard to read on the display.

## Find mistakes
While the program is running, open `http://127.0.0.1:8787/plugins/60-coffee/` in Chrome and press F12 to see error messages.
Buttons with `data-btn` do nothing there, but the rest works as on the display.

## Share your plugin
1. Right-click the folder and choose **Compress to ZIP file**.
2. The other person opens **Settings** at the bottom left, presses **Choose zip file …** and picks it.

A zip file can hold several plugins, each in its own folder. If a name is already in use, nothing is imported and nothing is replaced.

**Security:** A plugin can use the internet and read the data above, such as what you are playing. Import only from people you trust.
