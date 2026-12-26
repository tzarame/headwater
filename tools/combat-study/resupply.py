"""item_dynamic_resupply: what the maps ask for, and what rules of our own would give on the way. docs/behaviour/weapons.md, 3.4. Holds no game data.

python3 -P tools/combat-study/resupply.py "<folder that holds hl2>" [counts] [gifts] [seen] [rules]      20 seconds
"""
import collections
import math
import os
import random
import statistics
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study", "light-study")]
from check_light import blocked  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402

Count = collections.Counter
WAY = ["d1_canals_" + n for n in "01 01a 02 03 05 06 07 08 09 10 11 12 13".split()]
KINDS = "health armor pistol smg1 smg1_grenade 357 grenade ar2 buckshot rpg_round crossbow".split()
UNTOUCHED = dict(health=1, armor=0.3, pistol=0.5, smg1=0.5, smg1_grenade=0.1, grenade=0.1, ar2=0.4, buckshot=0.5)
MOST = dict(health=100, armor=100, pistol=150, smg1=225, smg1_grenade=3, grenade=5, **{"357": 12}, ar2=60, buckshot=30, rpg_round=3, crossbow=10)
THING = dict(health=25, armor=15, pistol=20, smg1=45, smg1_grenade=1, grenade=1, **{"357": 6}, ar2=20, buckshot=20, rpg_round=1, crossbow=6)
LYING = {"item_healthkit": ("health", 25), "item_healthvial": ("health", 10), "item_battery": ("armor", 15), "item_healthcharger": ("health", 50), "item_suitcharger": ("armor", 75),
         "item_ammo_pistol": ("pistol", 20), "item_ammo_pistol_large": ("pistol", 100), "item_ammo_smg1": ("smg1", 45), "item_ammo_smg1_large": ("smg1", 225),
         "item_ammo_smg1_grenade": ("smg1_grenade", 1), "item_ammo_357": ("357", 6), "item_ammo_357_large": ("357", 12), "weapon_pistol": ("pistol", 18),
         "weapon_smg1": ("smg1", 45), "weapon_frag": ("grenade", 1), "weapon_357": ("357", 6)}
DAMAGE = {"pistol": 5, "smg1": 4, "357": 40}
MAGAZINE = {"pistol": 18, "smg1": 45, "357": 6}
ALWAYS = ("health", "armor", "grenade")  # what needs no weapon
# health; damage of a blow. A policeman hits the player with one, two or three bullets; the others land a quarter, a half or three quarters of a blow.
FOES = {"npc_metropolice": (40, 12), "npc_manhack": (25, 20), "npc_headcrab": (10, 5), "npc_zombie": (50, 10), "npc_zombie_torso": (50, 10)}
PLAYERS = {"good": (0.6, 0.25), "usual": (0.4, 0.5), "poor": (0.25, 0.75)}  # share of bullets that hit, share of blows that land


def wishes(e):
    return {k: float(e.keys.get("desiredammo" + k, e.keys.get("desired" + k, 0))) for k in KINDS}


def role(e):
    return "gift" if "newgame" in e.name else "main" if e.flags & 2 else "follows" if e.flags & 1 else "own"


def main_of(entities):
    """Wishes for everything that follows: the main that the map names at its start, else the first one, else what the authors left in place"""
    mains = [e for e in entities if e.kind == "item_dynamic_resupply" and e.flags & 2]
    told = {o[1].lower() for e in entities if e.kind == "logic_auto" for o in e.out if o[2].lower() == "becomemaster"}
    return wishes(next((e for e in mains if e.name and e.name in told), mains[0])) if mains else UNTOUCHED


def lacking(have, wish, by="difference"):
    """The kind the player lacks most, or None. A kind whose weapon the player has not got is not in `have`."""
    gaps = {k: wish[k] - have[k] / MOST[k] for k in KINDS if k in have and wish.get(k, 0) > have[k] / MOST[k]}
    if not gaps:
        return None
    if by == "health first" and "health" in gaps:
        return "health"
    if by == "ratio":
        return min(gaps, key=lambda k: have[k] / MOST[k] / wish[k])
    return max(gaps, key=gaps.get)


def give(have, wish, by, must=False):
    """(kind, amount) or None; `must`: the first one of a crate gives something even to a player who lacks nothing"""
    if by == "nothing":
        return None
    kind = lacking(have, wish, by)
    if not kind and must:
        guns = [k for k in ("pistol", "smg1", "357") if k in have]
        kind = min(guns, key=lambda k: have[k] / MOST[k]) if guns else "health"
        if have[kind] >= MOST[kind]:
            return "health", 10
    if kind == "health" and MOST[kind] - have[kind] < 25:
        return "health", 10
    return kind and (kind, THING[kind])


def counts(maps):
    roles, sets, crates, alone = Count(), collections.defaultdict(Count), Count(), Count()
    for name, (_, entities) in maps.items():
        mains = [e for e in entities if e.kind == "item_dynamic_resupply" and e.flags & 2]
        for e in entities:
            if e.kind == "item_dynamic_resupply":
                roles[role(e)] += 1
                sets[role(e)][" ".join("%s %g" % (k, v) for k, v in wishes(e).items() if v)] += 1
            elif e.kind == "item_item_crate" and e.keys["itemclass"].lower() == "item_dynamic_resupply":
                crates[int(e.keys["itemcount"])] += 1
                alone["main" if mains else "no main"] += int(e.keys["itemcount"])
        if len(mains) > 1:
            print("%s: %d mains %s" % (name, len(mains), [(e.name, [(a.kind, o[0], o[2]) for a in entities for o in a.out if e.name and o[1].lower() == e.name]) for e in mains]))
    print("objects", dict(roles), "crates by number inside", dict(crates), "things in crates on maps with a main and without", dict(alone))
    for r, found in sets.items():
        print(" ", r)
        for s, n in found.most_common(4):
            print("   %4d  %s" % (n, s))


def gifts(maps):
    """What a pile at the start of a map gives to a player who has the weapons of the pile's map and nothing else"""
    guns = {"d1_canals_05": "pistol smg1", "d1_canals_06": "pistol smg1", "d1_eli_01": "pistol smg1 smg1_grenade 357 grenade"}
    for name, (_, entities) in maps.items():
        pile = [e for e in entities if e.kind == "item_dynamic_resupply" and role(e) == "gift"]
        if not pile:
            continue
        start = [e.point() for e in entities if e.kind == "info_player_start"]
        near = min(math.dist(e.point(), s) for e in pile for s in start)
        have = dict.fromkeys(["health", "armor"] + guns.get(name, "pistol smg1 smg1_grenade 357 grenade ar2 buckshot rpg_round crossbow").split(), 0)
        have["health"], got = 100, Count()
        for e in pile:
            found = give(have, main_of(entities) if e.flags & 1 else wishes(e), "difference")
            if found:
                have[found[0]] = min(MOST[found[0]], have[found[0]] + found[1])
                got[found[0]] += 1
        print("%-18s %2d, %3.0f from the start: %s, nothing %d" % (name, len(pile), near, dict(got), len(pile) - sum(got.values())))


def seen(maps):
    """From how far a place on the floor is seen (points of the map's own way net, eyes at 64), and how many lie close together"""
    far, close = [], {}
    for name, (m, entities) in maps.items():
        lie = [e.point() for e in entities if e.kind == "item_dynamic_resupply" and role(e) in ("follows", "own")]
        nodes = [e.point() for e in entities if e.kind in ("info_node", "info_node_hint")] if lie else []
        for x, y, z in lie:
            eyes = [(a, b, c + 64) for a, b, c in nodes if math.dist((a, b, c), (x, y, z)) < 6000]
            far.append(max((math.dist(eye, (x, y, z)) for eye in eyes if not blocked(m, eye, (x, y, z + 8))), default=0))
        if len(lie) > 3:
            close[name] = "%d of %d" % (max(sum(math.dist(a, b) < 2048 for b in lie) for a in lie), len(lie))
    far.sort()
    print("places", len(far), "farthest eye that sees them: quarter, half, three quarters", [round(far[int(s * (len(far) - 1))]) for s in (0.25, 0.5, 0.75)], "within 2048 of one:", close)


def events(entities):
    """Fights and finds of a map; the order is not known, so the caller mixes them"""
    named, out, wish = {e.name: e for e in entities}, [], main_of(entities)
    for e in entities:
        if e.kind == "npc_template_maker":
            e = named.get(e.keys["templatename"].lower(), e)
        elif e.flags & 2048:
            continue
        if e.kind in FOES:
            out.append(("foe", e.kind, 26 if e.kind == "npc_metropolice" and e.flags & 131072 else FOES[e.kind][0], e.keys.get("additionalequipment", "") if not e.flags & 8192 else ""))
        elif e.kind == "item_item_crate":
            kind, n = e.keys["itemclass"].lower(), int(e.keys["itemcount"])
            out.append(("crate", n, wish) if kind == "item_dynamic_resupply" else ("lies", kind, n))
        elif e.kind in LYING and "newgame" not in e.name:
            out.append(("lies", e.kind, 1))
        elif e.kind == "item_dynamic_resupply" and role(e) in ("follows", "own"):
            out.append(("object", 1, wish if e.flags & 1 else wishes(e)))
    if any(e.kind == "npc_helicopter" for e in entities):
        out += [("helicopter",)] * 10
    return out


def walk(plans, by, player, chance, when="near", loaded=True, healths=None, whole=False):
    """One way from d1_canals_01 to d1_canals_13. Counts of what went wrong. `loaded`: the weapon of the dead has a full magazine;
    `whole`: the object counts the magazine too, not only what lies beside it. The player reloads after every fight."""
    aim, blows = PLAYERS[player]
    have, tally, levels = dict(health=100, armor=30, grenade=0), Count(), collections.defaultdict(list)
    magazine = {}  # of the weapons the player has

    def known():
        return {k: v + (magazine.get(k, 0) if whole else 0) for k, v in have.items() if k in ALWAYS or k.replace("_grenade", "") in magazine}

    def take(kind, amount, where):
        have.setdefault(kind, 0)
        tally["given"] += 1
        if have[kind] >= MOST[kind]:
            tally["left"] += 1
            return
        tally["of " + where, kind] += min(amount, MOST[kind] - have[kind])
        have[kind] = min(MOST[kind], have[kind] + amount)

    def find(thing):
        kind, amount = LYING[thing]
        if thing.startswith("weapon_") and kind in MAGAZINE and kind not in magazine:
            magazine[kind] = MAGAZINE[kind]
            have.setdefault(kind, 0)
        else:
            take(kind, amount, "found")

    def hurt(amount):
        saved = min(have["armor"], amount / 2)
        have["armor"] -= saved
        have["health"] -= amount - saved
        if have["health"] <= 0:
            tally["deaths"] += 1
            have["health"] = 50

    for name, plan in plans:
        plan = chance.sample(plan, len(plan))
        early = {i: give(known(), p[2], by) for i, p in enumerate(plan) if p[0] == "object"} if when == "start" else {}
        for i, p in enumerate(plan):
            levels[name].append(have["health"])
            if p[0] == "lies":
                for _ in range(p[2]):
                    find(p[1])
            elif p[0] in ("crate", "object"):
                for n in range(p[1]):
                    found = early.get(i) if i in early else give(known(), p[2], by, must=p[0] == "crate" and not n)
                    if found:
                        take(*found, "supplied")
                    else:
                        tally["empty"] += 1
            elif p[0] == "helicopter":
                hurt(12 * blows)
            else:
                _, kind, health, weapon = p
                tally["fights"] += 1
                on_boat = name in ("d1_canals_12", "d1_canals_13")  # the gun of the boat needs no ammunition
                guns = [k for k in magazine if (have[k] + magazine[k]) * aim * DAMAGE[k] >= health]
                if on_boat:
                    pass
                elif have["grenade"] >= 1 and chance.random() < 0.1:
                    have["grenade"] -= 1
                elif guns:
                    k = max(guns, key=lambda k: have[k] / MOST[k])
                    left = have[k] + magazine[k] - math.ceil(health / (aim * DAMAGE[k]))
                    magazine[k] = min(MAGAZINE[k], left)
                    have[k] = left - magazine[k]
                else:
                    tally["dry"] += 1  # the crowbar: he comes close and is hit twice as often
                    hurt(FOES[kind][1] * blows)
                hurt(FOES[kind][1] * blows)
                if weapon in LYING and not on_boat and (loaded or LYING[weapon][0] not in magazine):
                    find(weapon)
    if healths is not None:
        healths += [h for found in levels.values() for h in found]
    return tally


def rules(maps, runs=200):
    plans = [(n, events(maps[n][1])) for n in WAY]
    for player, loaded in ((p, l) for l in (True, False) for p in PLAYERS):
        print(player, "" if loaded else "and the weapons of the dead are empty")
        for by, when, whole in (("nothing", "near", False), ("difference", "near", False), ("difference", "near", True), ("difference", "start", False), ("ratio", "near", False), ("health first", "near", False)):
            every = []
            found = [walk(plans, by, player, random.Random(i), when, loaded, every, whole) for i in range(runs)]
            total, error = sum(found, Count()), statistics.stdev(t["deaths"] for t in found) / runs**0.5
            print("  %-12s %-5s %-8s deaths %5.2f +-%.2f, health %3.0f, below 30 %4.1f%%, without a cartridge %4.1f%%, left lying %4.1f%%, empty objects %4.1f; supplied %s" % (
                by, when, "whole" if whole else "reserve", total["deaths"] / runs, error, sum(every) / len(every), 100 * sum(h < 30 for h in every) / len(every), 100 * total["dry"] / total["fights"],
                100 * total["left"] / total["given"], total["empty"] / runs, {k: round(total["of supplied", k] / runs, 1) for k in KINDS if total["of supplied", k]}))


def self_check():
    wish = dict(UNTOUCHED)
    full = {k: MOST[k] for k in ("health", "armor", "pistol")}
    assert lacking(full, wish) is None and give(full, wish, "difference", must=True) == ("health", 10)
    assert give(dict(full, health=40), wish, "difference") == ("health", 25)
    assert give(dict(full, health=80), wish, "difference") == ("health", 10)
    assert lacking(dict(full, pistol=0, health=60), wish) == "pistol" and lacking(dict(full, pistol=0, health=40), wish) == "health"
    assert walk([("d1_canals_01", [("crate", 1, dict(smg1=1)), ("lies", "weapon_smg1", 2)])], "difference", "good", random.Random(3))["given"] == 2  # the first gun is its magazine, not a find
    assert "smg1" not in full and lacking(dict(full, armor=0), dict(smg1=1)) is None


def main(root, *wanted):
    self_check()
    maps = load(Game(root))
    for part in (counts, gifts, seen, rules):
        if not wanted or part.__name__ in wanted:
            print("==", part.__name__)
            part(maps)


if __name__ == "__main__":
    main(*sys.argv[1:])
