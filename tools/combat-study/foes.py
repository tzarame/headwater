"""What maps and models say for numbers of enemies that no file names: docs/behaviour/enemies.md (3.3, 7, 8, 13, 17) and helicopter.md (3.1, 16). Holds no game data.

python3 -P tools/combat-study/foes.py "<folder that holds hl2>" [part ...]      the parts are the functions at the end; sand, chopper and lift take up to a minute each, the others a few seconds
"""
import collections
import importlib.util
import math
import os
import re
import statistics
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("sound-study", "model-study", "map-study", "physics-study", "light-study", "vehicle-study")]
from bodies import Scene, dot  # noqa: E402
from check_maps import load  # noqa: E402
from check_sounds import Sounds, chunks  # noqa: E402
from gamefiles import Game  # noqa: E402
from helicopters import Open, follow, in_sight  # noqa: E402
from moves import seconds  # noqa: E402
from reasons import every, movement, on_player, share, wall  # noqa: E402

_spec = importlib.util.spec_from_file_location("graphs_of_people", os.path.join(HERE, "..", "acting-study", "ways.py"))      # vehicle-study has a ways.py too
graphs = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(graphs)

Counter = collections.Counter
RUN = 184      # a person of the game runs so fast


def around(m, p, far, count=16):
    """how far the walls are from a point, all around it"""
    ways = [(math.cos(2 * math.pi * k / count), math.sin(2 * math.pi * k / count)) for k in range(count)]
    return [wall(m, p, (p[0] + far * x, p[1] + far * y, p[2])) or far for x, y in ways]


def scanners(game, maps):
    """the speeds that maps give to scanners, and how long a round of their ways is then"""
    speeds = Counter()
    for name, (_, entities) in maps.items():
        tracks = {e.name: e for e in entities if e.kind in ("path_corner", "path_track")}
        for e in entities:
            given = [o[3] for o in e.out if o[2].lower() == "inputsetflightspeed"]
            speeds.update(given)
            orders = {o[1].lower() for o in e.out if o[2].lower() == "startschedule"}
            for order in (x for x in entities if given and x.name in orders):
                way, ring = follow(tracks, order.keys["goalent"].lower())
                points = [tracks[w].point() for w in way]
                long = sum(math.dist(a, b) for a, b in zip(points, points[1:] + points[:1] * ring))
                print("  %s %s: %d points%s, %.0f long, %.0f s at %s" % (name, e.name, len(way), ", a ring" if ring else "", long, long / float(given[0]), given[0]))
    print("  speeds:", dict(speeds))
    assert speeds == {"300": 12, "200": 1}


def manhack(game, maps):
    """how wide it is where manhacks fly, and the fastest flight whose circle fits in there when it turns 180 degrees a second"""
    wide, seen = [], []
    for name in "d1_canals_03", "d1_canals_05", "d1_canals_07", "d2_prison_07", "d3_c17_08", "d2_prison_03", "d3_citadel_04":
        m, entities = maps[name]
        homes = [e.point() for e in entities if e.kind == "npc_manhack" or "maker" in e.kind and "manhack" in str(e.keys)]
        nodes = graphs.read_graph(game.read("maps/graphs/%s.ain" % name))[2]
        people = [(*n["place"][:2], n["place"][2] + 60) for n in nodes if n["kind"] == 2]
        for p in people + [n["place"] for n in nodes if n["kind"] == 3]:
            if any(math.dist(p, h) < 600 for h in homes):
                d = around(m, p, 2000)
                wide += [min(d[k] + d[k + 8] for k in range(8))]
        for h in homes:
            seen += [max(s) for s in [[math.dist(h, p) for p in people if math.dist(h, p) < 1500 and wall(m, h, p) is None]] if s]
    wide = [w for w in wide if w > 0]
    fits = {v: sum(w >= 2 * v / math.pi + 32 for w in wide) / len(wide) for v in (184, 200, 250, 280, 300, 350)}
    print("  %d places, free width: quarter %.0f, third %.0f, middle %.0f" % (len(wide), *share(wide, 0.25, 0.33, 0.5)), "| its circle fits:", {v: "%.0f%%" % (100 * f) for v, f in fits.items()})
    first = statistics.median(seen)
    print("  first seen from %.0f; from there until it touches:" % first, {v: "%.1f s" % ((first - 380) / v + 380 / 400) for v in (200, 250, 300)}, "five shots of a pistol take 1.6")
    assert fits[250] > 2 / 3 > fits[280]


def posts(game, maps):
    """circles that the authors gave to policemen on a post, how far from the others one can pass, and from where one says that the player shall go away"""
    circles = [float(e.keys["policeradius"]) for n, e in every(maps, "ai_goal_police") if n != "intro"]
    free = []
    for name in "d1_trainstation_01", "d1_trainstation_02":
        m, entities = maps[name]
        posted = {o[1].lower() for e in entities for o in e.out if o[2].lower() == "setpolicegoal"}
        for e in entities:
            if e.kind == "npc_metropolice" and not e.flags & 2048 and e.name not in posted:
                d = around(m, (*e.point()[:2], e.point()[2] + 40), 800)
                k = min(range(8), key=lambda k: d[k] + d[k + 8])
                free.append(max(d[k], d[k + 8]) - 16)
    print("  %d posts: %s" % (len(circles), sorted(circles)))
    print("  %d without a post; past them one can keep away by: %s" % (len(free), sorted(round(f) for f in free)))
    print("  a circle of 96 holds %d of the posts, %d can be passed outside of it; straight through it takes %.1f s" % (sum(c <= 96 for c in circles), sum(f >= 96 for f in free), 2 * 96 / RUN))
    spoken = []
    for line in game.read("scripts/sentences.txt").decode("latin1").splitlines():
        said = re.match(r"METROPOLICE_IDLE_HARASS_PLAYER\d+ (\S+/)\(v(\d+)\) (on1 .*?) *\{", line)      # on1: said to the player himself, on2: a report by radio
        if said:
            files = [dict(reversed(list(chunks(game.read("sound/%s%s.wav" % (said[1], word)))))) for word in said[3].split()]
            spoken.append((sum(len(f[b"data"]) / struct.unpack_from("<HHII", f[b"fmt "])[3] for f in files), int(said[2]) / 100))
    voice = Sounds(game).entries["npc_metropolice.sentenceparameters"]
    clear = 280 / 0.5 * float(voice["volume"]) * spoken[0][1]      # 90 dB fall off by 0.5: sound.md, 6.3; heard from there: enemies.md, 2.3
    long = statistics.fmean(s for s, _ in spoken)
    print("  %d phrases to the player, %.2f to %.2f s, %.2f on average: who runs towards the policeman has heard it before 96 if it begins at %.0f; at %s it is clearly heard up to %.0f" % (
        len(spoken), min(spoken)[0], max(spoken)[0], long, 96 + RUN * long, voice["soundlevel"], clear))
    assert len(spoken) == 5 and voice["soundlevel"] == "SNDLVL_90dB" and max(circles) < 96 + RUN * long < 300 < clear
    assert sum(c <= 96 for c in circles) == 21 and sum(f < 96 for f in free) == 1


def touches(bodies, low, high):
    middle, half = [(a + b) / 2 for a, b in zip(low, high)], [(b - a) / 2 for a, b in zip(low, high)]
    return any(all(b.low[k] < high[k] and b.high[k] > low[k] for k in range(3)) and
               all(dot(n, middle) - sum(abs(v) * h for v, h in zip(n, half)) < max(dot(n, p) for p in b.points) - 0.02 for n in b.normals) for b in bodies)


def sand(game, maps):
    """what is in the way at the points where antlions come out (hinttype 400)"""
    count, near = Counter(), []
    for name, (m, entities) in maps.items():
        points = [e for e in entities if e.keys.get("hinttype") == "400"]
        if not points:
            continue
        scene = Scene(game, m, entities, {})
        thumpers = [(e.point(), float(e.keys.get("effectradius") or 1000)) for e in entities if e.kind == "prop_thumper"]
        for e in points:
            x, y, z = e.point()
            others = [math.dist((x, y, z), o.point()) for o in points if o is not e and o.keys.get("group") == e.keys.get("group")]
            near += [min(others)] if others else []
            floor = wall(m, (x, y, z), (x, y, z - 200))
            low, high = (x - 40, y - 40, z - min(floor or 0, 60) + 24), (x + 40, y + 40, z + 24)
            count["all"] += 1
            count["a wall or a still thing is within the box"] += any(touches(t.bodies, low, high) for t in scene.still.near(low, high))
            plug = [t for t in scene.moving if touches(t.bodies, (low[0], low[1], low[2] - 40), high)]
            count["a concrete plug lies on it"] += any("spawnplug" in t.entity.keys.get("model", "") for t in plug)
            count["another thing that moves lies on it"] += any("spawnplug" not in t.entity.keys.get("model", "") for t in plug)
            count["in the circle of a thumper"] += any(math.dist(p, (x, y, z)) < r for p, r in thumpers)
    print("  ", dict(count), "| to the next point of the group: least %.0f, tenth %.0f, middle %.0f" % tuple(share(near, 0, 0.1, 0.5)))
    relays = [e for _, e in every(maps, "logic_relay") if any("spawnplug" in o[1].lower() and o[2].lower() == "break" and o[4] == "0" for o in e.out)]
    after = [e for e in relays if any(o[2].lower() == "spawn" and float(o[4]) > 0 for o in e.out)]
    print("   relays that break a plug: %d, of them let an antlion out right after that: %d" % (len(relays), len(after)))
    assert count["all"] == 320 and count["a wall or a still thing is within the box"] > 40 and count["a concrete plug lies on it"] > 20 and len(after) == len(relays)


def guard(game, maps):
    """what a blow of the antlion guard has to do to a soldier so that it outlives the fights that the maps give it"""
    entities = maps["d2_prison_05"][1]
    men = [e.keys["additionalequipment"] for e in entities if e.kind == "npc_combine_s" and re.fullmatch(r"cafe_soldier_\d", e.name)]
    counter = next(e for e in entities if e.name == "guard_fight_death_counter")
    print("  d2_prison_05: %d soldiers %s; after the death of %s of them the map orders the guard to go back" % (len(men), sorted(men), counter.keys["max"]))
    assert len(men) == int(counter.keys["max"]) == 5
    blow = seconds(movement(game, "models/antlion_guard.mdl", "shove")[2])
    for name, count, second, health in ("d2_prison_05", 5, 7 * 3 / 1.5 + 4.5 * 3 / (4.5 * 0.13 + 1.5), 500), ("d2_prison_03, on the camera", 3, 2 * 4.5 * 3 / (4.5 * 0.13 + 1.5), 250):
        left = {harm: health - second * count * (blow * math.ceil(50 / harm) + 500 / 332) for harm in (10, 20, 25, 50)}
        print("  %s: two soldiers of %d take %.0f a second; health of the guard after the last one, by the harm of a blow: %s" % (name, count, second, {h: round(v) for h, v in left.items()}))
        assert left[50] > 0 > left[10]


def bait(game, maps):
    """how far a player throws bugbait, and from how far the antlions know of things"""
    ranges = {g: max(math.cos(a) * 922 * (922 * math.sin(a) + math.sqrt((922 * math.sin(a)) ** 2 + 2 * g * 64)) / g for a in (math.radians(k) for k in range(90))) for g in (600, 700)}
    print("  the farthest throw, by gravity:", {g: round(v) for g, v in ranges.items()}, "| with an antlion 250 behind the player: %.0f" % (max(ranges.values()) + 250))
    own = Counter((n, e.keys.get("eludedist"), e.keys.get("ignorebugbait")) for n, e in every(maps, "npc_antlion") if "npc_antlionguard" != e.kind and "maker" not in e.kind and n >= "d2_coast_12")
    for key, times in sorted(own.items()):
        print("  %s: eludedist %s, ignorebugbait %s: %d" % (*key, times))
    assert max(ranges.values()) + 250 < 2048


def extract(game, maps):
    """when the vortigaunt begins at the body of the guard"""
    for e in maps["d2_coast_11"][1]:
        if e.name in ("aisc_vort_lead_to_guard", "aisc_vort_begin_extract"):
            print("  %s: he is nearer than %s to %s, the player nearer than %s to him, 0 is not asked; times out after %s" % (e.name, e.keys["actortargetproximity"], e.keys["target"], e.keys["playeractorproximity"], e.keys.get("maxtimeout", "never")))
    assert e and next(x for x in maps["d2_coast_11"][1] if x.name == "aisc_vort_begin_extract").keys["playeractorproximity"] == "256"


def rolled(t, top, pull=450):
    """how far a rollermine gets in t seconds from rest: friction 0.7 of its surface with 0.8 of the ground at gravity 600"""
    t = max(0, t)
    return pull * t * t / 2 if t < top / pull else top * t - top * top / 2 / pull


def mines(game, maps):
    """how early a buried rollermine has to wake for a car, and for a player on foot"""
    print("  keys that make it see farther:", Counter(e.keys["uniformsightdist"] for _, e in every(maps, "npc_rollermine") if "uniformsightdist" in e.keys) or "none")
    aside = lambda way, speed: rolled(way / speed - 0.5, 700)
    for way in 600, 800, 1000, 1200, 1500, 2048:
        print("  woken by a car %d away: rolls so far aside before the car is there: at 616 %.0f, with boost, 880, %.0f" % (way, aside(way, 616), aside(way, 880)))
    ready = 0.4 + sum(seconds(movement(game, "models/weapons/v_physcannon.mdl", n)[2]) for n in ("holster", "draw"))
    touch = lambda way: next(t / 100 for t in range(1000) if rolled(t / 100 - 0.5, 400) >= way - 27)
    for way in 200, 250, 300, 350, 400, 500:
        print("  woken by a walker %d away: touches after %.2f s, the gravity gun is ready after %.2f" % (way, touch(way), ready))
    assert aside(1000, 616) < 448 - 42 < aside(1200, 616) and touch(300) < ready < touch(350)      # 448: the farthest brink from a mine, buggy.py ... cliffs


def chopper(game, maps):
    """how many bullets of a burst of the helicopter hit on d1_canals_02, how far cover is there, and what the wheel of d1_canals_13 costs"""
    m, entities = maps["d1_canals_02"]
    floors, tracks = Open(game, "d1_canals_02"), {e.name: e for e in entities if e.kind == "path_track"}
    ring = max((follow(tracks, n)[0] for n, e in tracks.items() if [round(v) for v in e.point()[:2]] == [-124, -504]), key=len)
    ring = [tracks[n].point() for n in ring]
    opened, hidden = [], []
    for x in range(-640, 2560, 96):
        for y in range(-1856, 1088, 96):
            for floor, _ in floors.spaces((x // 32, y // 32)):
                if -900 < floor < -480:
                    chest = x + 16, y + 16, floor + 47
                    far = max(ring, key=lambda p: math.dist(p, chest))
                    (opened if in_sight(floors, far, chest) else hidden).append((chest, math.dist(far, chest)))
    cover = [min(math.dist(c, h) for h, _ in hidden) for c, _ in opened]
    ways = [w for _, w in opened]
    print("  %d open places: the helicopter is %.0f, %.0f, %.0f away (tenth, middle, nine of ten); to cover: middle %.0f, at most %.0f" % (len(ways), *share(ways, 0.1, 0.5, 0.9), *share(cover, 0.5, 1)))
    aimed, turn = 26 - 0.4 * 13.3, 1.6 + 1.94 + 2      # bullets after the run of the burst towards the player; charge, burst, pause
    for cone in 1, 1.5, 2, 3:
        hits = [aimed * on_player(w, cone) for w in ways]
        few = statistics.fmean(min(8, h) for h in hits)
        print("  cone %.1f: %.1f hits of 26 in the middle of the open places, 100 health in %.0f s, with 8 hits at most in %.0f s; at 880, the wheel: %.1f hits; at 3000: %.1f" % (
            cone, statistics.fmean(hits), turn * 100 / 3 / statistics.fmean(hits), turn * 100 / 3 / few, aimed * on_player(880, cone), aimed * on_player(3000, cone)))
        assert cone != 1.5 or 25 < turn * 100 / 3 / few < 35
    for name, long in ("d1_canals_09", 33911), ("d1_canals_10", 58089):
        bursts = [long / v / turn for v in (598, 420)]
        print("  %s: %.0f to %.0f bursts on the way; harm at 2 hits each %.0f to %.0f, at 8 hits %.0f to %.0f" % (name, *bursts, *(b * 6 for b in bursts), *(b * 24 for b in bursts)))
    print("  the wheel takes 11.7 s, that is two bursts: %.0f health with 8 hits at most, %.0f without a limit, %.0f with a cone of 1 degree too" % tuple(2 * 3 * h for h in (8, aimed * on_player(880, 1.5), aimed * on_player(880, 1))))
    assert 2 * 24 < 100 < 2 * 3 * aimed * on_player(880, 1)


def lift(game, maps):
    """how long a turret in the floor of d3_c17_10b has to stay up after the player hid, so that his grenade still gets into the pit"""
    floors, entities = Open(game, "d3_c17_10b"), maps["d3_c17_10b"][1]
    nodes = [e.point() for e in entities if e.kind.startswith("info_node") and "origin" in e.keys]
    hands = 0.3 + seconds(movement(game, "models/weapons/v_grenade.mdl", "draw")[2]) + 0.20 + 0.10
    for e in entities:
        if e.kind == "npc_turret_ground":
            x, y, z = e.point()
            front = float(e.keys["angles"].split()[1])
            near = [p for p in nodes if math.dist(p, (x, y, z)) < 1400 and abs(p[2] - z) < 120]
            aside = lambda p: abs((math.degrees(math.atan2(p[1] - y, p[0] - x)) - front + 180) % 360 - 180)
            seen = [p for p in near if aside(p) <= 60 and in_sight(floors, (x, y, z + 13), (*p[:2], p[2] + 50))]
            throws = [math.dist(min((q for q in near if q not in seen), key=lambda q: math.dist(p, q)), (x, y, z)) for p in seen]
            late = hands + max(throws) / 900
            print("  %s: from the nearest cover to it %.0f, at most %.0f; weapon away, grenade out, swing, flight: %.1f s, at most %.1f" % (e.name, statistics.median(throws), max(throws), hands + statistics.median(throws) / 900, late))
            assert late + 0.4 < 4


def trap(game, maps):
    """what the turrets in the ceiling of d3_c17_10b have, and whether their room ever opens again"""
    entities = maps["d3_c17_10b"][1]
    for e in entities:
        if e.kind == "npc_turret_ceiling":
            print("  %s bits %d, minhealthdmg %s, says %d, told %s" % (e.name, e.flags, e.keys.get("minhealthdmg"), len(e.out), sorted({o[2] for x in entities for o in x.out if o[1].lower() == e.name})))
    told = {n: sorted({(x.name, o[2]) for x in entities for o in x.out if o[1].lower() == n}) for n in ("s_room_doors", "s_room_panelswitch")}
    print("  the doors and the button of the room are told:", told)
    print("  files of the model:", sorted(p.rsplit(".", 1)[1] for p in game.index if p.startswith("models/combine_turrets/ceiling_turret.")))
    assert {o for _, o in told["s_room_doors"]} == {"Close"} and {o for _, o in told["s_room_panelswitch"]} == {"Lock"}


PARTS = [scanners, manhack, posts, sand, guard, bait, extract, mines, chopper, lift, trap]

if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    one = Game(sys.argv[1])
    all_maps = load(one)
    for part in PARTS:
        if len(sys.argv) == 2 or part.__name__ in sys.argv[2:]:
            print("==", part.__name__)
            part(one, all_maps)
