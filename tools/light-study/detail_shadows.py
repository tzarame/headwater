"""Do walls that stand in empty leaves (detail brushes) stop the light of lamps? docs/formats/bsp-v20.md, section 12.3. Holds no game data.

python3 -P tools/light-study/detail_shadows.py "<folder that contains hl2>" [map …]

The baked light of a style that one lamp alone has is compared with the light worked out from its record, once where nothing is in the way,
once where only a brush in empty leaves is.
"""
import math
import os
import statistics
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from check_light import POINT, SPOT, blocked, dot, lamps  # noqa: E402
from gamefiles import Game, Map  # noqa: E402

U = struct.unpack_from


def walls(m):
    """Solid brushes of the world that no leaf counts as solid: [(planes, contents)]"""
    d, at = m.data, lambda lump: m.lumps[lump][0]
    seen, todo = {}, [U("<i", d, at(14) + 36)[0]]
    while todo:
        node = todo.pop()
        if node >= 0:
            todo += U("<2i", d, at(5) + 32 * node + 4)
            continue
        leaf = at(10) + 32 * (-1 - node)
        first, count = U("<2H", d, leaf + 24)
        for b in U("<%dH" % count, d, at(17) + 2 * first):
            seen[b] = seen.get(b, True) and not U("<i", d, leaf)[0] & 1
    out = []
    for b in sorted(b for b, empty in seen.items() if empty):
        side, sides, contents = U("<3i", d, at(18) + 12 * b)
        if contents & 1:
            out.append([U("<4f", d, at(1) + 20 * U("<H", d, at(19) + 8 * s)[0]) for s in range(side, side + sides)])
    return out


def crosses(planes, a, b):
    """Does the way from a to b go through the brush for more than a hair"""
    start, end = 0.0, 1.0
    for x, y, z, far in planes:
        p, q = x * a[0] + y * a[1] + z * a[2] - far, x * b[0] + y * b[1] + z * b[2] - far
        if p > 0 and q > 0:
            return False
        if p > 0:
            start = max(start, p / (p - q))
        elif q > 0:
            end = min(end, p / (p - q))
        if start >= end:
            return False
    return (end - start) * math.dist(a, b) > 0.5


def samples(m, out=None):
    """(baked / worked out, is there a brush in empty leaves in the way) for every tenth sample that no solid leaf shades"""
    d, at, alone = m.data, lambda lump: m.lumps[lump][0], {}
    for l in lamps(m):
        alone.setdefault(l.style, []).append(l)
    alone = {s: l[0] for s, l in alone.items() if s and len(l) == 1 and l[0].kind in (POINT, SPOT)}
    brushes, out = walls(m) if alone else [], [] if out is None else out
    for face in range(m.lumps[7][1] // 56 if alone else 0):
        plane, _, _, _, _, info, bent, _, *styles, light, _, s0, t0, w, h = U("<HBBihhhh4Bif4i", d, at(7) + 56 * face)
        style = next((s for s in styles if s in alone), None)
        if style is None or bent >= 0:
            continue
        *n, far = U("<4f", d, at(1) + 20 * plane)
        v = U("<16f2i", d, at(6) + 72 * info)
        (*s_way, s_add), (*t_way, t_add), lamp = v[8:12], v[12:16], alone[style]
        if abs(dot(s_way, t_way)) > 1e-4 or dot(s_way, s_way) == 0:
            continue
        maps = 4 if v[16] & 0x800 else 1
        for k in range(5, (w + 1) * (h + 1), 10):
            s, t = k % (w + 1), k // (w + 1)
            if not (0 < s < w and 0 < t < h):
                continue
            base = [n[x] * far for x in range(3)]
            ds, dt = (s + s0 - s_add - dot(s_way, base)) / dot(s_way, s_way), (t + t0 - t_add - dot(t_way, base)) / dot(t_way, t_way)
            point = [base[x] + ds * s_way[x] + dt * t_way[x] for x in range(3)]
            # the ways of the light map may lean out of the plane
            lean = dot(n, point) - far
            point = [point[x] - (lean - 1) * n[x] for x in range(3)]
            way, share = lamp.light(point)
            want = 255 * share * dot(way, n) * sum(lamp.color)
            if want < 3 or blocked(m, point, list(lamp.place)):
                continue
            q = at(8) + light + 4 * (styles.index(style) * maps * (w + 1) * (h + 1) + k)
            r, g, b, power = U("<3Bb", d, q)
            out.append(((r + g + b) * 2.0**power / want, any(crosses(p, point, lamp.place) for p in brushes)))
    return out, len(brushes)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    cube = [(1, 0, 0, 1), (-1, 0, 0, 1), (0, 1, 0, 1), (0, -1, 0, 1), (0, 0, 1, 1), (0, 0, -1, 1)]
    assert crosses(cube, (-5, 0, 0), (5, 0, 0)) and not crosses(cube, (-5, 2, 0), (5, 2, 0)) and not crosses(cube, (-5, 0, 0), (-2, 0, 0))
    game, found, maps, total = Game(sys.argv[1]), [], 0, 0
    for path in ["maps/%s.bsp" % a for a in sys.argv[2:]] or game.maps():
        m = Map(game, path)
        if m.version == 20:
            got, brushes = samples(m)
            found, maps, total = found + got, maps + bool(got), total + brushes
    for name, wall in (("nothing in the way", False), ("only a brush in empty leaves in the way", True)):
        v = [r for r, w in found if w == wall]
        print("%-42s samples %6d, baked / worked out: quartiles %s, dark (below 0.1) %.0f%%" % (name, len(v), ["%.2f" % q for q in statistics.quantiles(v)] if len(v) > 1 else "", 100 * sum(r < 0.1 for r in v) / max(len(v), 1)))
    print("maps %d, solid brushes in empty leaves %d" % (maps, total))
