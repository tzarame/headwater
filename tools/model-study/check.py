"""Repeats the proofs of docs/formats/models.md on the bought game. Reads only.

python3 -P tools/model-study/check.py "<folder that contains hl2>"
"""
import math
import multiprocessing
import os
import re
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import model
from gamefiles import Game, Map, clean


def sub(a, b):
    return a[0] - b[0], a[1] - b[1], a[2] - b[2]


def cross(a, b):
    return a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def load(path):
    parts = [game.read(path[:-3] + kind) for kind in ("mdl", "vvd", "dx90.vtx")]
    return model.read_mdl(parts[0]), model.read_vvd(parts[1]), model.read_vtx(parts[2])


def check_model(path):
    r = Counter()
    mdl, vvd, vtx = load(path)
    r["sums of MDL, VVD and VTX equal", mdl["sum"] == vvd["sum"] == vtx["sum"]] += 1
    r["unexplained bytes in VTX", vtx["unknown"]] += 1
    meshes = [q for part in mdl["parts"] for variant in part for q in variant]
    r["counts of every level equal in MDL and VVD", all(sum(q["counts"][l] for q in meshes) == vvd["counts"][l] for l in range(8))] += 1
    v, size = vvd["vertices"], max(mdl["box"][k + 3] - mdl["box"][k] for k in range(3))
    r["vertices inside the box", all(mdl["box"][k] - 0.01 <= p[k] <= mdl["box"][k + 3] + 0.01 for p in v for k in range(3))] += 1
    for p in v:
        length = math.hypot(*p[3:6])
        r["normal", "unit" if abs(length - 1) < 0.01 else "zero" if length == 0 else "other"] += 1
    for p, (x, y, z, _) in zip(v, vvd["tangents"]):
        r["tangent perpendicular to the normal as stored", abs(dot(p[3:6], (x, y, z))) < 0.02] += 1
        r["tangent perpendicular to the normal after +90 about Z", abs(dot(p[3:6], (-y, x, z))) < 0.02] += 1
    for level in range(vvd["levels"]):
        for place, corners in model.triangles(mdl, vvd, vtx, level):
            for i in range(0, len(corners), 3):
                a, b, c = (v[j] for j in corners[i : i + 3])
                n = cross(sub(b, a), sub(c, a))
                mean = [a[k] + b[k] + c[k] for k in (3, 4, 5)]
                scale = math.hypot(*n) * math.hypot(*mean)
                cosine = dot(n, mean) / scale if scale > 1e-9 else 0
                r["triangle seen from the normal's side", "clockwise" if cosine < -0.5 else "counter-clockwise" if cosine > 0.5 else "unclear"] += 1
    for place in {q["place"] for q in meshes}:
        name = mdl["materials"][mdl["skins"][0][place]]
        r["used material found", any(clean("materials/%s/%s.vmt" % (f, name)) in game.index for f in mdl["folders"])] += 1
    data = game.read(path[:-3] + "phy")
    if data is None:
        r["no PHY"] += 1
        return r
    phy = model.read_phy(data)
    r["sums of MDL and PHY equal", mdl["sum"] == phy["sum"]] += 1
    for points, corners in phy["pieces"]:
        edges = {(t[j], t[(j + 1) % 3]) for t in corners for j in range(3)}
        r["piece closed", len(edges) == 3 * len(corners) and all((b, a) in edges for a, b in edges)] += 1
        reach = 0
        for t in corners:
            a, b, c = (points[i] for i in t)
            n = cross(sub(b, a), sub(c, a))
            if math.hypot(*n) > 1e-6:
                reach = max(reach, max(dot(n, sub(p, a)) for p in points.values()) / math.hypot(*n))
        r["piece convex, normals outward", reach < 0.01 + size * 1e-3] += 1
    p = [p for points, _ in phy["pieces"] for p in points.values()]
    inside = all(mdl["box"][k] - 0.01 <= q[k] <= mdl["box"][k + 3] + 0.01 for q in p for k in range(3))
    r["pieces inside the box, sums " + ("equal" if mdl["sum"] == phy["sum"] else "differ"), inside] += 1
    return r


def check_light(path):
    r, m, cache = Counter(), Map(game, path), {}
    packed = m.packed()
    has = {n for n in packed if n.endswith(".vhv")}
    for i, prop in enumerate(m.props):
        if has:
            r["flag 0x40 / light file", bool(prop["flags"] & 0x40), "sp_%d.vhv" % i in has] += 1
        for name in ("sp_%d.vhv" % i, "sp_hdr_%d.vhv" % i):
            if name not in has:
                continue
            method, _, _, size, at = packed[name]
            light = model.read_vhv(m.data[at : at + size])
            if prop["model"] not in cache:
                cache[prop["model"]] = load(clean(prop["model"]))
            mdl, vvd, vtx = cache[prop["model"]]
            r["light: sum equal to the model of prop N", light["sum"] == mdl["sum"]] += 1
            want = [(l, len(n)) for l, (_, meshes) in enumerate(vtx["levels"]) for n, _ in meshes if n]
            r["light: meshes match non-empty meshes of VTX", [(l, len(c) // 4) for l, c in light["meshes"]] == want] += 1
            first = [q["first"] for part in mdl["parts"] for variant in part for q in variant]
            full = [(s, n) for s, (n, _) in zip(first, vtx["levels"][0][1]) if n]
            for (start, numbers), (_, colours) in zip(full, light["meshes"]):
                seen = {}
                for j, n in enumerate(numbers):
                    c, where = colours[4 * j : 4 * j + 4], vvd["vertices"][start + n][:6]
                    if where in seen:
                        r["light: equal place and normal, equal colour", seen[where] == c] += 1
                    seen[where] = c
    return r


def turn(angles, order="zyx", extra=0):
    """Matrix of a prop's angles (about Y, about Z, about X, degrees) as a product of turns in the given order."""
    m = ((1, 0, 0), (0, 1, 0), (0, 0, 1))
    for axis, angle in [("yzx".index(a), angles["yzx".index(a)]) for a in order] + [(1, extra)]:
        c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
        t = (((c, 0, s), (0, 1, 0), (-s, 0, c)), ((c, -s, 0), (s, c, 0), (0, 0, 1)), ((1, 0, 0), (0, c, -s), (0, s, c)))[axis]
        m = tuple(tuple(sum(m[i][k] * t[k][j] for k in range(3)) for j in range(3)) for i in range(3))
    return m


def check_place(path):
    """A prop lists the map leaves it touches: its vertices must fall into them. Wrong turns are the control."""
    r, m, cache = Counter(), Map(game, path), {}
    for prop in m.props:
        if min(abs(prop["angles"][0]) % 360, abs(prop["angles"][2]) % 360) < 1:
            continue
        if prop["model"] not in cache:
            v = load(clean(prop["model"]))[1]["vertices"]
            cache[prop["model"]] = v[:: len(v) // 24 + 1]
        for name, order, extra in (("zyx", "zyx", 0), ("zxy", "zxy", 0), ("yzx", "yzx", 0), ("zyx, then +90 about Z", "zyx", 90)):
            t = turn(prop["angles"], order, extra)
            for p in cache[prop["model"]]:
                leaf, solid = m.leaf([dot(t[k], p) + prop["origin"][k] for k in range(3)])
                if not solid:
                    r["vertices in the listed leaves, turn " + name, leaf in prop["leaves"]] += 1
    return r


def check_eyes(path):
    """Models.md, 3.6: on which side of the middle of an eye its vertices are, seen along the third axis"""
    d, r = game.read(path), Counter()
    U = model.U
    if d[:4] != b"IDST":
        return r
    parts, parts_at, bones_at, vertices = *U("<2i", d, 232), U("<i", d, 160)[0], None
    for part in range(parts_at, parts_at + 16 * parts, 16):
        _, variants, _, offset = U("<4i", d, part)
        for at in range(part + offset, part + offset + 148 * variants, 148):
            meshes, meshes_at, _, start = U("<4i", d, at + 72)
            eyes, eyes_at = U("<2i", d, at + 100)
            for mesh in range(at + meshes_at, at + meshes_at + 116 * meshes, 116) if eyes else ():
                count, first = U("<2i", d, mesh + 8)
                is_eye, number = U("<2i", d, mesh + 24)
                if is_eye != 1:
                    continue
                vertices = vertices or model.read_vvd(game.read(path[:-3] + "vvd"))["vertices"]
                eye = at + eyes_at + 172 * number
                rest = U("<12f", d, bones_at + 216 * U("<i", d, eye + 4)[0] + 96)
                middle, axis, own = U("<3f", d, eye + 8), U("<3f", d, eye + 40), vertices[start // 48 + first :][:count]
                mean = [sum(v[k] for v in own) / count for k in range(3)]
                way = [dot(rest[4 * k : 4 * k + 3], mean) + rest[4 * k + 3] - middle[k] for k in range(3)]
                share = dot(way, axis) / math.sqrt(dot(way, way))
                r["eyes: the third axis looks", "forward" if share > 0 else "back"] += 1
                r["eyes: vertices along the third axis, cosine at least 0.95", abs(share) >= 0.95] += 1
    return r


def run(job):
    return globals()[job[0]](job[1])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    maps = [m for m in game.maps() if os.path.getsize(game.index[m])]
    models = defaultdict(int)
    for m in maps:
        for prop in Map(game, m).props:
            models[clean(prop["model"])] += 1
    print(len(maps), "maps,", sum(models.values()), "props,", len(models), "models")
    total = Counter()
    jobs = [("check_model", m) for m in sorted(models)] + [(name, m) for m in maps for name in ("check_light", "check_place")]
    jobs += [("check_eyes", m) for m in sorted(game.index) if m.startswith("models/") and m.endswith(".mdl")]
    with multiprocessing.get_context("fork").Pool(2) as pool:
        for r in pool.imap_unordered(run, jobs, 4):
            total.update(r)
    for name, count in sorted(total.items(), key=str):
        print("%9d  %s" % (count, name if isinstance(name, str) else ": ".join(map(str, name))))
