"""Draws plugins/35-fly/map.jpg: the land around Kristiansand, from height data and OpenStreetMap.

    python make_map.py <folder>    # keeps the downloads there; needs numpy and Pillow
"""
import json, math, sys, urllib.parse, urllib.request
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

WEST, EAST, SOUTH, NORTH = 6.4, 9.6, 57.5, 58.9  # the same numbers are in plugins/35-fly/index.html
WIDTH, HEIGHT = 1412, 1170  # two pixels for each on the display
ZOOM = 9
OUT = Path(__file__).parent.parent / 'plugins/35-fly/map.jpg'
cache = Path(sys.argv[1])


def fetch(name, url, data=None):
    path = cache / name
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        ask = urllib.request.Request(url, data, {'User-Agent': 'esp-skjerm-map-build'})
        path.write_bytes(urllib.request.urlopen(ask, timeout=120).read())
    return path


def osm(name, query):
    query = f'[out:json][timeout:90];{query.replace("BOX", f"({SOUTH},{WEST},{NORTH},{EAST})")};out geom;'
    data = urllib.parse.urlencode({'data': query}).encode()
    return json.loads(fetch(f'osm/{name}.json', 'https://overpass-api.de/api/interpreter', data).read_text(encoding='utf8'))['elements']


def tile(lon, lat):
    n = 2 ** ZOOM
    return (lon + 180) / 360 * n, (1 - np.arcsinh(np.tan(np.radians(lat))) / math.pi) / 2 * n


# Metres above the sea for every pixel.
(x0, y0), (x1, y1) = tile(WEST, NORTH), tile(EAST, SOUTH)
left, top, across, down = int(x0), int(y0), int(x1) - int(x0) + 1, int(y1) - int(y0) + 1
mosaic = np.zeros((down * 256, across * 256))
for x in range(across):
    for y in range(down):
        url = f'https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{ZOOM}/{left + x}/{top + y}.png'
        rgb = np.asarray(Image.open(fetch(f'terr/{left + x}_{top + y}.png', url)).convert('RGB')).astype(float)
        mosaic[y * 256:y * 256 + 256, x * 256:x * 256 + 256] = rgb[..., 0] * 256 + rgb[..., 1] + rgb[..., 2] / 256 - 32768
tx, ty = tile(np.linspace(WEST, EAST, WIDTH), np.linspace(NORTH, SOUTH, HEIGHT))
px, py = np.meshgrid((tx - left) * 256 - .5, (ty - top) * 256 - .5)
ix, iy = px.astype(int), py.astype(int)
fx, fy = px - ix, py - iy
high = (mosaic[iy, ix] * (1 - fx) + mosaic[iy, ix + 1] * fx) * (1 - fy) + (mosaic[iy + 1, ix] * (1 - fx) + mosaic[iy + 1, ix + 1] * fx) * fy


def ramp(value, stops):
    at, colours = zip(*stops)
    return np.stack([np.interp(value, at, [c[i] for c in colours]) for i in range(3)], -1)


land = ramp(high, [(0, (42, 86, 62)), (150, (54, 96, 66)), (400, (84, 98, 68)), (800, (122, 112, 86)), (1300, (164, 158, 146))])
sea = ramp(high, [(-600, (7, 18, 44)), (-200, (10, 30, 62)), (-40, (22, 64, 108)), (0, (48, 110, 156))])
gy, gx = np.gradient(high, 133)  # metres for each pixel
light = np.clip(1 + 2.6 * (gx + gy), .55, 1.5)[..., None]  # from the north-west
point = lambda p: ((p['lon'] - WEST) / (EAST - WEST) * WIDTH, (NORTH - p['lat']) / (NORTH - SOUTH) * HEIGHT)
# The heights are too coarse for the fjords: the sea is what can be reached from the south-west corner without crossing the coast.
coast = Image.new('L', (WIDTH * 2, HEIGHT * 2))
for element in osm('coast', 'way[natural=coastline]BOX'):
    ImageDraw.Draw(coast).line([(x * 2, y * 2) for x, y in map(point, element['geometry'])], 255, 1)
ImageDraw.floodfill(coast, (0, HEIGHT * 2 - 1), 128)
wet = np.asarray(coast.point(lambda v: 255 * (v == 128)).resize((WIDTH, HEIGHT), Image.BOX))[..., None] / 255
picture = Image.fromarray((land * light * (1 - wet) + sea * wet).clip(0, 255).astype('uint8'))

draw = ImageDraw.Draw(picture)


def rings(element):
    """Whole rings; the outline of a big lake comes in pieces."""
    if element['type'] == 'way':
        return [[point(p) for p in element['geometry']]]
    parts = [[point(p) for p in m['geometry']] for m in element['members'] if m.get('role') == 'outer' and m.get('geometry')]
    done = []
    while parts:
        ring = parts.pop()
        while ring[0] != ring[-1]:
            piece = next((p for p in parts if ring[-1] in (p[0], p[-1])), None)
            if not piece:
                break
            parts.remove(piece)
            ring += piece if piece[0] == ring[-1] else piece[::-1]
        if ring[0] == ring[-1]:
            done.append(ring)
    return done


def area(ring):
    return abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:]))) / 2


for element in osm('lakes', '(way[natural=water](if:length()>5000)BOX;relation[natural=water]BOX;)'):
    for ring in rings(element):
        if area(ring) > 25:
            draw.polygon(ring, (48, 110, 156))
for element in osm('roads', "way[highway~'^(motorway|trunk)$']BOX"):
    draw.line([point(p) for p in element['geometry']], (214, 176, 112), 4, 'curve')

picture.save(OUT, quality=88)
print(OUT, OUT.stat().st_size, 'bytes')
