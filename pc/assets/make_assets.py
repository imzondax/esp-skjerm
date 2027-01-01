"""Draws icons.png for the window. Needs Playwright and Chrome.

Run: python assets/make_assets.py
The icon order must match `enum Icon` in src/ui/theme.rs. All are white, so the program can give them any colour.
"""
from pathlib import Path

from playwright.sync_api import sync_playwright

OUT = Path(__file__).parent

ICONS = [
    '<rect width="24" height="24" rx="6.500" fill="#fff" stroke="none"/><rect x="4" y="6" width="16" height="12" rx="2.500" fill="#0f0f11" stroke="none"/><path d="M7.500 14.500v-2M11 14.500v-5M14.500 14.500v-3.500" stroke="#ff6b35"/>',  # Logo
    '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.500 2"/>',  # Clock
    '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8.500 20.500h7M12 16v4.500"/>',  # Monitor
    '<circle cx="6.500" cy="17.500" r="3"/><circle cx="17.500" cy="15.500" r="3"/><path d="M9.500 17.500V6l11-2v11.500"/>',  # Music
    '<path d="M7 7h10c3 0 4 3 4.500 7 .4 4-2.700 5-4.500 2.500L15.500 14.500h-7L7 16.500C5.200 19 2.100 18 2.500 14 3 10 4 7 7 7zM8 9.500v3M6.500 11h3M16 11h.1"/>',  # Gamepad
    '<path d="M5 20v-5M12 20V10M19 20V4"/>',  # Signal
    '<path d="M14 3H6.500A1.500 1.500 0 0 0 5 4.500v15A1.500 1.500 0 0 0 6.500 21h11a1.500 1.500 0 0 0 1.500-1.500V8zM14 3v5h5"/>',  # Page
    '<path d="M12 5v14M5 12h14"/>',  # Plus
    '<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" fill="#fff" stroke="none"/>',  # Windows
    '<path d="M4 7h9M19 7h1M4 17h1M11 17h9"/><circle cx="16" cy="7" r="3"/><circle cx="8" cy="17" r="3"/>',  # Gear
    '<path d="M4 5h16v14H4zM8 9.500h8M8 14.500h5"/>',  # Log
    '<path d="M7 18.500a4.500 4.500 0 1 1 .8-8.900 5.500 5.500 0 0 1 10.500 1.600A3.700 3.700 0 0 1 17.500 18.500z"/>',  # Cloud
    '<path d="M20 9A8.500 8.500 0 0 0 4.500 8M4 15a8.500 8.500 0 0 0 15.500 1M20.500 3.500V9H15M3.500 20.500V15H9"/>',  # Refresh
    '<circle cx="12" cy="12" r="4"/><path d="M12 2.500v2M12 19.500v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M18.700 5.300l-1.400 1.400M6.700 17.300l-1.400 1.400"/>',  # Sun
    '<path d="M6 15l6-6 6 6"/>',  # Up
    '<path d="M6 9l6 6 6-6"/>',  # Down
    '<path d="M6 5v14M19 5v14L9.500 12z" fill="#fff"/>',  # Previous
    '<path d="M7.500 5v14L19 12z" fill="#fff"/>',  # Play
    '<path d="M8 5v14M16 5v14" stroke-width="4"/>',  # Pause
    '<path d="M18 5v14M5 5v14l9.500-7z" fill="#fff"/>',  # Next
    '<rect x="5" y="11" width="14" height="9.500" rx="2"/><path d="M8 11V7.500a4 4 0 0 1 8 0V11"/>',  # Pin
    '<path d="M5 12.500l5 5L19.500 7"/>',  # Check
    '<path d="M5 12h14" stroke-width="1.600"/>',  # Minimize
    '<rect x="5" y="5" width="14" height="14" rx="2" stroke-width="1.600"/>',  # Maximize
    '<path d="M5.500 5.500l13 13M18.500 5.500l-13 13" stroke-width="1.600"/>',  # Close
    '<path d="M4 6.500h16M9 6V3.500h6V6M6 6.500l1 14h10l1-14M10 10.500v6M14 10.500v6"/>',  # Trash
    '<path d="M7 4h10v6a5 5 0 0 1-10 0zM12 15v5M8 20h8M7 6H3.500c0 3.500 1.500 5 3.800 5M17 6h3.500c0 3.500-1.500 5-3.800 5"/>',  # Trophy
    '<path d="M5 21V4h14.500v10.500H5M5 9.200h14.500M12.200 4v10.500"/>',  # Chequered flag
    '<path d="M12 2.500l2 3v5l8 4.500v2l-8-2.500v4l2.500 2v1.500L12 21l-4.500 1v-1.500l2.500-2v-4L2 17v-2l8-4.500v-5z" fill="#fff" stroke="none"/>',  # Plane
]

LINE = 'fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'
cells = "".join(f'<svg viewBox="-4 -4 32 32" {LINE}>{i}</svg>' for i in ICONS)
icons = f'<style>body{{margin:0;width:768px;display:grid;grid-template-columns:repeat(8,96px)}}svg{{width:96px;height:96px;display:block}}</style>{cells}'

with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome")
    page = browser.new_page(viewport={"width": 768, "height": 384})
    page.set_content(icons)
    page.screenshot(path=OUT / "icons.png", omit_background=True)
    browser.close()
