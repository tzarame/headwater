"""Nova Prospekt and the laboratory after it: scenes with their lengths and what they set off, tripmines, walls for some classes only,
makers of antlions and soldiers, turrets, screens. Repeats the numbers of docs/behaviour/way-prison.md. Holds no game data.

python3 -P tools/map-study/prison.py "<folder that holds hl2>" [scenes] [mines] [clips] [makers] [turrets] [screens] [blows] [rest]      5 seconds
rest: classes from d3_c17_02 to the end that stand on no map before, with their places
"""
import collections
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "acting-study")]
import scenes as acting  # noqa: E402
from check_maps import Game, load  # noqa: E402
from coast import place, sends  # noqa: E402

NAMES = ["d2_prison_0%d" % i for i in range(1, 9)] + ["d3_c17_01"]
PLAYER, SOMEONE = 0x10000, 0x20000  # contents of a brush: a wall for the player, a wall for people
Counter = collections.Counter


def contents(m, number):
    """what the brushes of a model are made of"""
    d, lump = m.data, [m.lumps[i][0] for i in range(64)]
    todo, brushes = [struct.unpack_from("<i", d, lump[14] + 48 * number + 36)[0]], set()
    while todo:
        n = todo.pop()
        if n >= 0:
            todo += struct.unpack_from("<2i", d, lump[5] + 32 * n + 4)
        else:
            first, count = struct.unpack_from("<2H", d, lump[10] + 32 * (-1 - n) + 24)
            brushes.update(struct.unpack_from("<%dH" % count, d, lump[17] + 2 * first))
    out = 0
    for b in brushes:
        out |= struct.unpack_from("<i", d, lump[18] + 12 * b + 8)[0]
    return out


def scenes(name, m, entities):
    """signals and the end of every scene that somebody waits for"""
    for i, e in enumerate(entities):
        if e.kind != "logic_choreographed_scene" or "nag" in e.name:
            continue
        s = EVERY.get(acting.key(e.keys["scenefile"]))
        if not s:
            continue
        events = s["events"] + [x for _, x in acting.acts(s)]
        end = max([x["start"] for x in events if x["kind"] == "end"] or [max(x["end"] for x in events)])
        at = {"ontrigger" + x["what"][0]: x["start"] for x in events if x["kind"] == "signal"}
        starts = ["#%d %s %s" % (entities.index(x), x.name or x.kind, o[0]) for x, o in sends(entities, e.name, "start", "resume")]
        say = ["@%.1f %s.%s%s" % (at.get(o[0].lower(), 0 if o[0].lower() == "onstart" else end) + float(o[4] or 0), o[1], o[2], "(%s)" % o[3] if o[3] else "") for o in e.out]
        print("  #%d %s %.1f s <- %s" % (i, e.name, end, starts[:3]), *sorted(say, key=lambda x: float(x[1:].split()[0]))[:12], sep="\n        " if say else "")


def mines(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "env_beam" and e.name.startswith("slam_beam"):
            ends = [next((t for t in entities if t.name == e.keys["lightningend"].lower()), None)]
            blast = next(t for t in entities if t.name == "slam_exp_" + e.name[10:].rstrip("abcd"))
            print("  #%d %s %s to %s, magnitude %s, touched by kind %s" % (i, e.name, place(m, e), place(m, ends[0]) if ends[0] else "?", blast.keys["imagnitude"], e.keys.get("touchtype", "0")))


def clips(name, m, entities):
    seen = Counter()
    for i, e in enumerate(entities):
        if e.kind == "func_brush" and e.keys.get("model", "")[:1] == "*":
            made = contents(m, int(e.keys["model"][1:]))
            if made & (PLAYER | SOMEONE):
                who = " and ".join(w for b, w in ((PLAYER, "the player"), (SOMEONE, "people")) if made & b)
                seen[e.name, who, e.keys.get("excludednpc"), e.keys.get("startdisabled", "0")] += 1
    for (n, who, but, off), count in seen.items():
        print("  %d x %s: a wall for %s%s%s" % (count, n or "without a name", who, ", not for " + but if but else "", ", off at first" if off == "1" else ""))


def makers(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind in ("npc_antlion_template_maker", "npc_template_maker", "npc_maker"):
            print("  #%d %s %s %s bits %d %s" % (i, e.kind, e.name, place(m, e), e.flags, {k: e.keys[k] for k in ("templatename", "npctype", "spawnfrequency", "maxnpccount", "maxlivechildren", "spawngroup", "followtarget", "startdisabled") if e.keys.get(k)}))


def turrets(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "npc_turret_floor":
            print("  #%d %s %s bits %d: %s" % (i, e.name, place(m, e), e.flags, sorted({"%s %s.%s" % (o[0], o[1], o[2]) for o in e.out})))


def screens(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind in ("func_monitor", "point_camera", "trigger_look"):
            print("  #%d %s %s %s of %s %s" % (i, e.kind, e.name, place(m, e), e.keys.get("target", ""), {k: e.keys[k] for k in ("fov", "looktime", "fieldofview", "timeout") if k in e.keys}))


def blows(name, m, entities):
    """The wind of a fan, the rubbish that it blows at the player and where it stops on the floor, the blades; walls that crush"""
    for i, e in enumerate(entities):
        if e.kind == "trigger_wind":
            low, high = box(m, e)
            speed, start = float(e.keys["speed"]), next(x for x in entities if any(o[1] == "fan_debris" and o[2].lower() == "enablemotion" for o in x.out))
            print("  #%d wind of %d, bits %d, x %d...%d; the player who starts it is in x %d...%d" % (i, speed, e.flags, low[0], high[0], box(m, start)[0][0], box(m, start)[1][0]))
            inside = [f for f in entities if f.name == "fan_debris" and low[0] <= f.point()[0] <= high[0] and low[1] <= f.point()[1] <= high[1]]
            print("  %d of %d pieces of rubbish hang over it, %d...%d from its end" % (len(inside), sum(f.name == "fan_debris" for f in entities), min(high[0] - f.point()[0] for f in inside), max(high[0] - f.point()[0] for f in inside)))
            for gravity in 600, 700:
                rub = 0.8 * gravity
                print("  gravity %d: friction takes %d in a second; who leaves the wind with %d on the floor stops at x %d" % (gravity, rub, speed, high[0] + speed**2 / 2 / rub))
        elif e.kind == "phys_motor" and "fan" in e.name:
            fan = next(f for f in entities if f.name == e.keys["attach1"])
            parts = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(fan.keys["model"][1:]))
            print("  %s: %s degrees a second, reaches %.0f from its axis" % (fan.name, e.keys["speed"], (parts[5] - parts[2]) / 2))
        elif float(e.keys.get("blockdamage") or 0):
            print("  #%d %s: blockdamage %s, speed %s, way %s" % (i, e.name, e.keys["blockdamage"], e.keys["speed"], e.keys["movedistance"]))


def box(m, e):
    """The low and the high corner of a brush in the world"""
    b = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:]))
    at = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
    return [b[k] + at[k] for k in range(3)], [b[k + 3] + at[k] for k in range(3)]


def rest(maps):
    order = [n for n in maps if n.startswith("d3") and n != "d3_c17_01" and not n.endswith("camera")]
    before = {e.kind for n, (_, es) in maps.items() if n.startswith(("d1", "d2", "d3_c17_01")) for e in es}
    first = {}
    for n in order:
        for i, e in enumerate(maps[n][1]):
            if e.kind not in before:
                first.setdefault(e.kind, []).append((n, i))
    for kind, where in sorted(first.items(), key=lambda x: (order.index(x[1][0][0]), x[0])):
        print("  %s: %s, first #%d %s" % (kind, dict(Counter(n for n, _ in where)), where[0][1], place(maps[where[0][0]][0], maps[where[0][0]][1][where[0][1]])))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    parts = {f.__name__: f for f in (scenes, mines, clips, makers, turrets, screens, blows)}
    g = Game(sys.argv[1])
    maps, EVERY = load(g), acting.read_all(g)
    assert contents(maps["d2_prison_04"][0], int(next(e for e in maps["d2_prison_04"][1] if e.name == "slam_1_clip").keys["model"][1:])) & (PLAYER | SOMEONE) == SOMEONE
    for part in sys.argv[2:] or [*parts, "rest"]:
        if part == "rest":
            rest(maps)
            continue
        for n in NAMES:
            print("==", part, n)
            parts[part](n, *maps[n])
