"""Repeats the numbers of docs/behaviour/weapons.md, 4.6 (the gravity gun), and of map-physics.md, 2.4 (air), on an installed game. Holds no game data.

python3 -P tools/combat-study/gravity_gun.py "<folder that holds hl2>" [words] [weights] [signals] [gun] [throws]      6 seconds
"""
import collections
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("sound-study", "model-study", "map-study", "physics-study")]
import bodies  # noqa: E402
import check_sounds  # noqa: E402
import moves  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game, clean  # noqa: E402
from model import read_phy  # noqa: E402

NOW = ("d1_eli_01", "d1_eli_02", "d1_town_01")
SUPER = ("d3_citadel", "d3_breen")
AIR = 1.2 * 0.0254**3  # kg in a cubic unit
THROWN = "props_junk/popcan01a props_junk/garbage_glassbottle001a props_junk/metal_paintcan001a props_junk/propane_tank001a props_junk/gascan001a items/item_item_crate props_junk/wood_crate001a props_c17/oildrum001_explosive props_junk/sawblade001a props_junk/harpoon002a props_c17/trappropeller_blade".split()


class Weights:
    def __init__(self, game, maps):
        self.game, self.maps, self.models, self.brushes = game, maps, {}, {}

    def of_model(self, path):
        path = clean(path)[:-4] + ".phy"
        if path not in self.models:
            d = self.game.read(path)
            self.models[path] = sum(float(k["mass"]) for k in bodies.solids(read_phy(d)["text"])) if d else None
        return self.models[path]

    def of(self, name, e):
        """mass of a prop_physics or func_physbox: map-physics.md, 2.1"""
        scale = float(e.keys.get("massscale") or 0) or 1
        own = re.match(r"mass,\s*([\d.]+)", e.keys.get("overridescript", ""))
        model = e.keys.get("model", "")
        if own:
            return float(own[1]) * scale
        if model[:1] != "*":
            return (self.of_model(model) or 0) * scale
        if name not in self.brushes:
            self.brushes[name] = {k: sum(float(s["mass"]) for s in bodies.solids(t)) for k, (_, t) in bodies.brush_bodies(self.maps[name][0]).items()}
        return self.brushes[name].get(int(model[1:]), 0) * scale


def loose(e):
    """hangs still, but comes free when the gun takes it"""
    return e.kind == "prop_physics" and e.flags & 72 == 72 or e.kind == "func_physbox" and bool(e.flags & 131072)


def words(game):
    found = collections.defaultdict(list)
    for path in sorted(p for p in game.index if p.endswith(".mdl")):
        d = game.read(path)
        at, size = struct.unpack_from("<2i", d, 312) if d and len(d) > 320 else (0, 0)
        text = re.sub(r"\s+", " ", d[at : at + size].decode("latin1")) if 0 < size < 40000 else ""
        for block in re.findall(r"physgun_interactions\s*\{([^}]*)\}", text):
            found[block.strip()].append(path)
        if '"damage_table"' in text:
            found["damage_table"].append(path)
    for block, models in found.items():
        print(len(models), block, "|", " ".join(m.split("/")[-1][:-4] for m in models))


def weights(maps, w):
    models = [m for m in (w.of_model(p) for p in w.game.index if p.endswith(".mdl") and p[:-4] + ".phy" in w.game.index) if m]
    print("models of a weight:", {k: sum(round(m) == k for m in models) for k in (248, 249, 250, 251, 252, 255, 260)})
    free, heavy = [], collections.Counter()
    for name, (_, entities) in maps.items():
        for e in entities:
            if e.kind in ("prop_physics", "prop_physics_override", "func_physbox"):
                m = w.of(name, e)
                heavy[round(m)] += round(m) in (250, 251)
                if loose(e) and not name.startswith(SUPER):
                    free.append((m, name, e.name))
                if name in NOW:
                    heavy[name, "35 and less" if m <= 35 else "to 250" if m <= 250 else "heavier"] += 1
    print("on maps:", {k: v for k, v in heavy.items() if v})
    print("free when the gun takes it, before the citadel: %d, heavier than 35: %d, than 100: %d, than 250: %d" % ((len(free),) + tuple(sum(m[0] > k for m in free) for k in (35, 100, 250))))
    for m in sorted(free, reverse=True)[:8]:
        print("  %d kg %s %s" % m)


def signals(maps, w):
    count, takers, gives = collections.Counter(), [], []
    for name, (_, entities) in maps.items():
        for i, e in enumerate(entities):
            for o in e.out:
                if "physgun" in o[0].lower() or o[0].lower() == "onplayerpickup":
                    count[o[0].lower()] += 1
                    if "pickup" in o[0].lower() and e.kind in ("prop_physics", "func_physbox") and not name.startswith(SUPER):
                        takers.append((w.of(name, e), name, i, e.name))
                if o[2].lower() == "command":
                    gives.append("%s #%d %s" % (name, i, o[3]))
                if o[2].lower() == "forcedrop":
                    count["forcedrop"] += 1
    print(dict(count), gives)
    for t in sorted(set(takers), reverse=True)[:5]:
        print("  heaviest that wait for a pickup: %d kg %s #%d %s" % t)
    for name in NOW:
        print(name, sorted({(t[3], round(t[0])) for t in takers if t[1] == name}))


def gun(game):
    for s, q in moves.everything(game, "models/weapons/v_physcannon.mdl"):
        a = moves.middle(s, q)
        if a:
            print("  %s %s %.2f" % (q["name"], q["action"], moves.seconds(a)), moves.events(s.d, q))
    sounds = check_sounds.Sounds(game)
    for name in sorted(n for n in sounds.entries if n.startswith("weapon_physcannon")):
        print(" ", name, [check_sounds.path(v) + ("" if sounds.files(v) else " MISSING") for v in sounds.entries[name]["wave list"]])


def speed(mass):
    """our decision: units a second of a thing that the gun throws"""
    return 150000 / mass if mass > 250 else min(1200.0, 1200 - 600 * (mass - 35) / 215)


def throws(game, w):
    """what our rules give: speed, damage to a zombie (50), braking by air with the widest and the narrowest side forward, share of the speed left after 400 units"""
    assert speed(1) == speed(35) == 1200 and speed(250) == 600 and speed(500) == 300
    for short in THROWN:
        path = "models/%s.mdl" % short
        m, b = w.of_model(path), struct.unpack_from("<6f", game.read(path), 104)
        a, c, d = sorted(b[i + 3] - b[i] for i in range(3))
        v = speed(m)
        slow = [0.5 * AIR * side / m for side in (c * d, a * c)]
        print("  %-28s %3d kg  %4d a second  damage %4d  air %4d and %4d  after 400: %.2f and %.2f" % (short.split("/")[1], m, v, m * v / 250, *(k * v * v for k in slow), *(2.718281828 ** (-k * 400) for k in slow)))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    g, parts = Game(sys.argv[1]), sys.argv[2:] or ["words", "weights", "signals", "gun", "throws"]
    every = load(g) if {"weights", "signals"} & set(parts) else {}
    scale = Weights(g, every)
    for part in parts:
        print("==", part)
        {"words": lambda: words(g), "weights": lambda: weights(every, scale), "signals": lambda: signals(every, scale), "gun": lambda: gun(g), "throws": lambda: throws(g, scale)}[part]()
