"""Live screens: which camera each shows, where they are, what switches them. docs/behaviour/screens.md. Holds no game data.

python3 -P tools/map-study/screens.py "<folder that holds hl2>" [map ...]      5 seconds; without a map one line for each
python3 -P tools/map-study/screens.py "<folder that holds hl2>" seen          20 seconds; from how far each screen is seen, and which two that show different cameras are seen from each other
"""
import collections
import itertools
import math
import os
import re
import statistics
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "combat-study")]
from check_maps import Game, load  # noqa: E402
from reasons import wall  # noqa: E402

U = struct.unpack_from
KINDS = "func_monitor", "point_camera", "info_camera_link"
PEOPLE = re.compile("npc_(?!bullseye|maker|enemyfinder|template_maker|launcher)")


def camera_materials(game):
    return {n[10:-4]: re.search(rb'"?\$basetexture"?\s+"?(_rt_\w+)', game.read(n), re.I)[1].decode() for n in game.index if n.endswith(".vmt") and re.search(rb'\$basetexture"?\s+"?_rt_camera', game.read(n), re.I)}


def faces(m, number, wanted):
    """[(material, middle, width, height, direction)] of the faces of a brush model that show a camera; width and height as they stand on a wall"""
    d, at, out = m.data, [m.lumps[i][0] for i in range(64)], []
    first, count = U("<2i", d, at[14] + 48 * number + 40)
    for f in range(first, first + count):
        plane, side = U("<HB", d, at[7] + 56 * f)
        edge, edges, info = U("<i2h", d, at[7] + 56 * f + 4)
        name, = U("<i", d, at[2] + 32 * U("<i", d, at[6] + 72 * info + 68)[0] + 12)
        start = at[43] + U("<i", d, at[44] + 4 * name)[0]
        material = d[start : d.find(b"\0", start)].decode("latin1").lower().replace("\\", "/")
        if material not in wanted:
            continue
        corners = []
        for k in range(edge, edge + edges):
            e, = U("<i", d, at[13] + 4 * k)
            corners.append(U("<3f", d, at[3] + 12 * U("<2H", d, at[12] + 4 * abs(e))[e < 0]))
        normal = [v * (-1 if side else 1) for v in U("<3f", d, at[1] + 20 * plane)]
        flat = math.hypot(*normal[:2])
        across = (-normal[1] / flat, normal[0] / flat, 0) if flat > 0.1 else (1, 0, 0)
        up = [normal[1] * across[2] - normal[2] * across[1], normal[2] * across[0] - normal[0] * across[2], normal[0] * across[1] - normal[1] * across[0]]
        size = [max(p) - min(p) for p in ([sum(a * b for a, b in zip(c, axis)) for c in corners] for axis in (across, up))]
        out.append((material, [sum(c[k] for c in corners) / len(corners) for k in range(3)], *size, normal))
    return out


def before(entities, camera):
    """who stands in the picture of a camera when the map starts, nearest first"""
    x, y, z = camera.point()
    pitch, yaw = (math.radians(float(v)) for v in camera.keys.get("angles", "0 0 0").split()[:2])
    look = math.cos(pitch) * math.cos(yaw), math.cos(pitch) * math.sin(yaw), -math.sin(pitch)
    half = math.cos(math.radians(float(camera.keys.get("fov", 90)) / 2))
    seen = []
    for e in entities:
        if PEOPLE.match(e.kind) and "origin" in e.keys and not e.flags & 2048:
            way = [a - b for a, b in zip(e.point(), (x, y, z - 50))]
            far = math.hypot(*way)
            if 1 < far < 1500 and sum(a * b for a, b in zip(way, look)) / far > half:
                seen.append((round(far), e.name or e.kind))
    return sorted(seen)[:4]


def seen(maps, materials):
    for name, (m, entities) in sorted(maps.items()):
        nodes, found = [e.point() for e in entities if e.kind in ("info_node", "info_node_hint")], {}
        for e in entities:
            sides = [s for s in faces(m, int(e.keys["model"][1:]), materials) if s[2] * s[3] > 60] if e.kind == "func_monitor" and e.keys.get("model", "").startswith("*") else []
            if not sides:
                continue
            origin = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
            middle = [statistics.fmean(s[1][k] for s in sides) + origin[k] + 12 * sides[0][4][k] for k in range(3)]
            cameras = {e.keys.get("target", "").lower()} | {o[3].lower() for x in entities for o in x.out if o[1].lower() == e.name and o[2].lower() == "setcamera"}
            found.setdefault((e.name, *(round(v / 40) for v in middle)), (middle, max(s[3] for s in sides), cameras))
        for (screen, *_), (middle, high, _) in found.items():
            far = sorted(d for n in nodes if 20 < (d := math.dist(middle, n)) < 4000 and wall(m, middle, (n[0], n[1], n[2] + 60)) is None)
            print("%s %s: %.0f high, seen from %d nodes%s" % (name, screen, high, len(far), ", quarters %.0f %.0f %.0f" % tuple(far[len(far) * k // 4] for k in (1, 2, 3)) if far else ""))
        for (a, one), (b, other) in itertools.combinations(found.items(), 2):
            if a[0] != b[0] and one[2] != other[2] and math.dist(one[0], other[0]) < 3000 and wall(m, one[0], other[0]) is None:
                print("  %s: %s and %s show different cameras and are seen from each other, %.0f apart" % (name, a[0], b[0], math.dist(one[0], other[0])))


def main(root, *wanted):
    game = Game(root)
    materials, maps, total = camera_materials(game), load(game), collections.Counter()
    if wanted == ("seen",):
        return seen(maps, materials)
    for name in wanted or sorted(maps):
        m, entities = maps[name]
        found = {i: e for i, e in enumerate(entities) if e.kind in KINDS}
        shown = {i: faces(m, int(e.keys["model"][1:]), materials) for i, e in enumerate(entities) if re.fullmatch(r"\*\d+", e.keys.get("model", ""))}
        world = faces(m, 0, materials)
        if not found and not world and not any(shown.values()):
            continue
        cameras = {e.name: e for e in found.values() if e.kind == "point_camera"}
        monitors = [i for i, e in found.items() if e.kind == "func_monitor"]
        orders = [(j, e, o) for j, e in enumerate(entities) for o in e.out if o[1].lower() in {f.name for f in found.values() if f.name} or o[1].lower() in KINDS]
        others = [i for i in shown if shown[i] and i not in monitors]
        total.update(monitors=len(monitors), cameras=sum(e.kind == "point_camera" for e in found.values()), orders=len(orders), others=len(others), world=len(world))
        on = [n for n, e in cameras.items() if not e.flags & 1]
        for _, _, o in orders:
            total[o[2]] += 1
        print("%s: %d monitors, %d cameras, on at first %d, %d orders, other entities with such faces %d, faces of the world %d" % (name, len(monitors), len(cameras), len(on), len(orders), len(others), len(world)))
        if not wanted:
            continue
        for i, e in found.items():
            if e.kind == "point_camera":
                print("  camera #%d %s at (%s) angles (%s) fov %s, %s%s; before it %s" % (i, e.name, " ".join("%.0f" % v for v in e.point()), e.keys.get("angles"), e.keys.get("fov"), "off" if e.flags & 1 else "ON", ", parent " + e.keys["parentname"] if e.keys.get("parentname") else "", before(entities, e)))
            elif e.kind == "info_camera_link":
                print("  link #%d %s: %s on %s" % (i, e.name, e.keys.get("pointcamera"), e.keys.get("target")))
        for i in monitors + others:
            e, sides = entities[i], shown[i]
            origin = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
            where = sorted({tuple(round(a + b) for a, b in zip(s[1], origin)) for s in sides})
            print("  %s #%d %s <- %s%s%s: %s" % (e.kind, i, e.name, e.keys.get("target"), ", hidden" if e.keys.get("startdisabled") == "1" else "", ", parent " + e.keys["parentname"] if e.keys.get("parentname") else "", "; ".join("%dx%d of %s" % (round(w), round(h), "+".join(sorted(s[0].rsplit("/", 1)[-1] for s in sides if round(s[2]) == round(w) and round(s[3]) == round(h)))) for w, h in sorted({(round(s[2]), round(s[3])) for s in sides}, reverse=True)[:3])), where[:1], "to", where[-1:])
        for j, e, o in orders:
            print("  order #%d %s %s: %s -> %s %s %s +%s" % (j, e.kind, e.name, *o[:5]))
    if not wanted:
        print("together:", dict(total))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(*sys.argv[1:])
