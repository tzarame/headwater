"""Settles open questions of docs/behaviour/map-logic.md, 3.2, 3.3, 3.6, 3.8 and 8, way-eli-town.md, 2.4, 2.5 and 4, acting.md, 2.2 and 5.1, map-transition.md, 3, and docs/formats/bsp-v20.md, 15, by looking at every map. Each part ends with asserts, so
it fails when a fact no longer holds. Holds no game data.

python3 -P tools/map-study/questions.py "<folder that holds hl2>" [doors] [makers] [buttons] [ends] [gaps] [raven] [sizes] [crossing] [locks] [pushes] [levers] [crouching] [microphones] [stops] [shakes] [hints] [jumps] [orders] [zeros] [spin] [starts]      9 seconds
"""
import collections
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "physics-study", "acting-study", "combat-study")]
import anim  # noqa: E402
import bodies  # noqa: E402
import model  # noqa: E402
import moves  # noqa: E402
import ways  # noqa: E402
from check_maps import Game, load  # noqa: E402

DOORS = ("func_door", "func_door_rotating")
MAKERS = ("npc_maker", "npc_template_maker")
START_OPEN, TOGGLE, STILL, ENDLESS = 1, 32, 1, 32  # bits of a door, a door, a button, a maker


def key(e, name):
    return next((v for k, v in e.keys.items() if k.lower() == name), None)


def each(maps, kinds):
    """(map, number, entity, what comes to it: [(sender, connection)])"""
    for name in sorted(maps):
        entities = maps[name][1]
        coming = collections.defaultdict(list)
        for e in entities:
            for o in e.out:
                coming[o[1].lower()].append((e, o))
        for i, e in enumerate(entities):
            if e.kind in kinds:
                yield name, i, e, coming[e.name] if e.name else []


def words(coming):
    return {o[2].lower() for _, o in coming}


def doors(game, maps):
    """bit 1: which output comes at the end of the first way; bit 32: does the door shut itself"""
    needs = collections.defaultdict(set)
    for name, i, e, coming in each(maps, DOORS):
        outs, ins = {o[0].lower() for o in e.out}, words(coming)
        if e.flags & START_OPEN and outs & {"onfullyopen", "onfullyclosed", "onopen", "onclose"}:
            print("bit 1  %s #%d %s %s: comes %s, sends %s" % (name, i, e.kind, e.name, sorted(ins) or "the use key", sorted(outs)))
            if "open" not in ins and "toggle" not in ins:  # nothing but the first way is certain
                needs[e.kind] |= {(name, o) for o in outs}
    for case in (("d3_c17_11", "onfullyopen"), ("d2_coast_10", "onfullyopen"), ("d1_canals_08", "onclose"), ("d2_coast_08", "onclose")):
        assert case in needs["func_door"]
    assert ("d2_coast_04", "onfullyclosed") in needs["func_door_rotating"]
    waiting = [(name, i, e.name, words(coming)) for name, i, e, coming in each(maps, DOORS) if e.flags & TOGGLE and float(e.keys.get("wait") or 0) > 0]
    once = [d for d in waiting if d[3] == {"open"}]
    print("bit 32 and wait > 0: %d doors, only opened and never shut by the map: %d" % (len(waiting), len(once)))
    assert {("d1_eli_01", "airlock_door"), ("d1_eli_01", "ele_door_b_r"), ("d1_eli_02", "door_gravgun_case_temp"), ("d2_prison_04", "exit_gate")} <= {(d[0], d[2]) for d in once}


def makers(game, maps):
    """does Spawn work on a maker that is off, does MaxNPCCount hold it back"""
    off, raised = 0, []
    for name, i, e, coming in each(maps, MAKERS):
        ins = words(coming)
        if "spawn" not in ins:
            continue
        off += key(e, "startdisabled") == "1" and not ins & {"enable", "toggle"}
        pattern = (key(e, "templatename") or "").lower()
        again = any(b.name == pattern and o[0].lower() == "ondeath" and o[2].lower() == "spawn" for b, o in coming) and pattern
        if again and not e.flags & ENDLESS:
            raised.append((name, i, int(key(e, "maxnpccount") or 0)))
    first = [n for name, _, n in raised if name.startswith("d1_")]
    print("off, get Spawn and never Enable: %d; called again by their own dead: %d, on the first maps MaxNPCCount %s" % (off, len(raised), first))
    assert off > 500 and first and min(first) > 1


def buttons(game, maps):
    """buttons that do not move and send nothing but OnIn and OnOut"""
    found = [(name, i, e.name) for name, i, e, _ in each(maps, ("func_button",)) if e.flags & STILL and e.out and {o[0].lower() for o in e.out} <= {"onin", "onout"}]
    print("still buttons with nothing but OnIn and OnOut:", found)
    assert len({f[0] for f in found}) >= 3


def ends(game, maps):
    """triggers that send OnEndTouch and are switched off or removed"""
    found = [(name, i, e.name, sorted(words(coming) & {"disable", "kill"})) for name, i, e, coming in each(maps, ("trigger_multiple", "trigger_once", "trigger_look"))
             if any(o[0].lower() == "onendtouch" for o in e.out) and words(coming) & {"disable", "kill"}]
    print("triggers with OnEndTouch that are switched off or removed: %d, on the first maps:" % len(found), *[f for f in found if f[0].startswith("d1_")], sep="\n  ")


def shape(game, path, angles, place):
    rows = bodies.turn(angles)
    return [bodies.from_triangles(p).moved(rows, place) for p in model.read_phy(game.read(path.lower()[:-3] + "phy"))["pieces"]]


def box(low, high):
    axes = [(1, 0, 0), (0, 1, 0), (0, 0, 1)]
    return bodies.Body([(x, y, z) for x in (low[0], high[0]) for y in (low[1], high[1]) for z in (low[2], high[2])], axes + [tuple(-v for v in a) for a in axes], axes)


def widest(things, along, y, z, tall):
    """the widest box that gets through the things somewhere between the two ends"""
    best = 0
    for wide in range(8, 65):
        for x in range(along[0], along[1] + 1):
            me = box((x - wide / 2, y[0], z), (x + wide / 2, y[1], z + tall))
            if all(any(b.low[i] >= me.high[i] or b.high[i] <= me.low[i] for i in range(3)) or bodies.cut(me, b) < 0.05 for b in things):
                best = wide
                break
    return best


def gaps(game, maps):
    """the cabinet in the tunnel of d1_eli_02; the sheets of iron on d1_town_01"""
    m, entities = maps["d1_eli_02"]
    cabinet = entities[1080]
    angles = [float(v) for v in cabinet.keys["angles"].split()]
    closet = shape(game, cabinet.keys["model"], angles, cabinet.point())
    fence = [b for p in m.props if "interior_fence002" in p["model"] and math.dist(p["origin"], cabinet.point()) < 90 for b in shape(game, p["model"], p["angles"], p["origin"])]
    walls = [-3168, -3039]
    free = [widest(things, (walls[0] + 4, walls[1] - 4), (3370, 3425), -2985, 36) for things in (fence, fence + closet)]
    print("d1_eli_02, opening in the fence: %d wide, with the cabinet in front of it %d; its name %r, bits %d" % (*free, cabinet.name, cabinet.flags))
    assert free[0] > 40 and free[1] < 20 and not cabinet.name and not cabinet.flags & 9
    entities = maps["d1_town_01"][1]
    sheets = [b for i in (436, 437, 438, 477) for b in shape(game, entities[i].keys["model"], [float(v) for v in entities[i].keys["angles"].split()], entities[i].point())]
    wide = widest(sheets, (940, 1050), (-300, -256), -3672, 36)
    print("d1_town_01, between the sheets of iron: %d wide" % wide)
    assert 26 <= wide < 30


def raven(game, maps):
    """how high the door to Ravenholm is, second by second"""
    bones = anim.Skeleton(game, "models/props_lab/ravendoor.mdl")
    body = [v for p in model.read_phy(game.read("models/props_lab/ravendoor.phy"))["pieces"] for v in p[0].values()]
    for name in ("ravendoor_open", "ravendoor_drop"):
        a = next(a for a in bones.animations if a["name"].lower().endswith(name))
        low = []
        for f in range(a["frames"]):
            bone = anim.matrices(bones.bones, bones.pose(a, f))[0]
            low.append(min(anim.apply(bone, v)[2] for v in body))
        print(name, " ".join("%.1f:%d" % (f / a["fps"], round(v)) for f, v in enumerate(low) if f % 6 == 0 or f == len(low) - 1),
              *["; over %d: %.2f to %.2f" % (n, *[at / a["fps"] for at in (min(f for f, v in enumerate(low) if v > n), max(f for f, v in enumerate(low) if v > n))]) for n in (36, 72)])
        assert round(max(low[0], low[-1])) == 96


def sizes(game, maps):
    """where the feet of each of the ten sizes of a body are in a node on the ground, against the size of a person"""
    shift = [collections.Counter() for _ in range(10)]
    for name in maps:
        for node in ways.read_graph(game.read("maps/graphs/%s.ain" % name))[2]:
            if node["kind"] == 2:
                for k, z in enumerate(node["feet"]):
                    shift[k][round(z - node["feet"][0])] += 1
    usual = [c.most_common(1)[0][0] for c in shift]
    print("shift of the feet by size:", usual)
    assert {k for k, z in enumerate(usual) if z} >= {1, 6, 8} and usual[1:9:5] == [20, 4]


def crossing(game, maps):
    """ways to another map without a trigger_transition: which loose things stand on both sides, and does the landmark see them"""
    count, wanted, landing = collections.Counter(), [], collections.Counter()
    for a in sorted(maps):
        m, entities = maps[a]
        for t in entities:
            b, name = t.keys.get("map", "").lower(), t.keys.get("landmark", "").lower()
            if t.kind != "trigger_changelevel" or t.flags & 2 or b not in maps or any(e.kind == "trigger_transition" and e.name == name for e in entities):
                continue
            here, there = ([e for e in maps[n][1] if e.kind == "info_landmark" and e.name == name] for n in (a, b))
            if not here or not there:
                continue
            here, there = here[0].point(), there[0].point()
            made = {v.lower() for e in maps[b][1] if e.kind == "point_template" for k, v in e.keys.items() if k.lower().startswith("template")}
            seen = sight(m, here)
            for e in entities:
                if e.kind.startswith(("prop_physics", "prop_door_rotating", "weapon_", "item_")) and not (e.kind.startswith("prop_physics") and e.flags & 8) and "origin" in e.keys and cluster(m, e.point()) in seen:
                    x, y, z = (p + v - u for p, u, v in zip(e.point(), here, there))
                    landing["inside the new map" if cluster(maps[b][0], [x, y, z + 8]) >= 0 else "outside", "farther than 1024" if math.dist(e.point(), here) > 1024 else "near"] += 1
                if not e.kind.startswith(("prop_physics", "prop_door")) or e.kind.startswith("prop_physics") and e.flags & 8:
                    continue
                moved = [p + v - u for p, u, v in zip(e.point(), here, there)]
                for f in maps[b][1]:
                    if f.kind == e.kind and f.keys.get("model", "").lower() == e.keys.get("model", "").lower() and math.dist(f.point(), moved) < 4:
                        kind = "only for a new game" if f.name in made else "same globalname" if e.keys.get("globalname") else "always there"
                        count[kind, "seen" if cluster(m, e.point()) in seen else "hidden"] += 1
                        if f.name in made:
                            wanted.append((a, b, e.keys["model"].split("/")[-1], round(math.dist(e.point(), here))))
                            assert cluster(maps[b][0], [moved[0], moved[1], moved[2] + 8]) >= 0
    print("twins on both sides of a way without a volume:", dict(count))
    print("the new map has them only for a new game (from, to, model, distance to the landmark):", *wanted, sep="\n  ")
    print("loose things that the landmark sees, by the place where they land:", dict(landing))
    assert not count["only for a new game", "hidden"] and count["only for a new game", "seen"] == 10 and count["always there", "seen"] <= 2


def locks(game, maps):
    """what is told to move although it is locked: one sender gives Lock and a move, or it starts locked and nobody ever unlocks it"""
    found = collections.defaultdict(set)
    for name, i, e, coming in each(maps, DOORS + ("prop_door_rotating", "momentary_rot_button")):
        moving = {"setposition"} if e.kind == "momentary_rot_button" else {"open", "close", "toggle"}
        if e.flags & 2048 and words(coming) & moving and not words(coming) & {"unlock", "toggle"}:
            print("%s #%d %s %s starts locked, never unlocked, gets %s" % (name, i, e.kind, e.name, sorted(words(coming))))
            found[e.kind, "from the start"].add((name, e.name))
        by = collections.defaultdict(list)
        for sender, o in coming:
            by[id(sender), o[0].lower()].append((float(o[4] or 0), o[2].lower(), o[3], sender))
        for (_, out), got in by.items():
            turn = abs(float(e.keys.get("distance") or 0)) / float(e.keys.get("speed") or 1) if "setposition" in moving else 0
            for at, word, _, sender in got:
                if word != "lock" or any(w == "unlock" and t >= at for t, w, *_ in got):
                    continue
                for t, w, value, _ in got:
                    if w in moving and w != "open" and t + turn > at or w in moving and t == at:
                        print("%s #%d %s %s: %s of %s sends Lock +%g and %s %s +%g%s" % (name, i, e.kind, e.name, out, sender.name or sender.kind, at, w, value, t, ", the turn takes %.1f s" % turn if turn else ""))
                        found[e.kind, "with a move"].add((name, e.name))
    assert ("d3_breen_01", "rotating_diggerguard") in found["momentary_rot_button", "from the start"] and "d1_town_02a" in {n for n, _ in found["momentary_rot_button", "with a move"]}


def volume(m, e):
    """low and high corner of the brush of an entity"""
    at, o = m.lumps[14][0] + 48 * int(e.keys["model"][1:]), e.point() if "origin" in e.keys else [0, 0, 0]
    v = struct.unpack_from("<6f", m.data, at)
    return [a + b for a, b in zip(v[:3], o)], [a + b for a, b in zip(v[3:], o)]


def pushes(game, maps):
    """does `speed` of a trigger_push, taken as units a second on top of the player, clear its volume in the time that the map leaves; and what the jump on d1_canals_01 needs"""
    short = []
    for name, i, e, coming in each(maps, ("trigger_push",)):
        if not e.flags & 1:
            continue
        (low, high), (pitch, yaw, _) = volume(maps[name][0], e), (math.radians(float(v)) for v in e.keys["pushdir"].split())
        way, speed = abs(math.cos(yaw)) * (high[0] - low[0]) + abs(math.sin(yaw)) * (high[1] - low[1]), float(e.keys["speed"])
        by = collections.defaultdict(dict)
        for sender, o in coming:
            by[id(sender), o[0]][o[2].lower()] = float(o[4] or 0)
        for times in by.values():
            if "enable" in times and times.get("disable", 0) > times["enable"]:
                time = times["disable"] - times["enable"]
                print("%s #%d %s: %.0f to clear in %.2f s at speed %.0f: as units a second %.0f, as units a second squared %.0f" % (name, i, e.name, way, time, speed, speed * time, speed * time * time / 2))
                short += [e.name] if speed * time < way else []
    assert set(short) == {"push_player_end"}
    m, entities = maps["d1_canals_01"]
    push, end = (volume(m, next(e for e in entities if e.kind == k and test(e))) for k, test in (("trigger_push", lambda e: e.name == "trainjump_pushbrush"), ("trigger_once", lambda e: any(o[1].lower() == "trainjump_pushbrush" for o in e.out))))
    roof, ledge, there = push[1][2], 512, push[1][0]
    print("jump from %.0f, %.0f high, to %.0f, %d high; the push of 290 along it ends at %.0f" % (push[0][0], roof, there, ledge, end[0][0]))

    def lands(own, jump, added, kept, gravity, half=15, step=0.001):
        x, z, v, extra, over = push[0][0] + half, roof, math.sqrt(2 * gravity * 46) if jump else 0, 0, False
        while z >= ledge:
            over = over or x + half >= end[0][0]
            extra = added if z < roof and not over else extra * kept
            x, v = x + (own + extra) * step, v - gravity * step
            z += v * step
            if x + half >= there:
                return True
        return False

    for gravity in 600, 700:
        for own, jump in ((150, 0), (150, 1), (300, 0), (300, 1)):
            print("  gravity %d, %s at %d: lands without a push %s, with one that ends at once %s, with one that is kept %s" % (gravity, "jump" if jump else "no jump", own, *(lands(own, jump, *how, gravity) for how in ((0, 0), (290, 0), (290, 1)))))
        assert lands(300, 0, 290, 1, gravity) and not lands(300, 0, 290, 0, gravity) and lands(300, 1, 0, 0, gravity)


def crouching(game, maps):
    """trigger_playermovement: its bits, and whether the floor of the map inside has steps (things are not seen)"""
    for name, i, e, coming in each(maps, ("trigger_playermovement",)):
        m = maps[name][0]
        low, high = volume(m, e)

        def is_solid(x, y, z):
            return struct.unpack_from("<i", m.data, m.lumps[10][0] + (32 if m.version == 20 else 56) * m.leaf((x, y, z))[0])[0] & 1

        def floor(x, y):
            z = low[2] + 40.5
            while z > low[2] - 100 and not is_solid(x, y, z):
                z -= 1
            return z - low[2] + 0.5

        points = {(a, b): floor(low[0] + a * 8 + 1, low[1] + b * 8 + 1) for a in range(int((high[0] - low[0] - 2) // 8) + 1) for b in range(int((high[1] - low[1] - 2) // 8) + 1)}
        step = max((abs(z - points[q]) for (a, b), z in points.items() for q in ((a + 1, b), (a, b + 1)) if q in points), default=0)
        print("%s #%d %s bits %d, %.0f %.0f %.0f, floor %.0f to %.0f above its lower side, largest change within 8 units %.0f, told %s" % (name, i, e.name, e.flags, *(b - a for a, b in zip(low, high)), min(points.values()), max(points.values()), step, sorted(words(coming))))
        assert step < 4 or e.flags & 2048      # a window: its volume is wider than the sill


def microphones(game, maps):
    """env_microphone: those without a speaker are logic; which bits they have"""
    count, plays = collections.Counter(), 0
    for name, i, e, coming in each(maps, ("env_microphone",)):
        if e.keys.get("speakername"):
            plays += 1
            continue
        count[e.flags] += 1
        assert {o[0].lower() for o in e.out} == {"onheardsound"} and e.keys["sensitivity"] == "1"
        print("%s #%d %s bits %d, within %s, told %s" % (name, i, e.name, e.flags, e.keys["maxrange"], sorted(words(coming))))
    print("with a speaker %d, without %s" % (plays, dict(count)))
    assert count == {40: 15, 32: 1, 1: 2}


def levers(game, maps):
    """func_rot_button: what its bits 1 and 2 are"""
    for name, i, e, coming in each(maps, ("func_rot_button",)):
        low, high = volume(maps[name][0], e)
        print("%s #%d %s bits %d, %s degrees at %s, wait %s, size %.0f %.0f %.0f, told %s, sends %s" % (name, i, e.name, e.flags, e.keys["distance"], e.keys["speed"], e.keys["wait"], *(b - a for a, b in zip(low, high)), sorted(words(coming)), sorted({o[0] for o in e.out})))
    turns = []
    for name in "d2_prison_03", "d2_prison_04":
        m, entities = maps[name]
        e = next(e for e in entities if e.name == "gate_lever_1")
        x, y, z = e.point()
        wall = next(s for s in (12, -12) if struct.unpack_from("<i", m.data, m.lumps[10][0] + 32 * m.leaf((x, y + s, z + 4))[0])[0] & 1)
        turns.append((bool(e.flags & 2), wall > 0))
        print("%s: the wall of the lever is at %s y, bit 2 %s; the handle stands up and can only go away from the wall" % (name, "+" if wall > 0 else "-", bool(e.flags & 2)))
    assert turns == [(False, True), (True, False)]


def cluster(m, p):
    return struct.unpack_from("<h", m.data, m.lumps[10][0] + (32 if m.version == 20 else 56) * m.leaf(p)[0] + 4)[0]


def sight(m, p):
    """the clusters that are seen from a place, bsp-v20.md, section 8"""
    d, at = m.data, m.lumps[4][0]
    count, mine, seen, k = struct.unpack_from("<i", d, at)[0], cluster(m, p), set(), 0
    if mine < 0:
        return seen
    q = at + struct.unpack_from("<i", d, at + 4 + 8 * mine)[0]
    while k < count:
        if d[q]:
            seen |= {k + i for i in range(8) if d[q] >> i & 1}
            q, k = q + 1, k + 8
        else:
            q, k = q + 2, k + 8 * d[q + 1]
    return seen


def stops(game, maps):
    """What a train does with the signals of the stop that it stands on when the map begins"""
    halted, wagons, alone = [], [], []
    for name, number, train, orders in each(maps, ("func_tracktrain",)):
        entities = maps[name][1]
        first = next((e for e in entities if e.kind == "path_track" and e.name == (key(train, "target") or "").lower()), None)
        signals = [o for o in first.out if o[0].lower() == "onpass"] if first else []
        told = {o[2].lower() for sender, o in orders if sender.kind != "path_track"}
        stands = float(key(train, "speed") or 0) <= 0
        stopping = any(o[1].lower() == train.name and o[2].lower() == "stop" for o in signals)
        goes_on = any(o[1].lower() == train.name and o[2].lower() in ("resume", "startforward") for o in signals)
        if stands and "startforward" in told and stopping and not goes_on:
            halted.append((name, train.name))  # would never leave if StartForward passed the stop
        if stands and told & {"setspeed"} and not told & {"startforward", "startbackward", "resume", "toggle"}:
            (wagons if signals else alone).append((name, train.name, [" ".join(o[1:4]) for o in signals]))
    print("StartForward must not pass the first stop:", halted)
    print("only SetSpeed starts them, with signals:", wagons)
    print("only SetSpeed starts them, without signals:", alone)
    assert ("d1_trainstation_04", "secret_door") in halted and len(halted) == 4
    assert {w[0] for w in wagons} == {"d1_trainstation_01"} and len(alone) == 5


def shakes(game, maps):
    """env_shake: its keys, whether the running shake obeys Amplitude, how many explosions the maps shake by themselves"""
    keys, told, booms, alone = {}, collections.Counter(), 0, 0
    running = set()
    for name, i, e, coming in each(maps, ("env_shake",)):
        keys[name, i] = [float(key(e, k) or 0) for k in ("amplitude", "frequency", "duration", "radius")] + [e.flags]
        told.update(o[2].lower() for _, o in coming)
        for sender, o in coming:
            if o[2].lower() == "amplitude" and float(o[4] or 0) > 0:  # it changes later in the same output that starts it
                starts = [float(p[4] or 0) for s, p in coming if s is sender and p[0] == o[0] and p[2].lower() == "startshake"]
                if starts and min(starts) < float(o[4]) < min(starts) + keys[name, i][2]:
                    running.add((name, i))
    for name in maps:
        entities = maps[name][1]
        kind = collections.defaultdict(set)
        for e in entities:
            kind[e.name].add(e.kind)
        for e in entities:
            for o in e.out:
                if o[2].lower() == "explode" and "env_explosion" in kind[o[1].lower()]:
                    shaken = any(p[0] == o[0] and p[2].lower() == "startshake" and abs(float(p[4] or 0) - float(o[4] or 0)) <= 0.3 for p in e.out)
                    booms, alone = booms + shaken, alone + (not shaken)
    low, high = ([f(k[n] for k in keys.values()) for n in range(4)] for f in (min, max))
    print("env_shake: %d, amplitude, frequency, duration, radius from %s to %s" % (len(keys), low, high))
    print("bits:", {b: sum(bool(k[4] & b) for k in keys.values()) for b in (1, 4, 8, 16, 32, 64)}, "inputs:", dict(told))
    print("the amplitude changes while the shake runs:", sorted(running))
    print("signals to env_explosion with a shake beside them: %d, without: %d" % (booms, alone))
    assert max(k[0] for k in keys.values()) == 16 and len(running) == 2 and alone > booms


def hints(game, maps):
    """info_node_hint 400: which start switched off, does the map switch each of them on"""
    burrows = list(each(maps, ("info_node_hint", "info_hint")))
    burrows = [(name, i, e, words(coming)) for name, i, e, coming in burrows if key(e, "hinttype") == "400"]
    off = [b for b in burrows if key(b[2], "starthintdisabled") == "1"]
    never = [(name, i, e.name) for name, i, e, told in off if "enablehint" not in told]
    print("points for antlions: %d, start switched off: %d, of them never switched on: %s" % (len(burrows), len(off), never))
    assert len(off) > 100 and len(never) < len(off) / 10


def jumps(game, maps):
    """path_track with bit 16, "go here at once" (3.8): does the way go on from it, does it come round to it again"""
    ends, rings, all_of_them = [], 0, 0
    for name, (_, entities) in load(game).items():      # with the maps behind the menu
        tracks = {e.name: (i, e) for i, e in reversed(list(enumerate(entities))) if e.kind == "path_track"}
        after = lambda e: tracks.get((key(e, "target") or "").lower())
        for i, e in enumerate(entities):
            if e.kind != "path_track" or not e.flags & 16:
                continue
            all_of_them += 1
            seen, at = set(), after(e)
            while at and at[0] not in seen and at[0] != i:
                seen.add(at[0])
                at = after(at[1])
            rings += bool(at) and at[0] == i
            before = [b for b in tracks.values() if after(b[1]) and after(b[1])[0] == i]
            far = [round(math.dist(b[1].point(), e.point())) for b in before]
            print("  %s #%d %s: %s; %s before it" % (name, i, e.name, "the way ends" if not after(e) else "comes round to it" if at and at[0] == i else "goes on", far or "nothing"))
            if not after(e):
                ends.append((name, i, far, [after(b[1]) and sum(after(x[1]) == b for x in tracks.values()) for b in before]))
    print("  %d points, %d on a ring; the way ends at %s" % (all_of_them, rings, ends))
    assert (all_of_them, rings) == (24, 16) and [(n, i) for n, i, _, _ in ends] == [("background04", 114), ("d2_coast_07", 376)] and all(earlier == [0] for *_, earlier in ends)


def orders(game, maps):
    """acting.md, 2.2: soldiers have no plain walk and no plain run, and scripts tell them to walk and to run"""
    for name in "combine_soldier", "combine_super_soldier", "combine_soldier_prisonguard":
        found = {q["action"]: (q["name"], round(moves.travel(moves.middle(s, q)) / moves.seconds(moves.middle(s, q)))) for s, q in moves.everything(game, "models/%s.mdl" % name) if q["action"] in ("ACT_WALK", "ACT_RUN", "ACT_WALK_RIFLE", "ACT_RUN_RIFLE")}
        print("  %s: %s units a second" % (name, found))
        assert set(found) == {"ACT_WALK_RIFLE", "ACT_RUN_RIFLE"}
    told = collections.Counter()
    for name, (_, entities) in maps.items():
        soldiers = {e.name for e in entities if e.kind == "npc_combine_s" and e.name} | {(key(e, "npctargetname") or "").lower() for e in entities if key(e, "npctype") == "npc_combine_s"} - {""}
        for e in entities:
            whom, goes = (key(e, "m_iszentity") or "").lower(), key(e, "m_fmoveto" if e.kind == "scripted_sequence" else "schedule")
            if e.kind == "scripted_sequence" and goes in ("1", "2") or e.kind == "aiscripted_schedule" and goes in ("1", "2", "4", "5", "6"):
                if whom == "npc_combine_s" or whom in soldiers or whom.endswith("*") and any(n.startswith(whom[:-1]) for n in soldiers):
                    told[e.kind, name] += 1
    for kind in "scripted_sequence", "aiscripted_schedule":
        print("  %s: %d on %d maps" % (kind, sum(n for (k, _), n in told.items() if k == kind), sum(k == kind for k, _ in told)))


def zeros(game, maps):
    """0 in `wait` of a trigger, in the angle of a door with a model and in the start of a wheel: where it stands and what hangs on it"""
    still = [(name, e, [o for o in e.out if o[0].lower() == "ontrigger"]) for name, _, e, _ in each(maps, ("trigger_multiple",)) if float(key(e, "wait") or 1) == 0]
    used = [t for t in still if t[2]]
    single = sum(any(o[1].lower() == "!activator" and o[2].lower() in ("kill", "sethealth") for o in outs) for _, _, outs in used)
    print("wait 0: %d triggers, with OnTrigger %d, of them take away whoever came in %d" % (len(still), len(used), single))
    timers = {(name, e.name) for name, _, e, _ in each(maps, ("logic_timer",))}
    restarted = [(name, o[1]) for name, e, outs in used for o in outs if (name, o[1].lower()) in timers and o[2].lower() == "enable"]
    print("such a trigger starts a timer anew:", restarted)
    turns, starts = (collections.Counter(key(e, k) for _, _, e, _ in each(maps, (kind,))) for kind, k in (("prop_door_rotating", "distance"), ("func_rotating", "fanfriction")))
    print("angles of doors", dict(turns.most_common()), "starts of wheels", dict(starts.most_common()))
    assert restarted == [("d3_c17_10b", "barney_laseroom_healthtimer")] and single > 15
    assert not {None, "0"} & (set(turns) | set(starts))


def starts(game, maps):
    """info_player_start: is the one with bit 1 where a player comes in from the map before: docs/formats/bsp-v20.md, 15"""
    parts = ("d1_trainstation", "d1_canals", "d1_eli", "d1_town", "d2_coast", "d2_prison", "d3_c17", "d3_citadel", "d3_breen")
    way = sorted(maps, key=lambda n: (next(i for i, p in enumerate(parts) if n.startswith(p)), n))
    count, nearest, first, far = collections.Counter(), 0, 0, []
    for k, name in enumerate(way):
        entities = maps[name][1]
        points = [e for e in entities if e.kind == "info_player_start"]
        chosen = [i for i, e in enumerate(points) if e.flags & 1]
        count["%s, bit 1 at %s" % ("one" if len(points) == 1 else "several" if points else "none", len(chosen))] += 1
        if len(points) < 2 or len(chosen) != 1:
            continue
        marks = {e.keys["landmark"].lower() for e in entities if e.kind == "trigger_changelevel" and k and e.keys["map"].lower() == way[k - 1]}
        doors = [e.point() for e in entities if e.kind == "info_landmark" and e.name in marks]
        if doors:
            ways = [min(math.dist(e.point(), d) for d in doors) for e in points]
            place = sorted(ways).index(ways[chosen[0]])
            nearest, first = nearest + (place == 0), first + (ways.index(min(ways)) == 0)
            far.append((name, place, round(ways[chosen[0]]), round(min(ways)), len(points), chosen[0]))
    print("  maps by their starting points:", dict(count))
    print("  %d maps with several and a landmark of the map before; the one with bit 1 is the nearest to it on %d, the first of the text on %d" % (len(far), nearest, first))
    print("  not the nearest:", [f[:4] for f in far if f[1]], "\n  not the first of the text:", [(f[0], f[5]) for f in far if f[5]])
    assert (len(far), nearest, first) == (44, 39, 28)


def spin(game, maps):
    """How long a wheel with bit 16 takes to its full speed: four pairs of rings of a teleport start one after another and must come to it together"""
    print("wheels with bit 16:", sorted(collections.Counter(float(key(e, "fanfriction")) for _, _, e, _ in each(maps, ("func_rotating",)) if e.flags & 16).items()))
    rings = [(float(o[4]), float(key(e, "fanfriction"))) for name, _, e, coming in each(maps, ("func_rotating",)) if name == "d1_trainstation_05" for sender, o in coming if sender.name == "teleport_rings_stagger_rl"]

    def apart(k):
        ends = [start + k / f for start, f in rings]
        return max(ends) - min(ends)

    best = min((k / 10 for k in range(10, 500)), key=apart)
    print("rings (start, fanfriction)", sorted(set(rings)), "come together best with %g / fanfriction seconds, apart by" % best, {k: round(apart(k), 2) for k in (5, 10, 12, 14, 16, 20, 30)})
    assert len(rings) == 8 and 13 < best < 15


def main():
    game = Game(sys.argv[1])
    maps = {n: m for n, m in load(game).items() if n.startswith(("d1_", "d2_", "d3_")) and not n.endswith("camera")}
    parts = dict(doors=doors, makers=makers, buttons=buttons, ends=ends, gaps=gaps, raven=raven, sizes=sizes, crossing=crossing, locks=locks, pushes=pushes, levers=levers, crouching=crouching, microphones=microphones, stops=stops, shakes=shakes, hints=hints, jumps=jumps, orders=orders, zeros=zeros, spin=spin, starts=starts)
    for name in sys.argv[2:] or parts:
        print("==", name)
        parts[name](game, maps)


if __name__ == "__main__":
    main()
