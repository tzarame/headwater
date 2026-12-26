"""Who fights on the coast and with what: soldiers, landings, gunships, mounted guns, supplies, citizens. All ways are straight lines between the points of a map.
Repeats the numbers of docs/behaviour/enemies.md (14, 15), helicopter.md (12-14) and weapons.md (4.9-4.12). Holds no game data.

python3 -P tools/combat-study/coast_fights.py "<folder that holds hl2>" [soldiers] [landings] [gunships] [guns] [supplies] [citizens] [heads]      5 seconds
"""
import collections
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", n) for n in ("combat-study", "map-study", "sound-study", "vehicle-study")]
import check_airboat  # noqa: E402
from check_maps import Game, load  # noqa: E402
from coast import place, sends  # noqa: E402
from helicopters import follow, orders_to  # noqa: E402

Counter = collections.Counter
GUN = "firerate bullet_damage bullet_damage_vs_player maxrange yawrange pitchrange persistence playerlocktimebeforefire ignoregraceupto".split()
LETS = {131072: "medic", 524288: "ammunition", 1048576: "not commandable"}


def named(entities, name):
    """the first one of this name, with its number"""
    return next(((i, e) for i, e in enumerate(entities) if name and e.name == name.lower()), (None, None))


def soldiers(name, m, entities):
    men = [e for e in entities if e.kind == "npc_combine_s"]
    print("  %d: %s, %s" % (len(men), dict(Counter(e.keys["model"].split("/")[-1][:-4] for e in men)), dict(Counter(e.keys.get("additionalequipment") for e in men))))
    print("  grenades %s, bits %s" % (dict(Counter(e.keys.get("numgrenades") for e in men)), dict(Counter(b for e in men for b in (1 << n for n in range(20)) if e.flags & b))))
    print("  asleep %s, squads %s" % (dict(Counter(e.keys.get("sleepstate", "0") for e in men)), dict(Counter(e.keys.get("squadname") for e in men))))
    goals = Counter()
    for g in entities:
        if g.kind in ("ai_goal_assault", "ai_goal_standoff", "aiscripted_schedule"):
            who = (g.keys.get("actor") or g.keys.get("m_iszentity", "")).lower()
            if any(e.name == who or who.endswith("*") and e.name.startswith(who[:-1]) for e in men if e.name):
                goals[g.kind, g.keys.get("aggressiveness") or g.keys.get("assaultcue") or g.keys.get("schedule")] += 1
    print("  led by", dict(goals))


def landings(name, m, entities):
    tracks = {e.name: e for e in entities if e.kind == "path_track"}
    for i, e in enumerate(entities):
        if e.kind != "npc_combinedropship":
            continue
        print("  #%d %s crate %s, gun reaches %s, told %s, says %s" % (i, e.name, e.keys.get("cratetype"), e.keys.get("gunrange"), sorted({o[2] for _, o in orders_to(entities, e)}), sorted({o[0] for o in e.out})))
        spot = named(entities, e.keys.get("landtarget"))[1]
        for t, o in orders_to(entities, e):
            if o[2].lower().startswith("land") and spot:
                a, b = t.point(), spot.point()
                print("     %s from %s: %d above the spot, %d aside" % (o[2] + " " + o[3], t.name, a[2] - b[2], math.dist(a[:2], b[:2])))
                feet = [named(entities, e.keys.get("dustoff%d" % n))[1] for n in range(1, 7) if e.keys.get("dustoff%d" % n)]
                print("     the feet %s from the spot" % [round(math.dist(f.point()[:2], b[:2])) for f in feet])


def gunships(name, m, entities):
    tracks = {e.name: e for e in entities if e.kind == "path_track"}
    for i, e in enumerate(entities):
        if e.kind == "npc_combinegunship":
            got = list(orders_to(entities, e))
            print("  #%d %s bits %d; told %s" % (i, e.name, e.flags, dict(Counter(o[2] for _, o in got))))
            print("     says", ["%s -> %s %s" % o[:3] for o in e.out])
            print("     hates or not:", [(r.keys["target"], r.keys["disposition"], r.keys.get("rank")) for r in entities if r.kind == "ai_relationship" and r.keys["subject"].lower() in (e.name, e.kind)])
            for start in sorted({o[3].lower() for _, o in got if o[2].lower() == "settrack"}):
                way, ring = follow(tracks, start)
                points = [tracks[t].point() for t in way]
                long = sum(math.dist(a, b) for a, b in zip(points, points[1:] + points[:1] * ring))
                if points:
                    print("     from %s: %d points, %d long, heights %d...%d%s" % (start, len(way), long, min(p[2] for p in points), max(p[2] for p in points), ", a ring" if ring else ""))
        elif e.kind == "info_target_gunshipcrash":
            print("  #%d place to crash %s" % (i, place(m, e)))


def guns(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind.startswith("func_tank"):
            print("  #%d %s %s bits %d: %s; told %s; for %s" % (i, e.name, place(m, e), e.flags, " ".join(e.keys.get(k, "-") for k in GUN), sorted({"%s by %s" % (o[2], x.kind) for x, o in orders_to(entities, e)}), e.keys.get("npc_man_point")))
        elif e.kind in ("npc_enemyfinder", "npc_turret_floor"):
            print("  #%d %s %s bits %d %s" % (i, e.kind, e.name, e.flags, {k: e.keys[k] for k in ("squadname", "maxsearchdist", "fieldofview") if k in e.keys}))


def supplies(name, m, entities):
    for i, e in enumerate(entities):
        crate = e.kind == "item_ammo_crate" and e.keys.get("ammotype") in ("3", "2", "5", "8")
        box = e.kind == "item_item_crate" and re.search("rpg|crossbow|ar2", e.keys.get("itemclass", ""))
        if crate or box or re.fullmatch("weapon_(ar2|rpg|crossbow)|item_(rpg_round|ammo_ar2.*|ammo_crossbow)", e.kind):
            print("  #%d %s%s %s%s" % (i, e.kind, " " + (e.keys.get("ammotype") or "") if crate else " " + e.keys["itemclass"] if box else "", place(m, e), " bits %d" % e.flags if e.flags else ""))


def citizens(name, m, entities):
    for i, e in enumerate(entities):
        gun = e.keys.get("additionalequipment", "0")
        if e.kind == "npc_citizen" and gun not in ("0", ""):
            print("  #%d %s %s, %s, %s %s, dies: %s" % (i, e.name, gun, [w for b, w in LETS.items() if e.flags & b], e.keys.get("ammosupply"), e.keys.get("ammoamount"), ["%s %s" % o[1:3] for o in e.out if o[0].lower() == "ondeath"]))
        elif e.kind == "ai_goal_follow" or e.kind == "ai_goal_standoff":
            print("  #%d %s of %s after %s, %s; told %s" % (i, e.kind, e.keys.get("actor"), e.keys.get("goal"), {k: e.keys[k] for k in ("formation", "aggressiveness", "playerbattleline", "stayatcover", "hintgroupchangereaction") if k in e.keys}, ["%s by %s" % (o[2], x.name or x.kind) for x, o in sends_all(entities, e)]))


def sends_all(entities, e):
    return [found for what in ("activate", "deactivate", "kill") for found in sends(entities, e.name, what)]


def heads(game):
    """how far a gun or a head turns: the ends of the poses that are mixed"""
    for path in ("gunship", "combine_dropship_container", "combine_turrets/floor_turret", "props_combine/bunker_gun01"):
        s = check_airboat.Skeleton(game, "models/%s.mdl" % path)
        print("  ", path, {q["name"]: [round(v) for v in q["ends"]] for q in s.sequences if tuple(q["grid"]) != (1, 1)})


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    parts = {f.__name__: f for f in (soldiers, landings, gunships, guns, supplies, citizens)}
    g = Game(sys.argv[1])
    coast = {n: v for n, v in sorted(load(g).items()) if n.startswith("d2_coast") or n == "d2_prison_01"}
    assert len(coast) == 11 and sum(e.kind == "npc_combine_s" for _, es in coast.values() for e in es) == 160
    for part in sys.argv[2:] or [*parts, "heads"]:
        if part == "heads":
            heads(g)
            continue
        for name, (m, entities) in coast.items():
            print("==", part, name)
            parts[part](name, m, entities)
