"""Repeats the counts about lamps of docs/formats/bsp-v20.md, section 12, on an installed game. Holds no game data.

python3 -P tools/light-study/check_light.py "<folder that contains hl2>"
"""
import math
import multiprocessing
import os
import re
import statistics
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study"))
from gamefiles import Game, Map  # noqa: E402

POINT, SPOT, SUN, SKY = 1, 2, 3, 5
AXES = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def mix(a, b, t):
    return [p + (q - p) * t for p, q in zip(a, b)]


class Lamp:
    def __init__(self, d, at):
        v = struct.unpack_from("<9f3i7f3i", d, at)
        self.place, self.color, self.look = v[0:3], v[3:6], v[6:9]
        self.kind, self.style = v[10], v[11]
        self.inner, self.outer, self.power, self.radius = v[12:16]
        self.fall, self.weak = v[16:19], v[19] & 1

    def light(self, point):
        """Direction to the lamp and the light on a surface that faces it, without shadows"""
        way = [a - b for a, b in zip(self.place, point)]
        r = max(math.sqrt(dot(way, way)), 1)
        way = [a / r for a in way]
        if self.kind == 0:
            return way, max(0, -dot(way, self.look)) / r**2
        share = 1 / (self.fall[0] + self.fall[1] * r + self.fall[2] * r * r)
        if self.kind == SPOT:
            c = -dot(way, self.look)
            edge = min(1, max(0, (c - self.outer) / max(self.inner - self.outer, 1e-6)))
            share *= max(0, c) * edge ** (self.power or 1) if edge > 0 else 0
        return way, share


def lamps(m, lump=15):
    start, length = m.lumps[lump][:2]
    assert length % 88 == 0
    return [Lamp(m.data, start + 88 * i) for i in range(length // 88)]


def blocked(m, a, b):
    """Does the way from a to b pass a solid leaf"""
    d, (planes, nodes, leaves, models) = m.data, (m.lumps[i][0] for i in (1, 5, 10, 14))
    todo = [(struct.unpack_from("<i", d, models + 36)[0], a, b)]
    while todo:
        node, a, b = todo.pop()
        while node >= 0:
            plane, front, back = struct.unpack_from("<3i", d, nodes + 32 * node)
            *n, far = struct.unpack_from("<4f", d, planes + 20 * plane)
            p, q = dot(n, a) - far, dot(n, b) - far
            if (p >= 0) == (q >= 0):
                node = front if p >= 0 else back
                continue
            middle = mix(a, b, p / (p - q))
            todo.append((back if p >= 0 else front, middle, b))
            node, b = front if p >= 0 else back, middle
        if struct.unpack_from("<i", d, leaves + 32 * (-1 - node))[0] & 1 and math.dist(a, b) > 0.05:
            return True
    return False


def keys(m):
    """Lamps of the text against the records: found, power as the keys say"""
    found = right = total = 0
    free = [l for l in lamps(m) if l.kind in (POINT, SPOT)]
    for e in m.entities():
        if e.get("classname") not in ("light", "light_spot"):
            continue
        total += 1
        place = [float(v) for v in e["origin"].split()]
        here = [l for l in free if math.dist(l.place, place) < 1]
        found += bool(here)
        numbers = [float(v) for v in re.findall(r"-?[\d.]+", e["_light"])]
        if len(numbers) != 4:
            right += bool(here)
            continue
        for l in here:
            whole = l.fall[0] + 100 * l.fall[1] + 10000 * l.fall[2]
            want = [(c / 255) ** 2.2 * numbers[3] / 255 * whole for c in numbers[:3]]
            if all(abs(a - b) <= 0.01 * max(want) + 1e-3 for a, b in zip(want, l.color)):
                right += 1
                break
    return total, found, right


def styled(m):
    """Baked light of a style that only one lamp has, divided by 255 times the light worked out from its record"""
    d, out = m.data, []
    start = lambda lump: m.lumps[lump][0]
    alone = {}
    for l in lamps(m):
        alone.setdefault(l.style, []).append(l)
    alone = {s: l[0] for s, l in alone.items() if s and len(l) == 1 and l[0].kind in (POINT, SPOT)}
    for face in range(m.lumps[7][1] // 56 if alone else 0):
        plane, _, _, edge, edges, info, bent, _, *styles, light, _, s0, t0, w, h = struct.unpack_from("<HBBihhhh4Bif4i", d, start(7) + 56 * face)
        style = next((s for s in styles if s in alone), None)
        if style is None or bent >= 0:
            continue
        *n, far = struct.unpack_from("<4f", d, start(1) + 20 * plane)
        *_, a, b, c, e, f, g, k, i, flags, _ = struct.unpack_from("<16f2i", d, start(6) + 72 * info)
        corners = []
        for q in struct.unpack_from("<%di" % edges, d, start(13) + 4 * edge):
            corners.append(struct.unpack_from("<3f", d, start(3) + 12 * struct.unpack_from("<2H", d, start(12) + 4 * abs(q))[q < 0]))
        # the middle of the face, moved to the nearest whole sample
        middle = [sum(p[x] for p in corners) / edges for x in range(3)]
        s, t = round(dot((a, b, c), middle) + e) - s0, round(dot((f, g, k), middle) + i) - t0
        ds, dt = s + s0 - dot((a, b, c), middle) - e, t + t0 - dot((f, g, k), middle) - i
        if not (0 <= s <= w and 0 <= t <= h) or abs(dot((a, b, c), (f, g, k))) > 1e-4:
            continue
        point = [middle[x] + ds * (a, b, c)[x] / dot((a, b, c), (a, b, c)) + dt * (f, g, k)[x] / dot((f, g, k), (f, g, k)) + n[x] for x in range(3)]
        way, share = alone[style].light(point)
        want = 255 * share * dot(way, n) * sum(alone[style].color)
        if want < 3 or blocked(m, point, list(alone[style].place)):
            continue
        maps = 4 if flags & 0x800 else 1
        at = start(8) + light + 4 * ((styles.index(style) * maps) * (w + 1) * (h + 1) + t * (w + 1) + s)
        r, g_, b_, power = struct.unpack_from("<3Bb", d, at)
        out.append((r + g_ + b_) * 2.0**power / want)
    return out


def cubes(m, step=40):
    """Sides of the ambient cubes where one kind of lamp matters: how much of its direct light they hold"""
    d, out = m.data, {"point and spot": [], "bright surface": [], "weak surface": []}
    all_ = [l for l in lamps(m) if not l.style and l.kind in (0, POINT, SPOT)]
    for leaf in range(0, m.lumps[52][1] // 4):
        count, first = struct.unpack_from("<2H", d, m.lumps[52][0] + 4 * leaf)
        box = struct.unpack_from("<6h", d, m.lumps[10][0] + 32 * leaf + 8)
        for i in range(first + leaf % step, first + count, step):
            at = m.lumps[56][0] + 28 * i
            point = [box[k] + (box[k + 3] - box[k]) * d[at + 24 + k] / 255 for k in range(3)]
            sums = {k: [0] * 6 for k in out}
            for l in all_:
                way, share = l.light(point)
                power = share * sum(l.color)
                if power < 0.02 or blocked(m, point, [a + b * (l.kind == 0) for a, b in zip(l.place, l.look)]):
                    continue
                kind = "point and spot" if l.kind else "weak surface" if l.weak else "bright surface"
                for k, axis in enumerate(AXES):
                    sums[kind][k] += power * max(0, dot(axis, way))
            for k in range(6):
                r, g, b, power = struct.unpack_from("<3Bb", d, at + 4 * k)
                for kind in out:
                    if sums[kind][k] > 0.5 and sum(sums[x][k] for x in out) < 1.2 * sums[kind][k]:
                        out[kind].append((r + g + b) * 2.0**power / sums[kind][k])
    return out


def study(job):
    root, path = job
    m = Map(Game(root), path)
    if m.version != 20:
        return None
    weak = [(max(l.color), l.weak) for lump in (15, 54) for l in lamps(m, lump) if l.kind == 0]
    return keys(m), styled(m), cubes(m), weak


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    paths = Game(sys.argv[1]).maps()
    with multiprocessing.get_context("fork").Pool(2) as pool:
        found = [r for r in pool.imap_unordered(study, [(sys.argv[1], p) for p in paths]) if r]
    print("maps %d; lamps in the text %d, with a record %d, power as the keys say %d" % (len(found), *(sum(r[0][k] for r in found) for k in range(3))))
    ratio = [v for r in found for v in r[1]]
    print("named lamps: samples %d, baked / worked out: quartiles %s" % (len(ratio), ["%.3f" % v for v in statistics.quantiles(ratio)]))
    for kind in found[0][2]:
        v = [x for r in found for x in r[2][kind]]
        print("cube / direct light, %-15s sides %5d, median %.2f, holds it in %.0f%%" % (kind + ":", len(v), statistics.median(v), 100 * sum(x > 0.9 for x in v) / len(v)))
    weak = [w for r in found for w in r[3]]
    print("glowing surfaces %d: weak up to %.0f, bright from %.0f" % (len(weak), max(p for p, w in weak if w), min(p for p, w in weak if not w)))
