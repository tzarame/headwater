"""Which rule joins $detail with the base texture? Candidates against pictures that the game itself drew. docs/formats/materials.md, 10.1. Holds no game data.

python3 -P tools/light-study/details.py "<folder that contains hl2>"      about half a minute, 3 processes

Two tests on flat walls of the world without a normal map: how bright a wall is at all (the detail textures are not neutral in the middle),
and whether the pattern of the detail texture is seen in the pixels.
"""
import collections
import math
import multiprocessing
import os
import random
import re
import statistics
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from check_light import dot  # noqa: E402
from decals import SIDES, Materials, Walls, axes, flat, holds  # noqa: E402
from draw import read_vtf  # noqa: E402
from frames import pictures, sides  # noqa: E402
from gamefiles import Game, Map, clean  # noqa: E402

U = struct.unpack_from
SKIP = ("$translucent", "$alphatest", "$selfillum", "$additive", "$color", "$bumpmap")
LINEAR = [(i / 255) ** 2.2 for i in range(256)]
lin, screen = (lambda x: max(x, 0.0) ** 2.2), (lambda x: max(x, 0.0) ** (1 / 2.2))
# base colour (linear), detail value as stored (0 to 1), $detailblendfactor -> colour (linear)
RULES = {
    "no detail": lambda b, d, f: b,
    "b * (1 + f * (2d - 1))": lambda b, d, f: b * (1 + f * (2 * d - 1)),
    "same, on values of the screen": lambda b, d, f: lin(screen(b) * (1 + f * (2 * d - 1))),
    "same, d made linear": lambda b, d, f: b * (1 + f * (2 * lin(d) - 1)),
    "same, neutral at 186": lambda b, d, f: b * (1 + f * (d / 0.7297 - 1)),
    "b * (1 + f * (d - 1))": lambda b, d, f: b * (1 + f * (d - 1)),
    "b + f * (d - 1/2)": lambda b, d, f: max(0.0, b + f * (d - 0.5)),
    "same sum, on values of the screen": lambda b, d, f: lin(screen(b) + f * (d - 0.5)),
    "b + f * d": lambda b, d, f: b + f * d,
    "mix of b and d": lambda b, d, f: max(0.0, b + f * (lin(d) - b)),
}

CHOSEN = "b * (1 + f * (2d - 1))"


def levels(d, limit=512):
    """(width, height, pixels) of every level up to the limit, large ones first"""
    out, (w, h), (kind, count) = [], U("<2H", d, 16), U("<iB", d, 52)
    while count:
        if max(w, h) <= limit:
            head = bytearray(d[:64])
            struct.pack_into("<2H", head, 16, w, h)
            head[56] = count
            out.append(read_vtf(bytes(head) + d[64:]))
        d = d[: len(d) - ((w + 3) // 4) * ((h + 3) // 4) * {13: 8, 15: 16}[kind] * U("<H", d, 24)[0]]
        w, h, count = max(1, w // 2), max(1, h // 2), count - 1
    return out


def pick(level, u, v):
    w, h, pixels = level
    return pixels[min(h - 1, int(v % 1 * h)) * w + min(w - 1, int(u % 1 * w))]


def hit(m, a, b):
    """Where the way from a to b enters a solid leaf, and the direction of the plane"""
    d, (planes, nodes, leaves, models) = m.data, (m.lumps[i][0] for i in (1, 5, 10, 14))
    todo = [(U("<i", d, models + 36)[0], a, b, None)]
    while todo:
        node, a, b, by = todo.pop()
        while node >= 0:
            plane, front, back = U("<3i", d, nodes + 32 * node)
            *n, far = U("<4f", d, planes + 20 * plane)
            p, q = dot(n, a) - far, dot(n, b) - far
            if (p >= 0) == (q >= 0):
                node = front if p >= 0 else back
                continue
            middle = [x + (y - x) * p / (p - q) for x, y in zip(a, b)]
            todo.append((back if p >= 0 else front, middle, b, n))
            node, b = front if p >= 0 else back, middle
        if U("<i", d, leaves + 32 * (-1 - node))[0] & 1:
            return a, by
    return None, None


def light(walls, face, p):
    """Between the four samples around the point"""
    d, t = walls.d, face[3]
    style, second, start, s0, t0, w, h = U("<2B2xi4x4i", d, walls.at[7] + 56 * face[0] + 16)
    if style == 255 or start < 0 or second != 255:
        return None
    a, b = (min(max(dot(t[k : k + 3], p) + t[k + 3] - low, 0), max(top - 0.001, 0)) for k, low, top in ((8, s0, w), (12, t0, h)))
    out = [0.0] * 3
    for i, j, share in ((0, 0, (1 - a % 1) * (1 - b % 1)), (1, 0, a % 1 * (1 - b % 1)), (0, 1, (1 - a % 1) * (b % 1)), (1, 1, a % 1 * (b % 1))):
        if share > 0:
            *c, power = U("<3Bb", d, walls.at[8] + start + 4 * ((int(b) + j) * (w + 1) + int(a) + i))
            out = [x + share * v * 2.0**power / 255 for x, v in zip(out, c)]
    return out


def study(name):
    """Pixels: (group of neighbours, detail, factor, share of the detail texture in a pixel, its u v, light, base, seen)"""
    m, chance, rows, bases = Map(game, name), random.Random(name), [], {}
    if not m.data:
        return rows
    walls, materials = Walls(m), Materials(game)
    packed = {clean(n): bytes(m.data[at : at + size]) for n, (_, _, _, size, at) in m.packed().items() if n.endswith(".vmt")}
    seen = sorted(pictures(m).items())
    chance.shuffle(seen)
    for place, (size, data) in [x for x in seen if x[1][0] > 32] + [x for x in seen if x[1][0] == 32][:14]:
        eye = [float(v) for v in place.split("_")]
        for number, ((ahead, side, down), (_, _, pixels)) in enumerate(zip(SIDES, sides(size, data))):
            for at in chance.sample(range(size * size), 1000 if size > 32 else 90):
                s, t = (at % size + 0.5) / size * 2 - 1, (at // size + 0.5) / size * 2 - 1
                way = [a + s * b + t * c for a, b, c in zip(ahead, side, down)]
                p, n = hit(m, eye, [a + 1000 * b for a, b in zip(eye, way)])
                if n is None:
                    continue
                depth, face = math.dist(eye, p) / math.hypot(*way), None
                for f in walls.near(p, 1):
                    if abs(dot(f[1], p) - f[1][3]) < 0.1 and abs(dot(f[1], n)) > 0.999 and holds(flat(f, p, *axes(f[1][:3])), 0, 0):
                        face = f
                material = face and materials.load(face[4], packed)
                if not material or depth < 8:
                    continue
                shader, keys, _, _ = material
                if shader != "lightmappedgeneric" or any(keys.get(k, "0") != "0" for k in SKIP) or keys.get("$detail", "").lower() not in DETAILS | {""}:
                    continue
                shine, k = light(walls, face, p), face[3]
                if not shine or not 0.05 < max(shine) < 0.9:
                    continue
                if face[4] not in bases:
                    bases[face[4]] = levels(game.read("materials/%s.vtf" % clean(keys["$basetexture"])), 128)
                u, v = (dot(k[0:3], p) + k[3]) / face[5][0], (dot(k[4:7], p) + k[7]) / face[5][1]
                share, scale = 2 / size * depth * math.hypot(*k[0:3]) / face[5][0], float(keys.get("$detailscale", 4))
                base = bases[face[4]]
                level = min(len(base) - 1, max(0, round(math.log2(max(share * base[0][0], 1)))))
                rows.append(((name, place, number, face[0], size), keys.get("$detail", "").lower(), float(keys.get("$detailblendfactor", 1)), share * scale, u * scale, v * scale,
                             shine, [LINEAR[round(x)] for x in pick(base[level], u, v)[:3]], sum(LINEAR[x] for x in pixels[at][:3])))
    return rows


def rare(game, names):
    """surfaces of maps whose detail texture lies on a base that is really moved or turned, or that glows"""
    materials, count = Materials(game), collections.Counter()
    for name in names:
        m = Map(game, name)
        d, at = m.data, [x[0] for x in m.lumps] if m.data else []
        packed = {clean(n): bytes(d[a : a + size]) for n, (_, _, _, size, a) in m.packed().items() if n.endswith(".vmt")}
        found = collections.Counter(U("<i", d, at[6] + 72 * U("<h", d, f + 10)[0] + 68)[0] for f in range(at[7], at[7] + m.lumps[7][1], 56)) if d else {}
        for number, times in found.items():
            start = at[43] + U("<i", d, at[44] + 4 * U("<i", d, at[2] + 32 * number + 12)[0])[0]
            material = d[start : d.find(b"\0", start)].decode("latin1").lower()
            keys = materials.text(material, packed)[1]
            if keys.get("$detail"):
                moved = re.sub(r"center [\d. ]+|scale 1 1|rotate 0|translate 0 0|\s", "", keys.get("$basetexturetransform", ""))
                for what in ["moved"] * bool(moved) + ["glows"] * (keys.get("$selfillum", "0") != "0"):
                    count[what, material, name[5:-4]] += times
    print("detail on a moved or glowing base:", ", ".join("%s %s on %s: %d" % (*k, v) for k, v in sorted(count.items())))


def bright(shine, base, rule=None, d=0.5, f=0.0):
    return sum(a * (rule(b, d, f) if rule else b) for a, b in zip(shine, base))


def peak(values, width=math.log(1.12)):
    """The densest place and which share lies within 6%: things that stand before a wall spoil a mean and a median"""
    values, best, j = sorted(values), (0, 0), 0
    for i, v in enumerate(values):
        while v - values[j] > width:
            j += 1
        best = max(best, (i - j + 1, (v + values[j]) / 2))
    return best[1], best[0] / len(values)


def value(detail, share, u, v, sharper=0.0, whole=False):
    """The detail texture at the level that a pixel sees: one place or the mean of the level"""
    chain = DETAILS_OPEN[detail]
    level = min(len(chain) - 1, max(0, math.log2(max(share * chain[0][0], 1)) - sharper))
    if not whole:
        return pick(chain[round(level)], u, v)[1] / 255
    a, b = MEANS[detail][int(level)], MEANS[detail][min(int(level) + 1, len(chain) - 1)]
    return (a + (b - a) * (level % 1)) / 255


def brightness(rows):
    """One vote for each wall in a picture: the median of its pixels"""
    walls = collections.defaultdict(list)
    for r in rows:
        if bright(r[6], r[7]) > 0.01 and r[8] > 1e-4:
            walls[r[0]].append(r)
    walls = [w for w in walls.values() if len(w) > 2]
    vote = lambda wall, count: statistics.median(math.log(r[8] / max(count(r), 1e-5)) for r in wall)
    print("walls without detail: %d, picture / counted %.2f" % (sum(not w[0][1] for w in walls), math.exp(peak([vote(w, lambda r: bright(r[6], r[7])) for w in walls if not w[0][1]])[0])))
    walls = [w for w in walls if w[0][1]]
    size = collections.Counter(w[0][1:3] for w in walls)
    names = sorted(n for n, k in size.items() if k > 80)
    print("walls with detail: %d. Best of the shifts of the level; the last columns should be equal" % len(walls))
    print("%-36s %6s %7s %7s %s" % ("rule", "level", "near it", "spread", " ".join("%10s" % (n[0].split("/")[1].split("_")[0] + " " + str(n[1])) for n in names)))
    print("%-36s %6s %7s %7s %s" % ("", "", "", "", " ".join("%10d" % size[n] for n in names)))
    notes = []
    for title, rule in RULES.items():
        found = []
        for sharper in range(7):
            votes = [(w[0][1:3], vote(w, lambda r: bright(r[6], r[7], rule, value(r[1], *r[3:6], sharper, True), r[2]))) for w in walls]
            groups = [peak([v for n, v in votes if n == name])[0] for name in names]
            found.append((peak([v for _, v in votes])[1], sharper, statistics.pstdev(groups), groups))
        near, sharper, spread, groups = max(found)
        if title == CHOSEN:
            for sizes, name in (((32,), "32"), ((64, 128), "64 and 128")):
                votes = [peak([vote(w, lambda r: bright(r[6], r[7], rule, value(r[1], *r[3:6], s, True), r[2])) for w in walls if w[0][0][4] in sizes])[1] for s in range(7)]
                notes.append("pictures of %s: near it with the level sharper by 0 to 6: %s" % (name, " ".join("%.1f%%" % (100 * v) for v in votes)))
            far = [w for w in walls if w[0][2] == 1.2 and w[0][3] * DETAILS_OPEN[w[0][1]][0][0] > 512]
            notes.append("factor 1.2 where the smallest level is due, picture / counted without detail %.2f, %d walls; by the rule %.2f" % (
                math.exp(peak([vote(w, lambda r: bright(r[6], r[7])) for w in far])[0]), len(far), rule(1, 186 / 255, 1.2)))
        print("%-36s %6d %6.1f%% %7.3f %s" % (title, -sharper, 100 * near, spread, " ".join("%10.2f" % math.exp(g) for g in groups)))
    print("\n".join(notes))


def slopes(groups, rule, shift):
    """How much of the change that the base and the detail texture should make from pixel to pixel is seen: two slopes fitted together"""
    rows = []
    for g in groups:
        near = []
        for _, detail, f, share, u, v, shine, base, seen in g:
            before = bright(shine, base)
            if abs(math.log(seen / before)) < 1:  # further off it is not this wall
                after = bright(shine, base, rule, value(detail, share, u + shift, v + shift), f)
                near.append((math.log(before / sum(shine)), math.log(max(0.05, after / before)), math.log(seen / sum(shine))))
        if len(near) > 7:
            middle = [statistics.median(p[k] for p in near) for k in range(3)]
            rows += [[p[k] - middle[k] for k in range(3)] for p in near]
    s = lambda i, j: sum(r[i] * r[j] for r in rows)
    aa, ab, bb, ay, by = s(0, 0), s(0, 1), s(1, 1), s(0, 2), s(1, 2)
    whole = aa * bb - ab * ab
    return (ay * bb - by * ab) / whole, (by * aa - ay * ab) / whole


def pattern(rows):
    """Neighbouring pixels of one wall in one picture. The base texture shows how much such a comparison can catch; under the right rule the detail texture shows the same."""
    groups = collections.defaultdict(list)
    for r in rows:
        if r[1] and r[3] * DETAILS_OPEN[r[1]][0][0] < 32 and r[8] > 1e-4 and bright(r[6], r[7]) > 0.004:
            groups[r[0]].append(r)
    groups = [g for g in groups.values() if len(g) > 7]
    print("pattern: %d walls, %d pixels" % (len(groups), sum(map(len, groups))))
    print("%-36s %10s %10s %22s" % ("rule", "base seen", "detail seen", "with the detail moved"))
    for title, rule in list(RULES.items())[1:]:
        moved = statistics.mean(slopes(groups, rule, shift)[1] for shift in (0.2, 0.4, 0.6, 0.8))
        print("%-36s %10.2f %10.2f %15.2f" % (title, *slopes(groups, rule, 0), moved))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    game, count = Game(sys.argv[1]), collections.Counter()
    for p in game.index:
        if p.endswith(".vmt"):
            text = re.sub(r"//[^\n]*", "", game.read(p).decode("latin1")).lower()
            found = re.search(r'\$detail"?[ \t]+"?([^"\s]+)', text)
            mode = re.search(r'\$detailblendmode"?[ \t]+"?(\d+)', text)
            if found:
                count[found[1].replace("\\", "/"), mode[1] if mode else "-"] += 1
    print("materials in the archives with $detail:", ", ".join("%s mode %s: %d" % (*k, v) for k, v in count.most_common(6)))
    DETAILS = {"detail/" + n for n in ("plaster_detail_01", "noise_detail_01", "metal_detail_01")}
    DETAILS_OPEN = {n: levels(game.read("materials/%s.vtf" % n)) for n in sorted(DETAILS)}
    MEANS = {n: [statistics.mean(p[1] for p in q[2]) for q in chain] for n, chain in DETAILS_OPEN.items()}
    for n, means in MEANS.items():
        print("%-28s mean of the levels from %d down to 1: %s" % (n, DETAILS_OPEN[n][0][0], " ".join("%.0f" % v for v in means)))
    names = game.maps()
    rare(game, names)
    large = [n for n in names if (m := Map(game, n)).data and any(size > 32 for size, _ in pictures(m).values())]
    with multiprocessing.get_context("fork").Pool(3) as pool:
        rows = [r for part in pool.imap_unordered(study, large + [n for n in names[::2] if n not in large]) for r in part]
    rows.sort(key=lambda r: r[0])
    brightness(rows)
    pattern(rows)
