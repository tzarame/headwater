"""Repeats the counts of docs/behaviour/weapons.md, 6.8 and 6.9, enemies.md, 2.2, and map-logic.md, 3.9, on an installed game. Holds no game data.

python3 -P tools/combat-study/fire.py "<folder that holds hl2>" [fire] [chain] [filters] [relations] [makers]      15 seconds, almost all of it for fire
"""
import collections
import math
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", n) for n in ("sound-study", "model-study", "map-study")]
import check_sounds  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402

WAY = ["d1_trainstation_06"] + ["d1_canals_" + n for n in "01 01a 02 03 05 06 07 08 09 10 11 12 13".split()]
SOUNDS = "General.BurningObject General.BurningFlesh General.StopBurning HL2Player.BurnPain BaseExplosionEffect.Sound BaseGrenade.Explode NPC_Vortigaunt.SuitOn NPC_Vortigaunt.SuitCharge NPC_Vortigaunt.StartHealLoop Player.Swim Player.Wade Physics.WaterSplash".split()


def where(name):
    return "way" if name in WAY else "elsewhere"


def fire(game, maps):
    for path in sorted(p for p in game.index if p.endswith(".mdl")):
        d = game.read(path)
        at, size = struct.unpack_from("<2i", d, 312) if d and len(d) > 320 else (0, 0)
        words = re.sub(r"\s+", " ", d[at : at + size].decode("latin1")) if 0 < size < 20000 else ""
        found = re.findall(r"fire_interactions\s*\{([^}]*)\}", words) + re.findall(r'"(?:health|explosive_\w+)" "[^"]*"', words)
        if "fire_interactions" in words or "explosive_damage" in words:
            print(path, " ".join(f.strip() for f in found))
    count = collections.Counter()
    for name, (_, entities) in maps.items():
        for i, e in enumerate(entities):
            if e.kind in ("env_fire", "env_explosion", "env_firesource"):
                count[e.kind, "bits %d" % e.flags if name in WAY else "any bits", where(name)] += 1
            for o in e.out:
                if o[2].lower().startswith(("ignite", "startfire", "extinguish")) or o[0].lower() == "onignite":
                    count["%s -> %s" % (o[0], o[2]) if o[0].lower() == "onignite" else o[2].lower(), where(name)] += 1
                    if name in WAY:
                        print("  %s #%d %s: %s" % (name, i, e.kind, " ".join(o)))
    for k, v in sorted(count.items(), key=str):
        print(v, *k)
    fires = [(e.name, e.point(), float(e.keys["firesize"])) for e in maps["d1_canals_12"][1] if e.kind == "env_fire"]
    for share in (0.5, 1.0):  # how far fire passes, in shares of firesize
        burning, new, steps = set(), {i for i, f in enumerate(fires) if f[0] == "fire_starter1"}, 0
        while new:
            burning |= new
            new = {i for i, f in enumerate(fires) if i not in burning and any(math.dist(f[1], fires[k][1]) <= fires[k][2] * share for k in burning)}
            steps += bool(new)
        print("d1_canals_12: fire passes over %.1f of firesize: %d of %d burn after %d steps" % (share, len(burning), len(fires), steps))
    sounds = check_sounds.Sounds(game)
    for name in SOUNDS:
        print(name, [(check_sounds.path(w), "there" if sounds.files(w) else "MISSING") for w in sounds.entries[name.lower()]["wave list"]])


def chain(game, maps, health=20.0, burn=5.0):
    """The five barrels in front of the grate of d1_canals_01a: when each breaks, seconds after the trigger. A barrel burns down by `burn` a second."""
    entities = maps["d1_canals_01a"][1]
    barrels = {e.name: e for e in entities if e.name.startswith("sewerbarrels_") and e.kind == "prop_physics"}
    start = [(float(o[4]), o[1].lower()) for e in entities for o in e.out if o[2].lower() == "ignite" and o[1].lower() in barrels and o[0].lower() == "ontrigger"]
    shield = max([float(o[4]) for e in entities for o in e.out if o[1].lower() == "sewerbarrels_filter" and o[2].lower() == "kill"] or [0])
    for share in (1.0, 0.5):  # from full health, from half of it
        todo, broken = sorted(start), {}
        while todo:
            at, name = todo.pop(0)
            if name in broken:
                continue
            broken[name] = done = max(at, shield) + health * share / burn
            todo = sorted(todo + [(done + float(o[4]), o[1].lower()) for o in barrels[name].out if o[0].lower() == "onbreak" and o[2].lower() == "ignite"])
        print("burning from %3d%% of health:" % (share * 100), ["%s %.1f" % (n[-1], t) for n, t in broken.items()], "shield off at", shield)


def filters(game, maps):
    count = collections.Counter()
    for name, (_, entities) in maps.items():
        named = {e.name: e for e in reversed(entities) if e.name}
        for e in entities:
            wanted = e.keys.get("damagefilter", "").lower()
            if wanted:
                f = named.get(wanted)
                about = ("the filter is not on the map",) if f is None else (f.kind, *("%s %s" % (k, f.keys[k]) for k in ("filtername", "filterclass", "damagetype", "negated") if k in f.keys))
                count[where(name), e.kind, *about] += 1
    for k, v in sorted(count.items(), key=lambda c: (c[0][0] != "way", -c[1])):
        print(v, *k)


def relations(game, maps):
    count = collections.Counter()
    for name, (_, entities) in maps.items():
        for i, e in enumerate(entities):
            if e.kind == "ai_relationship":
                count["reciprocal " + e.keys.get("reciprocal", "not there"), where(name)] += 1
                far = float(e.keys.get("radius") or 0)
                count["radius" if far else "no radius", where(name)] += 1
                if far or name in WAY and e.keys.get("reciprocal") == "1":
                    print("  %s #%d %s" % (name, i, " ".join("%s=%s" % (k, e.keys.get(k)) for k in ("subject", "target", "disposition", "radius", "reciprocal"))))
    for k, v in sorted(count.items()):
        print(v, *k)


def makers(game, maps):
    count = collections.Counter()
    for name, (_, entities) in maps.items():
        for i, e in enumerate(entities):
            if not e.kind.startswith(("npc_maker", "npc_template_maker")):
                continue
            told = [(x, o) for x in entities for o in x.out if e.name and o[1].lower() == e.name]
            inputs = {o[2].lower() for _, o in told}
            most, live, endless = int(e.keys.get("maxnpccount") or 0), int(e.keys.get("maxlivechildren") or 0), e.flags & 32
            if not most and not endless:
                count["MaxNPCCount 0", "gets AddMaxChildren" if "addmaxchildren" in inputs else "never", "named" if e.name else "no name", where(name)] += 1
            spawns = [(x, o) for x, o in told if o[2].lower() == "spawn"]
            again = [x for x, o in spawns if x.kind == "logic_timer" or o[5] == "-1" and x is e]
            if spawns and live and (endless or most > live) and again:
                print("  %s #%d %s most %s live %d, Spawn from %s" % (name, i, e.name, "endless" if endless else most, live, sorted({"%s %s +%s" % (x.kind, o[0], o[4]) for x, o in spawns})))
    for k, v in sorted(count.items()):
        print(v, *k)


if __name__ == "__main__":
    g = Game(sys.argv[1])
    all_maps, parts = load(g), dict(fire=fire, chain=chain, filters=filters, relations=relations, makers=makers)
    for part in sys.argv[2:] or parts:
        print("==", part)
        parts[part](g, all_maps)
