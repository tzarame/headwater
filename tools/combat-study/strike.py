"""How far the crowbar reaches: docs/behaviour/weapons.md, 4.4. What the maps lay under the feet of the player, how low the things on the floor are, and
what our rule and the old one do with them. Holds no game data.

python3 -P tools/combat-study/strike.py "<folder that holds hl2>"      15 seconds
"""
import collections
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study", "physics-study")]
from bodies import turn  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from pieces import around, breaks, path_of  # noqa: E402
from waters import CELL, Columns  # noqa: E402

EYES, BODY, TALL, HALF, FAR, MORE = 64, 16, 72, 8, 56, 20  # height of the eyes, half of the player's width, the height of the body, half of the box of the blow, reach ahead, what is added straight down


def reach(down, more=MORE):
    """length of the ray; `down`: how far down one looks, the sine of the angle"""
    return FAR + more * max(0, down) ** 2


def farthest(depth, more=MORE):
    """how far ahead of the middle of the player the blow touches a flat thing that lies `depth` under the eyes and at which he looks; None: never"""
    best = None
    for step in range(1, 901):
        angle = math.radians(step / 10)
        if math.sin(angle) * reach(math.sin(angle), more) + HALF >= depth and best is None:
            best = depth / math.tan(angle)
    return best


def world(columns, x, y):
    """(bottom, top) of everything solid of the map itself in the column of a point"""
    return [(low, high) for low, high, kind, *_ in columns.cuts(((x - CELL / 2) / CELL, (y - CELL / 2) / CELL)) if kind != "water"]


def floor_under(columns, x, y, z, down=100):
    """top of the map under a point, or None"""
    return max((high for _, high in world(columns, x, y) if z - down < high <= z), default=None)


def underfoot(game, maps):
    """flat walls that break, with room to stand on them: how much higher the floor beside them is, None at the bottom of a shaft"""
    rows, columns = [], {}
    for name, (m, entities) in maps.items():
        boxes = []
        for i, e in enumerate(entities):
            if e.kind in ("func_breakable", "func_breakable_surf", "func_physbox", "func_brush", "func_wall") and e.keys.get("model", "").startswith("*"):
                v, at = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:])), e.point() if "origin" in e.keys else (0, 0, 0)
                boxes.append((i, e, [a + at[k % 3] for k, a in enumerate(v)]))
        for i, e, b in boxes:
            top, x, y = b[5], (b[0] + b[3]) / 2, (b[1] + b[4]) / 2
            if not e.kind.startswith("func_breakable") or b[5] - b[2] > 12 or min(b[3] - b[0], b[4] - b[1]) < 24:
                continue
            c = columns[name] = columns.get(name) or Columns(game, name)
            if any(low < top + TALL and high > top + 2 for low, high in world(c, x, y)):
                continue
            beside, closed = [], 0
            for px, py in ((b[0] - 12, y), (b[3] + 12, y), (x, b[1] - 12), (x, b[4] + 12)):
                found = [f for f in [floor_under(c, px, py, top + 40)] if f is not None] + [o[5] for _, _, o in boxes if o is not b and o[0] < px < o[3] and o[1] < py < o[4] and o[5] <= top + 40]
                if found and -18 <= round(max(found) - top) <= 40:
                    beside.append(round(max(found) - top))
                closed += any(low < top + 36 < high for low, high in world(c, px + (x - px) * 10 / abs(x - px) if px != x else px, py + (y - py) * 10 / abs(y - py) if py != y else py))  # two away from the edge
            if beside or closed == 4:
                rows.append((name, i, e, b, max(beside, default=None)))
    return rows, columns


def low_things(game, maps, columns):
    """height over the floor of the top of every loose thing that breaks into pieces of its own, on these maps"""
    broken, heights = breaks(game), []
    for name, c in columns.items():
        for e in maps[name][1]:
            path = path_of(e.keys.get("model", ""))
            if not e.kind.startswith("prop_physics") or path not in broken:
                continue
            b, axes, at = around(game, path), turn(e.keys.get("angles", "0 0 0").split()), e.point()
            corners = [(b[i], b[j + 1], b[k + 2]) for i in (0, 3) for j in (0, 3) for k in (0, 3)]
            tops = [sum(axes[2][k] * c[k] for k in range(3)) for c in corners]
            floor = floor_under(c, at[0], at[1], at[2] + 4)
            if floor is not None and -4 < at[2] + min(tops) - floor < 4:  # it lies on the floor, not on a shelf
                heights.append(at[2] + max(tops) - floor)
    return heights


def main(root):
    # Ahead the blow stays as long as the arm, whatever the angle: nobody who stands is hit from farther than before
    assert max(reach(math.sin(a / 100)) * math.cos(a / 100) for a in range(157)) == FAR
    assert max(reach(math.sin(a / 100), FAR / 2 + 1) * math.cos(a / 100) for a in range(157)) > FAR  # more than half of it straight down would
    assert farthest(EYES, 0) < 1
    print("depth under the eyes: farthest place ahead of the middle of the player, by what is added straight down")
    for more in (0, 8, 16, MORE, 24):
        print("  +%-2d %s" % (more, {EYES - h: None if farthest(EYES - h, more) is None else round(farthest(EYES - h, more)) for h in (24, 16, 10, 4, 0, -4, -16)}))
    game = Game(root)
    maps = {n: v for n, v in load(game).items() if n[:3] in ("d1_", "d2_", "d3_") and not n.endswith("camera")}
    rows, columns = underfoot(game, maps)
    print("one can stand on %d flat things that break; the floor beside is higher by %s" % (len(rows), sorted(collections.Counter(max(0, r[4]) for r in rows if r[4] is not None).items())))
    print("  at the bottom of a shaft:", [(r[0], r[1], [round(v) for v in r[3]]) for r in rows if r[4] is None])
    print("  of them not told to break by anybody, health not 0:", collections.Counter(r[0] for r in rows if float(r[2].keys.get("health") or 0) > 0 and not any(o[1].lower() == r[2].name and o[2].lower() == "break" for e in maps[r[0]][1] for o in e.out if r[2].name)))
    grate = next(r for r in rows if r[:2] == ("d1_canals_03", 929))
    b, down = grate[3], EYES / math.hypot(EYES, (grate[3][3] - grate[3][0]) / 2)
    assert grate[4] is None and b[5] == -960 and reach(down) * down >= EYES > reach(1, 0)  # the ray itself comes to the far edge from the middle of the shaft
    assert farthest(EYES + 16) > BODY  # a pane 16 lower than the floor beside it, from its edge
    print("  the ray comes to the far edge of #929, %g ahead, if at least %.1f is added" % ((b[3] - b[0]) / 2, (EYES / down - FAR) / down**2))
    heights = low_things(game, maps, columns)
    print("things that break and lie on the floor of these %d maps: %d, top not higher than 2: %d, 4: %d, 8: %d, 16: %d" % (len(columns), len(heights), *(sum(h <= t + 0.5 for h in heights) for t in (2, 4, 8, 16))))


if __name__ == "__main__":
    main(*sys.argv[1:])
