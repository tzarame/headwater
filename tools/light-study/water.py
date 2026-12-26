"""Water of the game: its materials, its waves, and what the sharp picture of chapter 4 shows. docs/formats/materials.md, 9.1. Holds no game data.

python3 -P tools/light-study/water.py "<folder that holds hl2>" [materials] [waves] [picture]      15 seconds
"""
import collections
import math
import os
import re
import statistics
import struct
import sys

sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from gamefiles import Game, Map, clean  # noqa: E402

U = struct.unpack_from
KEYS = "$reflectamount $refractamount $fogstart $fogend $reflectentities $scale".split()
# the picture of chapter 4: place of the eyes, yaw, pitch down, roll in degrees, distance of the screen in pixels; found by a barn and two posts of d1_canals_06
EYES, YAW, PITCH, ROLL, FAR, WIDE, HIGH = (6229.31, 8333.6, -384.67), -131.65, 1.23, -1.75, 828.56, 2048, 1024
WATER, POST = -480, (5918.3, 8152, -486.6)  # the nearer post, props_docks/channelmarker01b: from 45.5 under its place to 117.9 above
BESIDE = [*range(1200, 1245), *range(1370, 1410)]


def words(text):
    return re.sub(r"//[^\n]*", "", text)


def faces(game):
    """(map, name of the material without the copy of the map, its text, units that one picture takes, how many)"""
    for path in game.maps():
        m = Map(game, path)
        if not m.data:
            continue
        d, at = m.data, lambda n: m.lumps[n][0]
        known, packed = {}, {clean(n): bytes(d[a : a + s]).decode("latin1") for n, (_, _, _, s, a) in m.packed().items() if n.endswith(".vmt")}
        for info, count in collections.Counter(U("<h", d, at(7) + 56 * f + 10)[0] for f in range(m.lumps[7][1] // 56)).items():
            if info < 0:
                continue
            row = at(6) + 72 * info
            data = U("<i", d, row + 68)[0]
            if data not in known:
                name = at(43) + U("<i", d, at(44) + 4 * U("<i", d, at(2) + 32 * data + 12)[0])[0]
                name, text = d[name : d.find(b"\0", name)].decode("latin1").lower(), ""
                while "water" in name:  # every Water of the game has it in its name
                    full = clean("materials/%s.vmt" % name)
                    text = words(packed[full] if full in packed else (game.read(full) or b"").decode("latin1"))
                    more = re.search(r'(?is)^\s*"?patch\b.*?"?include"?\s+"([^"]+)', text)
                    if not more:
                        break
                    name = clean(more[1])[10:-4]
                known[data] = name, text
            name, text = known[data]
            if re.match(r'(?i)\s*"?water"?\s', text):
                yield path[5:-4], name, text, U("<i", d, at(2) + 32 * data + 16)[0] / math.hypot(*U("<3f", d, row)), count


def value(text, key):
    """the last one wins: blocks for a better card stand after the common keys or hold the only one"""
    better = re.search(r'(?is)">=dx90"\s*\{(.*?)\}', text)
    plain = re.sub(r'(?is)"(?:water_dx\w+|<dx90)"\s*\{.*?\}', "", text)
    for part in (better[1] if better else "", plain):
        found = re.findall(r'(?i)"?%s"?\s+"?([^"\s]+)' % re.escape(key), part)
        if found:
            return found[0]


def materials(game):
    rows, texts = collections.defaultdict(collections.Counter), {}
    for _, name, text, units, count in faces(game):
        rows[name][round(units)] += count
        texts[name] = text
    total = sum(sum(c.values()) for c in rows.values())
    print("  %d faces, %d materials" % (total, len(rows)))
    for name, units in sorted(rows.items(), key=lambda r: -sum(r[1].values())):
        proxies = re.findall(r'(?i)(?:framerate|scrollrate|scrollangle)"?\s+"?([-\d.]+)', texts[name])
        print("  %5d %-42s %s units %s, frames and shift %s" % (sum(units.values()), name, {k[1:]: value(texts[name], k) for k in KEYS}, dict(units.most_common(2)), proxies))
    assert total == 12684 and len(rows) == 27 and value(texts["nature/water_canals_water2"], "$refractamount") == "2.1"


def waves(game):
    for name in "dev/water_normal", "nature/water_coast01_normal":
        d = game.read("materials/%s.vtf" % name)
        w, h, frames, kind = *U("<HH", d, 16), U("<H", d, 24)[0], U("<i", d, 52)[0]
        assert (w, h, kind) == (256, 256, 12)
        end, alphas = len(d), []
        for level in range(6):
            size = (w >> level) * (h >> level) * 4 * frames
            part = d[end - size : end]
            end -= size
            alphas.append(max(part[3::4]))
            if level == 1:
                x, y = ([v / 127.5 - 1 for v in part[k::4]] for k in (2, 1))
                print("  %s: %d frames, slopes %.3f and %.3f in the middle, %.2f at most" % (name, frames, *(math.sqrt(statistics.fmean(v * v for v in s)) for s in (x, y)), max(map(abs, x + y))))
        print("  its alpha on the levels:", alphas)
        assert alphas == [255, 127, 63, 31, 15, 7]


def place(p):
    """point of the picture for a point of the map"""
    a, b, c = map(math.radians, (YAW, PITCH, ROLL))
    ahead = math.cos(a) * math.cos(b), math.sin(a) * math.cos(b), -math.sin(b)
    right = math.sin(a), -math.cos(a), 0
    up = right[1] * ahead[2], -right[0] * ahead[2], right[0] * ahead[1] - right[1] * ahead[0]
    way = [v - e for v, e in zip(p, EYES)]
    deep, x, y = (sum(v * w for v, w in zip(way, axis)) for axis in (ahead, right, up))
    x, y = x / deep * FAR, -y / deep * FAR
    return WIDE / 2 + x * math.cos(c) - y * math.sin(c), HIGH / 2 + x * math.sin(c) + y * math.cos(c)


def picture(game):
    """how the sunken part of the post fades, and that no mirror of it goes on below"""
    d = game.read("materials/gamepadui/chapter4.vtf")
    assert U("<HH", d, 16) == (WIDE, HIGH) and U("<i", d, 52)[0] == 13
    start = len(d) - WIDE * HIGH // 2

    def grey(x, y):
        a, b, bits = U("<HHI", d, start + (y // 4 * (WIDE // 4) + x // 4) * 8)
        one, two = ([(c >> 11) / 31, (c >> 5 & 63) / 63, (c & 31) / 31] for c in (a, b))
        share = (0, 1, 1 / 3, 2 / 3)[bits >> 2 * (y % 4 * 4 + x % 4) & 3]
        return 85 * sum(p + (q - p) * share for p, q in zip(one, two))

    top, bottom, mirror = (place((*POST[:2], z))[1] for z in (WATER, POST[2] - 45.5, 2 * WATER - POST[2] - 117.9))
    print("  the post goes under at the row %.0f, ends at %.0f, its mirror would end at %.0f" % (top, bottom, mirror))
    rows = []
    for low, high in zip(range(720, 846, 18), range(738, 864, 18)):
        dark = statistics.fmean(statistics.median(grey(x, y) for x in BESIDE) - statistics.fmean(grey(x, y) for x in range(1286, 1316)) for y in range(low, high))
        deep = (WATER - POST[2] + 45.5) * ((low + high) / 2 - top) / (bottom - top)
        rows.append(dark)
        print("  rows %d-%d, about %3.0f under: darker than the water beside by %.1f" % (low, high, deep, dark))
    assert abs(bottom - 840) < 2 and rows[0] > 15 and rows[-1] < 3


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    one = Game(sys.argv[1])
    for part in (materials, waves, picture):
        if len(sys.argv) == 2 or part.__name__ in sys.argv[2:]:
            print("==", part.__name__)
            part(one)
