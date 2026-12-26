"""Particle files (PCF) and the pictures inside particle textures. docs/formats/particles.md. Holds no game data.

python3 -P tools/light-study/particles.py "<folder that holds hl2>" [particles/rocket_fx.pcf ...]      2 seconds; reads every file to its last byte, prints the systems of the named ones
python3 -P tools/light-study/particles.py "<folder that holds hl2>" load       10 seconds; how many particles of each system live at once, which materials are missing, the sizes of env_fire on maps
python3 -P tools/light-study/particles.py "<folder that holds hl2>" drag       a second; for how long `drag` acts, from the boxes that the authors gave to their systems
python3 -P tools/light-study/particles.py "<folder that holds hl2>" clouds     4 seconds; how many pictures the volumes of smoke, the jets of steam, the dust of explosions and the splashes of the maps need
python3 -P tools/light-study/particles.py "<folder that holds hl2>" steam      5 seconds; how wide the jets of env_steam have to be for the places that they stand in, and how much of them would be in walls
python3 -P tools/light-study/particles.py "<folder that holds hl2>" fire       4 seconds; what is in the pictures of fire, and how bright the middle of a fire gets by several rules of mixing
"""
import collections
import math
import os
import random
import re
import statistics
import struct
import sys

sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", n) for n in ("model-study", "map-study")]
from check_maps import load as load_maps  # noqa: E402
from draw import read_vtf  # noqa: E402
from gamefiles import Game  # noqa: E402

U = struct.unpack_from
VALUES = {1: "<i", 2: "<i", 3: "<f", 4: "<?", 8: "<4B", 10: "<3f"}  # type of a value -> how it lies in the file


def text(d, at):
    end = d.index(b"\0", at)
    return d[at:end].decode("latin1"), end + 1


def elements(d):
    """[(kind, name, {name of a value: value})]; numbers of other elements stay numbers"""
    head, at = text(d, 0)
    assert head == "<!-- dmx encoding binary 2 format pcf 1 -->\n"
    count, at, words = U("<H", d, at)[0], at + 2, []
    for _ in range(count):
        word, at = text(d, at)
        words.append(word)
    count, at, out = U("<i", d, at)[0], at + 4, []
    for _ in range(count):
        kind = words[U("<H", d, at)[0]]
        name, at = text(d, at + 2)
        at += 16  # a number that tells elements of different files apart
        out.append((kind, name, {}))
    for _, _, values in out:
        count, at = U("<i", d, at)[0], at + 4
        for _ in range(count):
            word, kind = U("<HB", d, at)
            at += 3
            if kind == 5:
                value, at = text(d, at)
            elif kind == 15:
                many = U("<i", d, at)[0]
                value, at = list(U("<%di" % many, d, at + 4)), at + 4 + 4 * many
            else:
                value = U(VALUES[kind], d, at)
                value, at = value[0] if len(value) == 1 else value, at + struct.calcsize(VALUES[kind])
            values[words[word]] = value
    assert at == len(d)
    return out


def pictures(d):
    """number of a sequence -> (flags, 1: stops at its end, [(seconds, (left, top, right, bottom))]) of a VTF; None: the texture has no such list"""
    if U("<2I", d, 4)[1] < 3:
        return None
    entries = [80 + 8 * i for i in range(U("<I", d, 68)[0])]
    at = next((U("<I", d, e + 4)[0] for e in entries if d[e : e + 3] == b"\x10\0\0"), None)
    if at is None:
        return None
    end, version, count = at + 4 + U("<I", d, at)[0], *U("<2I", d, at + 4)
    at, out = at + 12, {}
    assert version in (0, 1)
    for _ in range(count):
        number, flags, frames, _ = U("<3If", d, at)
        at += 16
        out[number] = flags, []
        for _ in range(frames):
            out[number][1].append((U("<f", d, at)[0], U("<4f", d, at + 4)))
            at += 68 if version else 20
    assert at == end
    return out


def material(game, system):
    data = game.read("materials/" + system["material"].replace("\\", "/"))
    return None if data is None else data.decode("latin1").lower()


def alive(game, parts, number):
    """particles of a system and its children that live at once"""
    system, found = parts[number][2], collections.defaultdict(list)
    for group in "emitters", "initializers":
        for i in system[group]:
            found[parts[i][2]["functionName"]].append(parts[i][2])
    text, life = material(game, system) or "", 1.0
    for v in found["Lifetime Random"]:
        life = (v["lifetime_min"] + v["lifetime_max"]) / 2
    picture = re.search(r'\$basetexture"?\s+"?([^"\s]+)', text)
    if found["lifetime from sequence"] and picture:
        sheet = pictures(game.read("materials/%s.vtf" % picture[1])) or {0: (0, [0])}
        wanted = found["Sequence Random"][0]["sequence_max"] if found["Sequence Random"] else 0
        life = len(sheet.get(wanted, sheet[min(sheet)])[1]) / found["lifetime from sequence"][0]["Frames Per Second"]
    count = system["initial_particles"] + sum(v["num_to_emit"] for v in found["emit_instantaneously"])
    count += sum(v["emission_rate"] * min(life, v["emission_duration"] or life) for v in found["emit_continuously"])
    return min(count, system["max_particles"]) + sum(alive(game, parts, parts[c][2]["child"]) for c in system["children"])


def load(game, files):
    for name, parts in files.items():
        systems = {i: (n, v) for i, (kind, n, v) in enumerate(parts) if kind == "DmeParticleSystemDefinition"}
        print("== %s: %s" % (name, ", ".join("%s %.0f" % (n, alive(game, parts, i)) for i, (n, _) in systems.items())))
        missing = {v["material"] for _, v in systems.values() if material(game, v) is None}
        print("   no such material: %s" % sorted(missing) if missing else "   all materials are there")
    fires = [e for _, entities, *_ in load_maps(game).values() for e in entities if e.kind == "env_fire"]
    sizes = [float(e.keys.get("firesize", 0)) for e in fires]
    print("%d env_fire, without smoke %d; size below 60 %d, below 85 %d, below 125 %d" % (len(fires), sum(bool(e.flags & 2) for e in fires), *(sum(s < top for s in sizes) for top in (60, 85, 125))))


def flown(speed, push, drag, time, life):
    """How far the middle of a particle gets in its life if it loses the share `drag` of its speed in every `time`"""
    loss = -math.log(1 - drag) / time
    return push / loss * life + (speed - push / loss) * (1 - math.exp(-loss * life)) / loss


def drags(files):
    found = {}
    for parts in files.values():
        for kind, name, v in parts:
            if kind != "DmeParticleSystemDefinition" or v["bounding_box_max"][2] <= 10:      # 10 stands in a system that nobody gave a box
                continue
            of = collections.defaultdict(list)
            for group in "initializers", "operators":
                for i in v[group]:
                    of[parts[i][2]["functionName"].lower()].append(parts[i][2])
            life = max((max(x["lifetime_min"], x["lifetime_max"]) for x in of["lifetime random"]), default=0)
            if not life or not of["movement basic"] or of["movement basic"][0].get("drag", 0) < 0.01:
                continue
            drag, push = of["movement basic"][0]["drag"], of["movement basic"][0]["gravity"][2]
            along = slice(2, 3) if push else slice(0, 3)      # upwards; without a push the box is the same on all sides
            speed = max((max(x[k][along]) for x in of["position within sphere random"] for k in x if k.startswith("speed_in_local")), default=0) + max((x["output maximum"][2] for x in of["velocity noise"]), default=0)
            top, times = v["bounding_box_max"][2], [0.002 * 1.02**k for k in range(320)]
            if push < 0 or not flown(speed, push, drag, times[0], life) < top < flown(speed, push, drag, times[-1], life):
                continue      # it falls, or no time makes it fit
            found[top, drag, push, speed, life] = name, min(times, key=lambda t: abs(flown(speed, push, drag, t, life) - top))
    for (top, drag, push, speed, life), (name, time) in sorted(found.items()):
        print("  %-30s box up to %4d, drag %.3f, push %3d, speed %4d, life %4.1f: fits with 1/%.0f s; with 1/40 it gets %.0f" % (name, top, drag, push, speed, life, 1 / time, flown(speed, push, drag, 1 / 40, life)))
    times = [t for _, t in found.values()]
    middle = statistics.median(times)
    print("%d different systems: quarter 1/%.0f, middle 1/%.0f, three quarters 1/%.0f" % (len(times), *(1 / t for t in statistics.quantiles(times, n=4))))
    assert 1 / 45 < middle < 1 / 35


RULES = {       # what is there, the picture × its tint, how much it covers, $overbrightfactor, $addself -> what is there then; all as the screen shows it
    "adds, factor on the screen": lambda d, c, a, o, s: d + c * a * o,
    "adds, factor in light": lambda d, c, a, o, s: d + c * a * o ** (1 / 2.2),
    "adds less where it is light": lambda d, c, a, o, s: d + min(1, c * o) * a * (1 - d),
    "covers + $addself, on the screen": lambda d, c, a, o, s: d * (1 - a) + c * a * o * (1 + s),
    "covers + $addself, in light": lambda d, c, a, o, s: d * (1 - a) + c * a * o ** (1 / 2.2) * (1 + s),
}


def flames(game, parts, name, luck):
    """A moment of a system and its children: (depth, aside, height, radius, opacity, tint, left, top, right, bottom, material) of all with $addself"""
    number = next(i for i, (kind, n, _) in enumerate(parts) if n == name and kind == "DmeParticleSystemDefinition")
    system, found = parts[number][2], {}
    for group in "emitters", "initializers", "operators":
        found.update((parts[i][2]["functionName"].lower(), parts[i][2]) for i in system[group])
    text, out = material(game, system) or "", []
    if "$addself" in text:
        sheet = pictures(game.read("materials/%s.vtf" % re.search(r'\$basetexture"?\s+"?([^"\s]+)', text)[1]))
        need = lambda f, *keys: [found[f][k] for k in keys]
        rate, pace, drop = found["emit_continuously"]["emission_rate"], found["lifetime from sequence"]["Frames Per Second"], found["movement basic"]["gravity"][2]
        for k in range(int(4 * rate)):
            frames = sheet[luck.randint(*need("sequence random", "sequence_min", "sequence_max"))][1]
            age, radius, turn = k / rate, luck.uniform(*need("radius random", "radius_min", "radius_max")), luck.uniform(0, 2 * math.pi)
            if age * pace < len(frames):
                away = found["position within sphere random"]["distance_max"] * luck.random() ** 0.5
                tint = luck.uniform(*(c[0] for c in need("color random", "color1", "color2"))) / 255
                fade = min(1, (1 - age * pace / len(frames)) / 0.2)
                height = found["position modify offset random"]["offset min"][2] * radius + drop * age * age / 2
                out.append((away * math.cos(turn), away * math.sin(turn), height, radius, fade * luck.uniform(*need("alpha random", "alpha_min", "alpha_max")) / 255, tint, *frames[int(age * pace)][1], text))
        out = out[: system["max_particles"]]
    return out + [f for c in system["children"] for f in flames(game, parts, parts[parts[c][2]["child"]][1], luck)]


def fire(game, files):
    names = sorted({m[1] for n in game.index if n.startswith("materials/particle/") and n.endswith(".vmt") and "$addself" in (t := game.read(n).decode("latin1").lower()) and (m := re.search(r'\$basetexture"?\s+"?([^"\s]+)', t))})
    for name in names:
        points = read_vtf(game.read("materials/%s.vtf" % name))[2]
        mean = lambda low, high: ["%.0f" % (sum(p[i] for p in some) / len(some)) for some in [[p for p in points if low <= p[3] <= high]] if some for i in range(3)]
        print("  %-60s colour where alpha is 0: %s, about 110: %s, over 220: %s" % (name, mean(0, 0), mean(96, 127), mean(220, 255)))
    drawn = [(material(game, v) or "", v.get("Sort particles")) for parts in files.values() for kind, _, v in parts if kind == "DmeParticleSystemDefinition" and v["renderers"]]
    for key in "$addself", "$additive":
        print("  systems with %s: %d, sorted %d" % (key, sum(key in text for text, _ in drawn), sum(key in text and bool(order) for text, order in drawn)))
    for name in sorted(n for n in game.index if re.match(r"materials/particle/particle_ring\S*\.vmt", n)):
        text = game.read(name).decode("latin1").lower()
        factor, picture = re.search(r'\$overbrightfactor"?\s+"?([\d.]+)', text), re.search(r'\$basetexture"?\s+"?([^"\s]+)', text)
        image = picture and game.read("materials/%s.vtf" % picture[1].replace("\\", "/"))
        if factor and image:
            lit = [b for *c, a in read_vtf(image)[2] if (b := max(c) * a / 255) >= 2]
            print("  %-60s of its lit points white: factor %s on the screen %.0f%%, in light %.0f%%" % (name[10:], factor[1], *(100 * sum(b * f >= 250 for b in lit) / len(lit) for f in (float(factor[1]), float(factor[1]) ** (1 / 2.2)))))
    parts, luck = files["particles/fire_01.pcf"], random.Random(5)
    for what, places in ("one env_fire_large", [(0, 0)]), ("five in a row, 45 apart", [(0, 45 * k) for k in range(-2, 3)]):
        burning = sorted((x + dx, y + dy, *rest) for dx, dy in places for x, y, *rest in flames(game, parts, "env_fire_large", luck))
        text = burning[0][-1]
        factor, own = (float(re.search(r'\$%s"?\s+"?([\d.]+)' % k, text)[1]) for k in ("overbrightfactor", "addself"))
        wide, high, texture = read_vtf(game.read("materials/%s.vtf" % re.search(r'\$basetexture"?\s+"?([^"\s]+)', text)[1]))
        spots = [(y + 0.5, z + 0.5) for dx, dy in places for y in range(dy - 12, dy + 12, 2) for z in range(4, 40, 2)]      # the middle of a fire
        result = {rule: [] for rule in RULES}
        for y, z in spots:
            over = []
            for _, side, up, radius, opacity, tint, left, top, right, bottom, _ in burning:
                u, v = (y - side + radius) / 2 / radius, (up + radius - z) / 2 / radius
                if 0 <= u < 1 and 0 <= v < 1:
                    *colour, alpha = texture[int((top + (bottom - top) * v) * high) * wide + int((left + (right - left) * u) * wide)]
                    over.append(([c / 255 * tint for c in colour], alpha / 255 * opacity))
            for rule, mix in RULES.items():
                seen = [0.28] * 3
                for colour, alpha in over:
                    seen = [min(1, mix(d, c, alpha, factor, own)) for d, c in zip(seen, colour)]
                result[rule].append(seen)
        print("  %s, %d flames, $overbrightfactor %s, $addself %s" % (what, len(burning), factor, own))
        for rule, seen in result.items():
            light = [sum(s) / 3 for s in seen]
            white = sum(min(s) > 0.96 for s in seen) / len(seen)
            print("    %-34s middle %s, white %3.0f%%, spread %2.0f" % (rule, ["%.0f" % (255 * sum(s[i] for s in seen) / len(seen)) for i in range(3)], 100 * white, 255 * statistics.pstdev(light)))
            assert white > 0.8 if rule == "adds, factor on the screen" else white < 0.1 or "light" != rule[-5:] or rule[:4] == "adds"


def clouds(game):
    """func_smokevolume, env_steam, env_ar2explosion, env_splash: docs/formats/particles.md, 5.7 to 5.10"""
    volumes, steam, apart, scales = [], [], [], collections.Counter()
    maps = {n: m for n, m in load_maps(game).items() if n.startswith(("d1_", "d2_", "d3_")) and not n.endswith("camera")}
    for name, (m, entities) in maps.items():
        for i, e in enumerate(entities):
            if e.kind == "func_smokevolume":
                box, step = U("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:])), float(e.keys["particlespacingdistance"])
                volumes.append((math.prod(max(1, int((box[k + 3] - box[k]) / step)) for k in range(3)), name, i))
            elif e.kind == "env_steam":
                life = float(e.keys["jetlength"]) / max(1, float(e.keys["speed"]))
                steam.append((float(e.keys["rate"]) * life, life))
            elif e.kind == "env_splash":
                scales[float(e.keys["scale"])] += 1
        same = collections.defaultdict(list)
        for e in entities:
            if e.kind == "env_ar2explosion":
                same[e.name].append(e.point())
        apart += [min(math.dist(a, b) for b in points if b is not a) for points in same.values() if len(points) > 1 for a in points]
    volumes.sort()
    by_map = collections.Counter()
    for count, name, _ in volumes:
        by_map[name] += count
    print("  func_smokevolume: %d; pictures in one: %d to %d, middle %d; most on a map: %s" % (len(volumes), volumes[0][0], volumes[-1][0], volumes[len(volumes) // 2][0], by_map.most_common(3)))
    print("  env_steam: %d; live at once: middle %.0f, most %.0f; a life of %.2f to %.1f s" % (len(steam), statistics.median(s[0] for s in steam), max(s[0] for s in steam), min(s[1] for s in steam), max(s[1] for s in steam)))
    print("  env_ar2explosion of one signal are apart by %s" % sorted(round(a) for a in apart))
    print("  env_splash by scale: %s" % scales.most_common())
    assert len(volumes) == 98 and len(steam) == 66 and scales[8] == 18


def jet(e):
    """(place, way ahead, its right, its up, length, SpreadSpeed / Speed) of an env_steam"""
    pitch, yaw = (math.radians(float(v)) for v in e.keys["angles"].split()[:2])
    ahead = math.cos(pitch) * math.cos(yaw), math.cos(pitch) * math.sin(yaw), -math.sin(pitch)
    up = math.sin(pitch) * math.cos(yaw), math.sin(pitch) * math.sin(yaw), math.cos(pitch)
    return e.point(), ahead, (math.sin(yaw), -math.cos(yaw), 0), up, float(e.keys["jetlength"]), float(e.keys["spreadspeed"]) / float(e.keys["speed"])


def steam(game):
    """How far aside a particle of env_steam goes: docs/formats/particles.md, 5.9. `factor`: the largest speed aside in SpreadSpeeds"""
    maps = {n: m for n, m in load_maps(game).items() if n.startswith(("d1_", "d2_", "d3_")) and not n.endswith("camera")}

    def box(name, number):
        m, entities = maps[name]
        e = entities[number]
        return [a + b for a, b in zip(U("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:])), e.point() * 2)]

    for number, hurts in ((124, 122), (853, 791), (855, 795)):
        at, _, _, _, length, share = jet(maps["d1_canals_03"][1][number])
        b = box("d1_canals_03", hurts)
        print("  d1_canals_03 #%d straight up, length %.0f: %.1f aside at its end; #%d hurts up to %.0f above it, %.1f and %.1f to each side" % (number, length, length * share, hurts, b[5] - at[2], (b[3] - b[0]) / 2, (b[4] - b[1]) / 2))
        assert 12 < length * share < 17
    at, ahead, _, _, length, share = jet(maps["d2_prison_01"][1][946])
    b, middle = box("d2_prison_01", 953), at[1] + ahead[1] * length
    print("  d2_prison_01 #946: y %.0f to %.0f at its end; #953 hurts from %.0f to %.0f" % (middle - length * share, middle + length * share, b[1], b[4]))
    door, sides = box("d1_trainstation_05", 171), []
    for number, side in ((297, -1), (299, 1)):
        at, ahead, right, _, _, share = jet(maps["d1_trainstation_05"][1][number])
        way = (door[1] - at[1]) / ahead[1]
        sides.append([at[0] + ahead[0] * way + side * way * share * factor for factor in (0.5, 1, 2)])
    print("  d1_trainstation_05 #297 and #299 where they pass the door #171, x %.0f to %.0f, by the factor 0.5, 1, 2: %s" % (door[0], door[3], ["%.0f to %.0f" % s for s in zip(*sides)]))
    for number in (451, 452, 453, 454):
        (x, y, z), _, _, _, length, share = jet(maps["d3_c17_02"][1][number])
        drop = next(k for k in range(100) if maps["d3_c17_02"][0].leaf((x, y, z - k))[1])
        print("  d3_c17_02 #%d, a wheel: %.0f aside, the ground is %d below" % (number, length * share, drop))
    for factor in (0.5, 1, 2):
        lost, whole, some, places = 0.0, 0.0, [], 0
        for name, (m, entities) in maps.items():
            for i, e in enumerate(entities):
                if e.kind != "env_steam" or "angles" not in e.keys or m.leaf(e.point())[1] or e.keys.get("parentname"):
                    continue
                at, ahead, right, up, length, share = jet(e)
                places, inside, shown = places + 1, 0.0, 0.0
                for n in range(64):      # even over a disc: the turn of a sunflower
                    r, a = math.sqrt((n + 0.5) / 64) * factor * share, n * 2.39996
                    way = [ahead[k] + r * (math.cos(a) * right[k] + math.sin(a) * up[k]) for k in range(3)]
                    hit = False
                    for t in range(1, 21):
                        hit = hit or m.leaf([at[k] + way[k] * length * t / 20 for k in range(3)])[1]
                        shown += 1 - t / 20
                        inside += hit * (1 - t / 20)
                lost, whole = lost + inside, whole + shown
                some.append((round(100 * inside / shown), "%s #%d" % (name, i)))
        print("  factor %.1f: of the light of %d jets that hang on nothing %.1f%% is behind walls; jets with more than a tenth there: %s" % (factor, places, 100 * lost / whole, sorted((s for s in some if s[0] > 10), reverse=True)))


def main(root, *wanted):
    game = Game(root)
    names = sorted(n for n in game.index if n.endswith(".pcf"))
    files = {n: elements(game.read(n)) for n in names}
    kinds = collections.Counter(kind for e in files.values() for kind, _, _ in e)
    print("%d files, %d systems, %d operators" % (len(files), kinds["DmeParticleSystemDefinition"], kinds["DmeParticleOperator"]))
    if wanted == ("load",):
        return load(game, files)
    if wanted == ("drag",):
        return drags(files)
    if wanted == ("clouds",):
        return clouds(game)
    if wanted == ("steam",):
        return steam(game)
    if wanted == ("fire",):
        return fire(game, files)
    sheets = collections.Counter(p is not None and (max(len(f) for _, f in p.values()), len(p)) for p in (pictures(game.read(n)) for n in game.index if n.startswith("materials/particle/") and n.endswith(".vtf")))
    print("textures in materials/particle by (longest sequence, sequences): %s" % sheets.most_common(6))
    for name in wanted:
        parts = files[name]
        for kind, system, values in parts:
            if kind == "DmeParticleSystemDefinition":
                print("== %s: %s, up to %d, radius %g; children %s" % (system, values["material"], values["max_particles"], values["radius"], [parts[parts[i][2]["child"]][1] for i in values["children"]]))
                for group in "emitters", "initializers", "operators", "forces", "constraints", "renderers":
                    for i in values[group]:
                        print("  %s: %s" % (parts[i][1], {k: round(v, 3) if isinstance(v, float) else v for k, v in parts[i][2].items() if k != "functionName" and not k.startswith("operator ")}))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(*sys.argv[1:])
