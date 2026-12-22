// Runs in every page and tells the PC program where the buttons are: any element with data-btn="id".
// Optional default action: data-media="PlayPause", "Next", "Previous", "VolumeUp", "VolumeDown" or "Mute".
// data-toggle: aria-pressed switches between true and false on each tap, for on/off buttons.
// shortcut: this counts taps, it does not know the real state in a game; read the game's telemetry to fix that.
// data-en="Text": shown instead of the element's text (or its aria-label) when the program is in English.
// Scripts in the page can read espLang, which is "no" or "en".
window.espLang ??= new URLSearchParams(location.search).get('lang') || 'no';
(() => {
  let last = '';
  const report = () => {
    const zones = [...document.querySelectorAll('[data-btn]')].map(e => {
      const r = e.getBoundingClientRect();
      const label = (e.getAttribute('aria-label') || e.innerText || e.dataset.btn).replace(/\s+/g, ' ').trim();
      return { btn: e.dataset.btn, media: e.dataset.media, label, x: r.x, y: r.y, w: r.width, h: r.height };
    }).filter(z => z.w > 0 && z.h > 0);
    const msg = JSON.stringify({ page: location.pathname.split('/')[2], zones });
    if (msg !== last) espZones(last = msg);
  };
  // sessionStorage survives a change of page and is empty when the program starts again.
  const key = e => `on:${location.pathname}${e.dataset.btn}`;
  const show = e => e.setAttribute('aria-pressed', sessionStorage.getItem(key(e)) === '1');
  window.espFired = btn => document.querySelectorAll('[data-toggle]').forEach(e => {
    if (e.dataset.btn !== btn) return;
    sessionStorage.setItem(key(e), sessionStorage.getItem(key(e)) === '1' ? '0' : '1');
    show(e);
    settle();
  });
  // Chrome's screencast often drops the last of several quick changes, and the ESP32 then shows an old picture.
  // Changing one pixel invisibly makes it send the picture again.
  const pixel = document.createElement('div');
  pixel.style.cssText = 'all: initial; position: fixed; left: 0; top: 0; width: 1px; height: 1px; pointer-events: none';
  let odd = false;
  const redraw = () => { odd = !odd; pixel.style.background = `rgba(0, 0, 0, ${odd ? .004 : .008})`; };
  const settle = () => [50, 120, 200].forEach(ms => setTimeout(redraw, ms));
  // A finger that slides over the screen is not a mouse that selects text or drags pictures.
  ['selectstart', 'dragstart'].forEach(type => addEventListener(type, e => e.preventDefault(), true));
  addEventListener('pointerdown', settle, true);
  addEventListener('pointerup', settle, true);
  const translate = () => {
    if (espLang !== 'en') return;
    document.documentElement.lang = 'en';
    document.querySelectorAll('[data-en]').forEach(e => {
      if (e.hasAttribute('aria-label')) e.setAttribute('aria-label', e.dataset.en);
      else e.textContent = e.dataset.en;
    });
  };
  addEventListener('DOMContentLoaded', () => { translate(); document.documentElement.append(pixel); document.querySelectorAll('[data-toggle]').forEach(show); report(); settle(); });
  setInterval(report, 250);
})();
