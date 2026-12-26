"""What props break into and how deep things float: repeats the numbers of docs/behaviour/map-physics.md, 2.8 to 2.13. Holds no game data.

python3 -P tools/physics-study/pieces.py "<folder that holds hl2>" [keys] [places] [use] [common] [walls] [materials] [afloat] [board] [variance] [share]      about 35 seconds, most of it for afloat
"""
import collections
import math
import os
import random
import re
import statistics
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study", "vehicle-study")]
import narrow  # noqa: E402
from bodies import blocks, brush_bodies, clean, from_triangles, read_phy, read_solid, solids  # noqa: E402
from check_maps import Game, load  # noqa: E402
from check_physics import volume  # noqa: E402

Counter = collections.Counter
WATER = 1000  # kg/m3
CUBE = 0.0254**3  # m3 in a cubic unit of a map
HINGE, SAMPLES = (4800, -464), 1500  # y and z of the hinge of the board; points thrown into each piece of it
FLOATS = ("floating_metal_barrel", "plastic_barrel_buoyant")  # materials that differ from their base in nothing but the density


def text(game, path):
    data = game.read(path + ".phy")
    return read_phy(data)["text"] if data else ""


def path_of(name):
    return "models/" + re.sub(r"^models/|\.mdl$", "", name.lower().replace("\\", "/"))


def breaks(game):
    """model -> its break blocks"""
    found = {p[:-4]: [k for n, k in blocks(text(game, p[:-4])) if n == "break"] for p in sorted(game.index) if p.startswith("models/") and p.endswith(".phy")}
    return {p: b for p, b in found.items() if b}


def surfaces(game):
    found = {}
    for name in ("surfaceproperties", "surfaceproperties_hl2"):
        plain = re.sub(r"//[^\n]*", "", game.read("scripts/%s.txt" % name).decode("latin1"))
        for key, body in re.findall(r'"([^"]+)"\s*\{([^{}]*)\}', plain):
            found.setdefault(key.lower(), {}).update((k.lower(), v) for k, v in re.findall(r'"([^"]+)"\s+"([^"]+)"', body))
    return found


def density(kinds, name):
    kind = kinds.get(name.lower(), {})
    return float(kind["density"]) if "density" in kind else density(kinds, kind["base"]) if "base" in kind else 2000.0


def around(game, path, shift=(0, 0, 0)):
    points = [v for p in read_phy(game.read(path + ".phy"))["pieces"] for v in p[0].values()]
    return [f(v[k] for v in points) + shift[k] for f in (min, max) for k in range(3)]


def keys(game, maps, broken):
    print("%d models with %d break blocks; blocks to a model: %s" % (len(broken), sum(map(len, broken.values())), sorted(Counter(map(len, broken.values())).items())))
    every = [k for b in broken.values() for k in b]
    for key in sorted({k for b in every for k in b} - {"model", "ragdoll", "placementbone", "offset"}):
        print("  %-18s %s" % (key, Counter(b[key] for b in every if key in b).most_common(14)))
    print("  pieces that break further: %d" % sum("model" in b and path_of(b["model"]) in broken for b in every))
    assert {k for b in every for k in b} == {"model", "ragdoll", "fadetime", "health", "debris", "offset", "placementbone", "burst", "multiplayer_break"}


def places(game, maps, broken):
    """the pieces put together at the place of the whole, with their offset and without it"""
    for path in ("props_junk/wood_crate001a", "props_junk/wood_crate002a", "props_junk/wood_pallet001a", "props_debris/wood_board05a", "props_c17/oildrum001_explosive"):
        whole, off = around(game, "models/" + path), []
        for use in (0, 1):
            boxes = [around(game, path_of(b["model"]), [use * float(v) for v in b.get("offset", "0 0 0").split()]) for b in broken["models/" + path]]
            joined = [f(b[k] for b in boxes) for f, r in ((min, range(3)), (max, range(3, 6))) for k in r]
            off.append(max(abs(a - b) for a, b in zip(joined, whole)))
        print("  %-28s %d pieces, the farthest side is off by %d without the offsets, %d with them" % (path.split("/")[-1], len(boxes), *off))
        if path.endswith("crate002a"):
            assert off[1] < off[0] / 2


def use(game, maps, broken):
    """how often the things of the maps are asked to break into what"""
    count = Counter(clean(e.keys["model"])[:-4] for n, (_, es) in maps.items() for e in es if e.kind.startswith("prop_physics") and e.keys.get("model"))
    for path, n in [c for c in count.most_common() if c[0] in broken][:12]:
        b = broken[path]
        print("  %4d %-28s %2d pieces, fade %s, burst %s" % (n, path.split("/")[-1], len(b), sorted({float(k["fadetime"]) for k in b}), b[0].get("burst")))


def common(game, maps, broken):
    """things of the maps that break into their own pieces, into those of their class, into nothing; the pieces of the classes"""
    data = re.sub(r"//[^\n]*", "", game.read("scripts/propdata.txt").decode("latin1"))
    kinds = {k.lower(): {a.lower(): v for a, v in re.findall(r'"([^"]+)"\s+"([^"]*)"', b)} for k, b in re.findall(r'"([\w.]+)"\s*\{([^{}]*)\}', data)}

    def of(kind, key):
        own = kinds.get(kind, {})
        return own[key] if key in own else of(own["base"].lower(), key) if own.get("base", kind).lower() != kind else None

    count, nothing = Counter(), Counter()
    for n, (_, es) in maps.items():
        for e in es:
            if not e.kind.startswith("prop_physics") or not e.keys.get("model"):
                continue
            path = path_of(e.keys["model"])
            d = game.read(path + ".mdl")
            at, size = struct.unpack_from("<2i", d, 312) if d else (0, 0)
            own = re.search(r'"?prop_data"?\s*\{([^{}]*)\}', d[at : at + size].decode("latin1") if size else "", re.I)
            own = {a.lower(): v for a, v in re.findall(r'"([^"]+)"\s+"([^"]*)"', own[1])} if own else {}
            get = lambda key: own.get(key) or of(own.get("base", "").lower(), key) or "0"
            health = float(e.keys.get("health") or 0) if e.kind.endswith("override") else 0
            if path in broken:
                count["its own pieces"] += 1
            elif (health or float(get("health"))) <= 0:
                count["does not break"] += 1
            elif int(get("breakable_count")):
                count["common pieces"] += 1
            else:
                count["nothing"] += 1
                nothing[path.split("/")[-1]] += 1
    print(" ", dict(count), nothing.most_common(8))
    for kind, body in re.findall(r'"(\w+Chunks)"\s*\{([^{}]*)\}', data):
        shapes = []
        for m in dict.fromkeys(re.findall(r'"([^"]+\.mdl)"', body)):
            box = around(game, path_of(m))
            shapes.append((float(solids(text(game, path_of(m)))[0]["mass"]), sorted(round(box[k + 3] - box[k]) for k in range(3))[::-1]))
        print("  %-15s kg %d..%d, length %d..%d, area %d" % (kind, min(s[0] for s in shapes), max(s[0] for s in shapes), min(s[1][0] for s in shapes), max(s[1][0] for s in shapes), sum(s[1][0] * s[1][1] for s in shapes) / len(shapes)))


def walls(game, maps, broken):
    """func_breakable: what they are made of, how they break, the size of the large side"""
    found = [(e, struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:]))) for m, es in maps.values() for e in es if e.kind == "func_breakable"]
    print("  %d walls, %d panes that break bit by bit" % (len(found), sum(e.kind == "func_breakable_surf" for _, es in maps.values() for e in es)))
    for key in ("material", "propdata", "explosion", "performancemode", "minhealthdmg"):
        print("  %-16s %s" % (key, Counter(e.keys.get(key, "-") for e, _ in found).most_common(9)))
    for kind, name in (("0", "glass"), ("1", "wood"), ("2", "metal")):
        sides = [sorted(b[k + 3] - b[k] - 2 for k in range(3)) for e, b in found if e.keys.get("material") == kind]
        print("  %-6s large side, quartiles %s" % (name, [round(v) for v in statistics.quantiles(s[1] * s[2] for s in sides)]))


def materials(game, maps, broken):
    kinds, count, of = surfaces(game), Counter(), {}
    for n, (_, es) in maps.items():
        for e in es:
            if e.kind.startswith("prop_physics") and e.keys.get("model"):
                path = clean(e.keys["model"])[:-4]
                if path not in of:
                    of[path] = next((s["surfaceprop"].lower() for s in solids(text(game, path)) if "surfaceprop" in s), None)
                count[of[path]] += 1
    print("  " + "; ".join("%s %d: %d" % (k, n, density(kinds, k)) for k, n in count.most_common(24) if k))
    for k in FLOATS:
        assert set(kinds[k]) == {"base", "density"}
    return kinds


def afloat(game, maps, broken):
    """things more than 4 over the floor whose place in the map text is at the surface: share of the height that is under water, by material"""
    kinds, found = surfaces(game), collections.defaultdict(list)
    for name in ("d1_canals_01", "d1_canals_02", "d1_canals_05", "d1_canals_06", "d1_canals_10", "d1_canals_11", "d1_canals_12", "d1_canals_13"):
        c = narrow.load(game, name, 0.2)
        for t in {s[2] for s in c.shapes if s[2] and s[2].kind.startswith("prop_physics")}:
            low, high = t.box()
            x, y = (low[0] + high[0]) / 2, (low[1] + high[1]) / 2
            tops = [b[2] for a, b in c.wet if a[0] <= x <= b[0] and a[1] <= y <= b[1] and a[2] < low[2] < b[2] < high[2]]
            under = [r[1] for r in c.cuts((int(x // 16), int(y // 16))) if r[4] is not t and r[2] != "water" and r[1] <= low[2] + 4]
            if tops and (not under or low[2] - max(under) > 4):
                kind = solids(text(game, clean(t.entity.keys["model"])[:-4]))[0]["surfaceprop"].lower()
                state = "frozen" if t.entity.flags & 8 else "asleep" if t.entity.flags & 1 else "awake"
                found[kind].append((state, round((max(tops) - low[2]) / (high[2] - low[2]), 2)))
    for kind in sorted(found, key=lambda k: density(kinds, k)):
        print("  %-24s %5d kg/m3: %s" % (kind, density(kinds, kind), " ".join("%s %.2f" % f for f in sorted(found[kind]))))
    assert not [f for f in found["metal_barrel"] if f[0] == "awake"] and len(found["floating_metal_barrel"]) > 5


def board(game, maps, broken):
    """d1_canals_06: how the board over the wall stands with the barrels under the roof of its basket, by the density of their material and by their body"""
    m, entities = maps["d1_canals_06"]
    e, kinds = next(e for e in entities if e.name == "canals_physbox_teeterbridge01"), surfaces(game)
    at, wood, dice, bits = e.point(), density(kinds, "wood"), random.Random(1), []
    for a, b in brush_bodies(m)[int(e.keys["model"][1:])][0]:
        for body in map(from_triangles, read_solid(m.data, a, b)):
            size = [h - l for l, h in zip(body.low, body.high)]
            planes = [(n, max(sum(n[k] * p[k] for k in range(3)) for p in body.points)) for n in body.normals]
            for _ in range(SAMPLES):
                p = [dice.uniform(l, h) for l, h in zip(body.low, body.high)]
                if all(sum(n[k] * p[k] for k in range(3)) <= d + 1e-6 for n, d in planes):
                    bits.append((p[1] + at[1] - HINGE[0], p[2] + at[2] - HINGE[1], size[0] * size[1] * size[2] / SAMPLES * CUBE))
    pieces = read_phy(game.read("models/props_borealis/bluebarrel002.phy"))["pieces"]
    lifts = {"by density": 30 * WATER / density(kinds, "plastic_barrel_buoyant"), "by its body": volume(pieces) * CUBE * WATER}
    tilts = {}
    for way, lift in lifts.items():
        for count in range(5):
            low, high = -0.35, 0.35
            for _ in range(24):
                middle = (low + high) / 2
                low, high = (middle, high) if raised(bits, middle, count, lift, wood) > 0 else (low, middle)
            tilts[way, count] = math.degrees(low)
        print("  a barrel lifts %3d kg %-12s: tilt with 0 to 4 barrels %s" % (lift, way, " ".join("%.1f" % tilts[way, n] for n in range(5))))
    count = sum("bluebarrel002" in x.keys.get("model", "") for _, es in maps.values() for x in es)
    print("  such barrels on all maps: %d" % count)
    assert count == 4 and tilts["by density", 1] < -10 and tilts["by density", 4] > -4 and tilts["by its body", 1] > -5


def raised(bits, tilt, count, lift, wood):
    """moment around the hinge that turns the north up, kg x units; the barrels lie 320 from the hinge under the roof of the basket"""
    c, s = math.cos(tilt), math.sin(tilt)
    own = sum((y * c - z * s) * v * ((WATER if y * s + z * c < -0.5 else 0) - wood) for y, z, v in bits)
    deep = min(1, max(0, (27.5 - (320 * s - 3 * c)) / 28))  # share of a lying barrel, 28 thick, that is under water
    return own + count * max(0, deep * lift - 30) * 320 * c


def variance(game, maps, broken):
    """What m_flvariance of env_shooter may mean: its values, how wide two ways to spread get, and what stands behind and ahead of those of d2_prison_05"""
    from helicopters import Open, in_sight

    shooters = [(n, e) for n, (_, entities) in maps.items() for e in entities if e.kind == "env_shooter"]
    found = collections.defaultdict(list)
    for _, e in shooters:
        found[float(e.keys["m_flvariance"])].append(float(e.keys["m_flvelocity"]))
    print("  %d; variance: how many, their speeds: %s" % (len(shooters), {v: (len(s), min(s), max(s)) for v, s in sorted(found.items())}))
    luck, corner = random.Random(1), 3**-0.5
    cube = lambda: [luck.uniform(-1, 1) for _ in range(3)]
    ball = lambda: next(p for p in iter(cube, None) if sum(c * c for c in p) <= 1)
    for size in sorted(found)[1:]:
        shown = []
        for name, kind, ahead in ("ball", ball, (1, 0, 0)), ("cube, along an axis", cube, (1, 0, 0)), ("cube, between them", cube, (corner,) * 3):
            ways = [[a + size * b for a, b in zip(ahead, kind())] for _ in range(4000)]
            turns = sorted(math.degrees(math.acos(max(-1, min(1, sum(a * b for a, b in zip(w, ahead)) / math.hypot(*w))))) for w in ways)
            shown.append("%s %.0f, at most %.0f, back %.1f%%" % (name, turns[2000], turns[-1], 100 * sum(t > 90 for t in turns) / 4000))
            assert name != "ball" or size > 1 or turns[-1] <= 90
        print("  %5.2f: degrees aside, the middle one: %s" % (size, "; ".join(shown)))
    floors, near = Open(game, "d2_prison_05"), Counter()
    for name, e in shooters:
        if name == "d2_prison_05":
            down, left, _ = (math.radians(float(v)) for v in e.keys["angles"].split())
            way, at = (math.cos(down) * math.cos(left), math.cos(down) * math.sin(left), -math.sin(down)), e.point()
            for side, s in ("behind", -256), ("ahead", 256):
                near[side] += not in_sight(floors, at, [a + s * b for a, b in zip(at, way)])
            near["all"] += 1
    print("  d2_prison_05, a wall nearer than 256:", dict(near))


def split(sides):
    """how many common pieces a wall gives: our rule, map-physics.md, 2.10"""
    sides = sorted(sides)
    return min(10, max(2, round(sides[1] * sides[2] / 300)))


def share(game, maps, broken):
    """into how many pieces the authors cut their things and how much of the large side one gets; what our rule gives for the walls"""
    used = Counter(path_of(e.keys["model"]) for _, es in maps.values() for e in es if e.kind.startswith("prop_physics") and e.keys.get("model"))
    areas, counts = [], []
    for path, n in used.items():
        if path in broken:
            box = around(game, path)
            sides = sorted(box[k + 3] - box[k] for k in range(3))
            areas += [sides[1] * sides[2] / len(broken[path])] * n
            counts += [len(broken[path])] * n
    pick = lambda values: [round(sorted(values)[int(q * (len(values) - 1))]) for q in (0.1, 0.25, 0.5, 0.75, 0.9, 1)]
    print("  %d things: pieces %s, square units of the large side to a piece %s (shares 0.1, 0.25, 0.5, 0.75, 0.9, 1)" % (len(counts), pick(counts), pick(areas)))
    given, modes = Counter(), Counter()
    for m, es in maps.values():
        for e in es:
            if e.kind in ("func_breakable", "func_physbox"):
                modes[e.kind, e.keys.get("performancemode", "-")] += 1
            if e.kind == "func_breakable":
                b = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:]))
                given[split(b[k + 3] - b[k] - 2 for k in range(3))] += 1
    print("  our rule for the walls, pieces: walls", sorted(given.items()), "performancemode", dict(modes))
    assert split((1, 1, 1)) == 2 and split((2, 40, 60)) == 8 and split((8, 4096, 4096)) == 10
    assert not {k for k in modes if k[1] not in "-01"}


def main():
    game = Game(sys.argv[1])
    maps = {n: m for n, m in load(game).items() if n.startswith(("d1_", "d2_", "d3_")) and not n.endswith("camera")}
    parts = dict(keys=keys, places=places, use=use, common=common, walls=walls, materials=materials, afloat=afloat, board=board, variance=variance, share=share)
    broken = breaks(game)
    for name in sys.argv[2:] or parts:
        print("==", name)
        parts[name](game, maps, broken)


if __name__ == "__main__":
    main()
