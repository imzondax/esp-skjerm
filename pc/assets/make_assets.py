"""Draws icons.png, background.png and waves.png for the window. Needs Playwright and Chrome.

Run: python assets/make_assets.py
The icon order must match `enum Icon` in src/ui/theme.rs.
"""
from pathlib import Path

from playwright.sync_api import sync_playwright

OUT = Path(__file__).parent
G = "url(#g)"  # blue to purple
LINE = 'fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'
W = "#f2f4ff"

ICONS = [
    # Logo
    f'<rect x="1" y="1" width="22" height="22" rx="6" fill="{G}"/><path d="M6.5 14v-2a5.500 5.500 0 0 1 11 0v2" stroke="#0b1030" {LINE}/>'
    '<rect x="5.500" y="12.500" width="3.500" height="6" rx="1.500" fill="#0b1030"/><rect x="15" y="12.500" width="3.500" height="6" rx="1.500" fill="#0b1030"/>',
    # Layers
    '<path d="M12 11.500 2 16.500l10 5 10-5z" fill="#2f6fd6"/><path d="M12 7 2 12l10 5 10-5z" fill="#3f8df0"/><path d="M12 2.500 2 7.500l10 5 10-5z" fill="#62b4ff"/>',
    # Clock
    f'<circle cx="12" cy="12" r="10" fill="#c9cdf0"/><circle cx="12" cy="12" r="8" fill="#e9ebff"/><path d="M12 6.500V12l3.500 2" stroke="#5a4fc0" {LINE}/>',
    # Monitor
    '<rect x="2" y="3" width="20" height="13.500" rx="2" fill="#46a6f5"/><path d="M10 16.500h4V20h-4z" fill="#8a93bd"/><rect x="7" y="19.500" width="10" height="2" rx="1" fill="#aab2d8"/>',
    # Music
    f'<path d="M8.500 6.200 20 3v3.600L8.500 9.800z" fill="{G}"/><path d="M8.500 6v11.500M20 3.500V15" stroke="{G}" {LINE}/>'
    f'<ellipse cx="6" cy="18" rx="3.500" ry="2.900" fill="{G}"/><ellipse cx="17.500" cy="15.500" rx="3.500" ry="2.900" fill="{G}"/>',
    # Gamepad
    '<path d="M7 6h10c3 0 4.500 3 5 7.500.4 4-2.800 5.500-4.800 2.800L15.700 14.500H8.300L6.800 16.300C4.800 19 1.600 17.500 2 13.500 2.500 9 4 6 7 6z" fill="#8f5cf6"/>'
    f'<path d="M8 8.500v4M6 10.500h4" stroke="#e9e4ff" {LINE}/><circle cx="15" cy="11.700" r="1.200" fill="#e9e4ff"/><circle cx="17.500" cy="9.300" r="1.200" fill="#e9e4ff"/>',
    # Signal
    f'<rect x="3" y="14" width="4" height="7" rx="1" fill="{G}"/><rect x="10" y="9" width="4" height="12" rx="1" fill="{G}"/><rect x="17" y="4" width="4" height="17" rx="1" fill="{G}"/>',
    # Page
    '<path d="M5 2h9l5 5v13a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z" fill="#7f8ac4"/><path d="M14 2v5h5z" fill="#c3caf0"/>',
    # Plus
    f'<path d="M12 4v16M4 12h16" stroke="#a067ff" {LINE}/>',
    # Windows
    '<path d="M3 5l8-1.200V11.500H3zM12 3.600 21 2.300v9.200h-9zM3 12.500h8v7.700L3 19zM12 12.500h9v9.200l-9-1.300z" fill="#3f9bff"/>',
    # Gear
    "".join(f'<rect x="10" y="1.500" width="4" height="5" rx="1" fill="#c3caf0" transform="rotate({a} 12 12)"/>' for a in range(0, 360, 45))
    + '<circle cx="12" cy="12" r="5.500" fill="none" stroke="#c3caf0" stroke-width="4.500"/>',
    # Page play badge
    f'<path d="M6 3.500v17a1 1 0 0 0 1.500.8l13-8.500a1 1 0 0 0 0-1.600l-13-8.500A1 1 0 0 0 6 3.500z" fill="{G}"/>',
    # Wrench
    '<path d="M21.500 6.500a6 6 0 0 1-8 6.500l-7.600 7.900a2.300 2.300 0 0 1-3.300-3.300L10.800 10a6 6 0 0 1 7-7.600l-3.400 3.600.4 3.200 3.200.4z" fill="#3f9bff"/>',
    # Log
    f'<path d="M5 2h9l5 5v13a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z" fill="#3f9bff"/><path d="M7 9h5M7 13h8M7 17h8" stroke="#0c1230" {LINE}/>',
    # Globe
    f'<g stroke="#8f9bd0" {LINE}><circle cx="12" cy="12" r="9.500"/><ellipse cx="12" cy="12" rx="4.200" ry="9.500"/><path d="M2.500 12h19"/></g>',
    # Refresh
    f'<g stroke="{W}" {LINE}><path d="M20 9A8.500 8.500 0 0 0 4.500 8M4 15a8.500 8.500 0 0 0 15.500 1"/><path d="M20.500 3.500V9H15M3.500 20.500V15H9"/></g>',
    # Sun
    f'<circle cx="12" cy="12" r="5" fill="#ffb629"/><g stroke="#ffb629" {LINE}>'
    + "".join(f'<path d="M12 1.500v2.500" transform="rotate({a} 12 12)"/>' for a in range(0, 360, 45)) + "</g>",
    f'<path d="M6 15l6-6 6 6" stroke="{W}" {LINE}/>',  # Up
    f'<path d="M6 9l6 6 6-6" stroke="{W}" {LINE}/>',  # Down
    f'<path d="M5 4h3v16H5zM20 4v16L9 12z" fill="{W}"/>',  # Previous
    f'<path d="M6 3.500v17L20 12z" fill="{W}"/>',  # Play
    f'<path d="M5 4h5v16H5zM14 4h5v16h-5z" fill="{W}"/>',  # Pause
    f'<path d="M16 4h3v16h-3zM4 4v16l11-8z" fill="{W}"/>',  # Next
    # Pin
    '<g transform="rotate(35 12 12)" fill="#ff3d6e"><path d="M8 2h8v2l-1.500 1v5l3 3v2h-11v-2l3-3V5L8 4z"/><path d="M11.200 15h1.600v7h-1.600z" fill="#c9cdf0"/></g>',
    f'<path d="M5 12.500l5 5L19.500 7" stroke="{W}" {LINE}/>',  # Check
    f'<path d="M4 12h16" stroke="{W}" {LINE} style="stroke-width:1.6"/>',  # Minimize
    f'<rect x="4.500" y="4.500" width="15" height="15" stroke="{W}" {LINE} style="stroke-width:1.6"/>',  # Maximize
    f'<path d="M5 5l14 14M19 5L5 19" stroke="{W}" {LINE} style="stroke-width:1.6"/>',  # Close
    # Trash
    f'<g stroke="#ff8496" {LINE}><path d="M4 6.500h16M9 6V3.500h6V6M6 6.500l1 14h10l1-14M10 10.500v6M14 10.500v6"/></g>',
    # Trophy
    f'<path d="M7 3h10v6a5 5 0 0 1-10 0zM11 13h2v5h-2zM7.500 18h9v3h-9z" fill="{G}"/><path d="M7 5H3.500c0 4 1.500 5.500 4 5.500M17 5h3.500c0 4-1.500 5.500-4 5.500" stroke="{G}" {LINE}/>',
    # Chequered flag
    f'<path d="M5 3v18.500" stroke="#c3caf0" {LINE}/><path d="M7 3h14v11H7z" fill="{G}"/>'
    '<path d="M7 3h3.500v3.670H7zM14 3h3.500v3.670H14zM10.500 6.670H14v3.670h-3.500zM17.500 6.670H21v3.670h-3.500zM7 10.330h3.500V14H7zM14 10.330h3.500V14H14z" fill="#0b1030"/>',
]

GRADIENT = '<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="4" y1="2" x2="18" y2="22"><stop stop-color="#45a5ff"/><stop offset="1" stop-color="#a04dff"/></linearGradient>'
cells = "".join(f'<svg viewBox="-4 -4 32 32"><defs>{GRADIENT}</defs>{i}</svg>' for i in ICONS)
icons = f'<style>body{{margin:0;width:768px;display:grid;grid-template-columns:repeat(8,96px)}}svg{{width:96px;height:96px;display:block}}</style>{cells}'

background = """<style>body{margin:0}</style><svg width="960" height="640" viewBox="0 0 960 640"><defs>
<linearGradient id="b" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#0a0f26"/><stop offset=".5" stop-color="#070918"/><stop offset="1" stop-color="#0a1230"/></linearGradient>
<linearGradient id="beam" x1="1" y1="0" x2="0" y2=".9"><stop stop-color="#2a6fff" stop-opacity=".75"/><stop offset="1" stop-color="#1b3fc0" stop-opacity="0"/></linearGradient>
<radialGradient id="c"><stop stop-color="#17409c" stop-opacity=".45"/><stop offset="1" stop-color="#17409c" stop-opacity="0"/></radialGradient></defs>
<rect width="960" height="640" fill="url(#b)"/><ellipse cx="640" cy="0" rx="330" ry="130" fill="url(#c)"/><ellipse cx="0" cy="600" rx="260" ry="180" fill="url(#c)" opacity=".5"/>
<path d="M690 0 625 50H380L560 0z" fill="url(#beam)"/></svg>"""

waves = """<style>body{margin:0}</style><svg width="640" height="200" viewBox="0 0 640 200" preserveAspectRatio="none"><defs>
<linearGradient id="a" x1="0" y1="1" x2=".9" y2="0"><stop stop-color="#6a2be0" stop-opacity=".75"/><stop offset=".5" stop-color="#2a2a9a" stop-opacity=".45"/><stop offset="1" stop-color="#2358d8" stop-opacity=".35"/></linearGradient>
<linearGradient id="d" x1="0" y1="0" x2="1" y2="0"><stop stop-color="#1c3fb0" stop-opacity="0"/><stop offset="1" stop-color="#2f6cf0" stop-opacity=".55"/></linearGradient></defs>
<path d="M0 105C90 65 170 60 290 92S500 40 640 12V200H0z" fill="url(#a)"/><path d="M440 200C520 150 570 90 640 85V200z" fill="url(#d)"/>
<path d="M0 105C90 65 170 60 290 92S500 40 640 12" fill="none" stroke="#5b6cff" stroke-opacity=".35"/><path d="M440 200C520 150 570 90 640 85" fill="none" stroke="#5b9bff" stroke-opacity=".5"/></svg>"""

with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome")
    for name, html, w, h in [("icons", icons, 768, 384), ("background", background, 960, 640), ("waves", waves, 640, 200)]:
        page = browser.new_page(viewport={"width": w, "height": h})
        page.set_content(html)
        page.screenshot(path=OUT / f"{name}.png", omit_background=True)
    browser.close()
