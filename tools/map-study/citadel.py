"""The citadel and Breen's map: rides on rails with their lengths and seconds, brushes that hold somebody back, balls and what they switch, who gives and
takes weapons, scenes with their lengths, enemies, chargers, the clock of the last fight and the credits. Repeats the numbers of
docs/behaviour/way-citadel.md. Holds no game data.

python3 -P tools/map-study/citadel.py "<folder that holds hl2>" [count] [rides] [holds] [balls] [gun] [scenes] [credits]      8 seconds
"""
import collections
import math
import os
import re
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
import city  # noqa: E402
import prison  # noqa: E402
from check_maps import Game, load  # noqa: E402
from coast import place  # noqa: E402

Counter = collections.Counter


TELEPORT = 16  # bit of a path_track: the train is put here and does not drive
# where the pod of the player goes on after a branch that a trigger opens, and how fast it comes there
BRANCHES = {"d3_citadel_01": ("player_track1", 100), "d3_citadel_05": ("pod_02_track0", 100)}


def ride(entities, first, speed):
    """[(way, seconds without stops, number, place, speed there, its signals)] along the points of a rail"""
    points = {}
    for i, e in enumerate(entities):
        points.setdefault(e.name, (i, e))
    name, way, seconds, out, seen = first.lower(), 0.0, 0.0, [], set()
    while name in points and name not in seen and "origin" in points[name][1].keys:
        seen.add(name)
        i, e = points[name]
        if out and not e.flags & TELEPORT:
            step = math.dist(out[-1][3], e.point())
            way, seconds = way + step, seconds + (step / speed if speed else 0)
        speed = float(e.keys.get("speed") or 0) or speed  # a point says how fast to go on from it
        out.append((way, seconds, i, e.point(), speed, e.out))
        name = e.keys.get("target", "").lower()
    return out


def speed(train):
    return float(train.keys.get("speed") or 0) or float(train.keys.get("startspeed") or 0)


def rides(name, m, entities):
    trains = [("#%d %s" % (i, e.name), e.keys.get("target", ""), speed(e)) for i, e in enumerate(entities) if e.kind == "func_tracktrain"]
    for title, first, fast in trains + [("branch " + b[0], *b) for n, b in BRANCHES.items() if n == name]:
        r = ride(entities, first, fast)
        if r:
            print("  %s: %d points, %d units, %.0f s, fastest %d" % (title, len(r), r[-1][0], r[-1][1], max(p[4] for p in r)))
            for way, seconds, n, at, now, out in r:
                if out and re.search("player|lift|branch", title):
                    print("      %d units, %.1f s, #%d (%d, %d, %d) then %d a second: %s" % (way, seconds, n, *at, now, ["%s.%s(%s)+%s" % (o[1], o[2], o[3], o[4]) for o in out][:6]))


def balls(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "func_combine_ball_spawner":
            city.tell(m, i, e, "ballcount", "minspeed", "maxspeed", "ballrespawntime")
            for o in e.out:
                print("       %s > %s.%s" % (o[0], o[1], o[2]))


def gun(name, m, entities):
    kinds = ("trigger_weapon_strip", "trigger_weapon_dissolve", "player_weaponstrip", "env_global", "item_suitcharger", "item_healthcharger", "game_weapon_manager", "game_ragdoll_manager", "weapon_physcannon", "point_clientcommand", "info_teleporter_countdown", "player_loadsaved")
    for i, e in enumerate(entities):
        if e.kind in kinds:
            city.tell(m, i, e, "globalstate", "initialstate", "startdisabled", "killweapons", "weaponname", "maxpieces", "maxragdollcount")
            for w in city.ways(entities, e.name) if e.name else []:
                print("       <- #%d %s.%s %s(%s) +%s" % w)


def credits(name, m, entities):
    if name != city.LAST[-1]:
        return
    words = GAME.read("scripts/credits.txt").decode("latin-1")
    for part, body in re.findall(r'"?(\w+)"?\s*\{([^{}]*)\}', words):
        rows = re.findall(r'"([^"]*)"\s+"([^"]*)"', body)
        print("  %s: %d lines, second words %s" % (part, len(rows), dict(rows) if part == "CreditsParams" else dict(Counter(v for _, v in rows))))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    GAME = Game(sys.argv[1])
    maps, prison.EVERY = load(GAME), prison.acting.read_all(GAME)
    parts = {f.__name__: f for f in (city.count, rides, city.holds, balls, gun, prison.scenes, credits)}
    last = maps[city.LAST[-1]][1]
    assert round(ride(last, "path_lift_start_1", 8)[-1][0]) == 1424
    for part in sys.argv[2:] or parts:
        for n in city.LAST:
            print("==", part, n)
            parts[part](n, *maps[n])
