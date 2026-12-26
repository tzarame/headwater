"""City 17 in revolt: people and enemies by map, squads and who fills them up, striders and their ways, snipers, hoppers, turrets with lasers, the mortar,
soldiers on ropes, brushes that hold somebody back, scenes, and what stands on the last six maps. Repeats the numbers of docs/behaviour/way-city.md and of
enemies.md, sections 18 to 22. Holds no game data.

python3 -P tools/map-study/city.py "<folder that holds hl2>" [count] [squads] [striders] [snipers] [hoppers] [turrets] [mortar] [ropes] [rockets] [holds] [bar] [scenes] [last]      10 seconds
"""
import collections
import os
import statistics
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
import prison  # noqa: E402
from check_maps import Game, load  # noqa: E402
from coast import place  # noqa: E402
from onfoot import CELL, columns, stand, walk  # noqa: E402

NAMES = ["d3_c17_" + n for n in "01 02 03 04 05 06a 06b 07 08 09 10a 10b 11 12 12b 13".split()]
LAST = ["d3_citadel_0%d" % i for i in range(1, 6)] + ["d3_breen_01"]
MEDIC, SUPPLIER, DEAF = 131072, 524288, 1048576  # bits of npc_citizen
STRIDER_NODE = "904"  # hinttype of info_node_air_hint
Counter = collections.Counter


def ways(entities, *names):
    """who sends something to one of the objects: [(number, sender, output, input, parameter, delay)]"""
    return [(i, e.name or e.kind, o[0], o[2], o[3], o[4]) for i, e in enumerate(entities) for o in e.out if any(o[1].lower() == n or o[1].endswith("*") and n.startswith(o[1][:-1].lower()) for n in names)]


def tell(m, i, e, *keys):
    print("  #%d %s %s %s bits %d %s" % (i, e.kind, e.name, place(m, e), e.flags, {k: e.keys[k] for k in keys if e.keys.get(k) not in (None, "")}))


def count(name, m, entities):
    seen = Counter(e.kind for e in entities if e.kind.startswith(("npc_", "combine_mine", "ai_", "env_headcrabcanister", "func_tank", "player_loadsaved", "logic_autosave", "item_ammo_crate")))
    print("  start", [e.keys["origin"] for e in entities if e.kind == "info_player_start"], *sorted(seen.items()))
    for i, e in enumerate(entities):
        if e.kind == "trigger_changelevel":
            tell(m, i, e, "map", "landmark")


def squads(name, m, entities):
    armed = [e for e in entities if e.kind == "npc_citizen" and e.keys.get("additionalequipment", "0") not in ("0", "")]
    told = [e for e in armed if not e.flags & DEAF]
    print("  citizens %d, armed %d, take orders %d: medics %d, ammunition %d, never leave %d, %s, %s" % (
        sum(e.kind == "npc_citizen" for e in entities), len(armed), len(told), sum(bool(e.flags & MEDIC) for e in told), sum(bool(e.flags & SUPPLIER) for e in told),
        sum(e.keys.get("neverleaveplayersquad") == "1" for e in told), dict(Counter(e.keys["additionalequipment"] for e in told)), dict(Counter(e.keys.get("squadname", "-") for e in told))))
    hints = Counter(e.keys.get("hinttype") for e in entities if e.kind.startswith("info_") and "hint" in e.kind)
    print("  points: wait here 900: %d, after a transition 902: %d, out of the way 950: %d" % tuple(hints[k] for k in ("900", "902", "950")))
    for i, e in enumerate(entities):
        if e.kind == "ai_ally_manager":
            print("  #%d %s %s allies %s medics %s: %s <- %s" % (i, e.name, place(m, e), e.keys["maxallies"], e.keys["maxmedics"], ["%s %s" % (o[0], o[1]) for o in e.out], ["#%d %s" % (w[0], w[3]) for w in ways(entities, e.name)] if e.name else []))
        for o in e.out:
            if o[2].lower() in ("setcommandable", "setsquad", "removefromplayersquad"):
                print("  #%d %s %s: %s.%s(%s) +%s" % (i, e.kind, e.name, o[1], o[2], o[3], o[4]))


def striders(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "npc_strider":
            tell(m, i, e, "target", "disablephysics", "sleepstate")
            print("      ", Counter("%s(%s)" % (w[3], w[4]) for w in ways(entities, e.name)).most_common(14))
    nodes = [e for e in entities if e.kind == "info_node_air_hint" and e.keys.get("hinttype") == STRIDER_NODE]
    if nodes:
        floors, heights = columns(GAME, name), []
        for e in nodes:
            x, y, z = e.point()
            below = [stand(s) for s in floors.spaces((int(x // CELL), int(y // CELL))) if s[0] < z]
            heights += [z - max(below)] if below else []
        print("  nodes %d, over the floor %d to %d, half of them over %d; named %s" % (len(nodes), min(heights), max(heights), statistics.median(heights), [e.name for e in nodes if e.name]))


def snipers(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "npc_sniper":
            tell(m, i, e, "paintinterval", "paintintervalvariance", "misses", "radius")
            print("       <-", ["#%d %s.%s %s" % w[:4] for w in ways(entities, e.name)], "->", ["%s %s.%s" % tuple(o[:3]) for o in e.out])
        elif e.kind == "info_snipertarget":
            tell(m, i, e, "speed", "groupname")


def hoppers(name, m, entities):
    mines = [(i, e) for i, e in enumerate(entities) if e.kind == "combine_mine"]
    for keys, of in Counter(tuple((k, e.keys.get(k)) for k in ("explosiondamage", "explosionradius", "warnradius", "detonateradius", "explosiondelay", "health", "startdisarmed", "bounce")) for _, e in mines).items():
        print("  %d x %s" % (of, dict(keys)))
    print("  at", [place(m, e) for _, e in mines])
    for i, e in enumerate(entities):
        if e.kind == "npc_cscanner" and any(w[3] == "EquipMine" for w in ways(entities, e.name)):
            print("  scanner with a mine: #%d %s" % (i, e.name), ["#%d %s.%s +%s" % (w[0], w[1], w[3], w[5]) for w in ways(entities, e.name)])


def turrets(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind in ("npc_turret_ground", "npc_turret_ceiling", "npc_combine_camera", "func_combine_ball_spawner"):
            tell(m, i, e, "parentname", "innerradius", "outerradius", "ballcount", "minspeed", "maxspeed", "ballradius", "ballrespawntime")
            print("       <-", ["#%d %s.%s %s" % w[:4] for w in ways(entities, e.name)] if e.name else "", "->", ["%s %s.%s +%s" % (o[0], o[1], o[2], o[4]) for o in e.out])


def mortar(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "func_tankmortar":
            tell(m, i, e, "firerate", "firedelay", "warningtime", "firevariance", "firespread", "imagnitude", "minrange", "maxrange", "yawrate", "ignoregraceupto")
            for w in ways(entities, e.name):
                print("      <- #%d %s.%s %s(%s) +%s" % w)


def ropes(name, m, entities):
    for i, e in enumerate(entities):
        for o in e.out:
            if o[2].lower() == "beginrappel":
                print("  #%d %s %s: %s +%s" % (i, e.name, place(m, e), o[1], o[4]))


def rockets(name, m, entities):
    for i, e in enumerate(entities):
        if e.kind == "item_ammo_crate" or e.kind == "weapon_rpg" and not e.name.endswith(("items", "spawner_rpg")):
            tell(m, i, e, "ammotype")


def holds(name, m, entities):
    """named brushes that are a wall for somebody, and who takes them away"""
    for i, e in enumerate(entities):
        if e.kind in ("func_brush", "func_clip_vphysics") and e.name and e.keys.get("model", "")[:1] == "*" and e.keys.get("solidity") != "1":
            made = prison.contents(m, int(e.keys["model"][1:]))
            who = " ".join(w for b, w in ((prison.PLAYER, "player"), (prison.SOMEONE, "people"), (1, "all")) if made & b)
            by = ["#%d %s.%s %s +%s" % (w[0], w[1], w[2], w[3], w[5]) for w in ways(entities, e.name) if w[3].lower() in ("kill", "disable", "enable")]
            if who and by:
                print("  #%d %s %s for %s%s <- %s" % (i, e.name, place(m, e), who, ", off at first" if e.keys.get("startdisabled") == "1" else "", by[:4]))


def bar(name, m, entities):
    """The door of d3_c17_08 with a bar in hooks: its parts, the hooks of the wall, and whether there is a way around it. way-city.md, 3.9"""
    door = next((e for e in entities if e.name == "entry_1_swinging_door"), None)
    if not door:
        return
    c = columns(GAME, name)
    s = c.scene

    def box(number):
        first, sides, _ = s.brushes[number]
        planes = [s.planes[side[0]] for side in s.sides[first : first + sides]]
        return [next((-p[3] for p in planes if p[k] < -0.9999), -9e9) for k in range(3)], [next((p[3] for p in planes if p[k] > 0.9999), 9e9) for k in range(3)]

    x, y, z = door.point()
    for e in entities:
        if e.name.startswith("entry_1_swinging_door"):
            print("  %s, bits %d, from its middle:" % (e.name, e.flags), [tuple("%g...%g" % p for p in zip(*box(b))) for b in s.brushes_of(int(e.keys["model"][1:]))])
    near = lambda low, high: max(high[k] - low[k] for k in range(3)) < 20 and all(low[k] - 60 < v < high[k] + 60 for k, v in enumerate((x, y, z)))
    print("  hooks of the wall, from the middle of the door:", [tuple("%g...%g" % (a - v, b - v) for a, b, v in zip(*box(b), (x, y, z))) for b in s.brushes_of(0) if near(*box(b))])
    start, goal = (-2242, -3239, 240), (-1920, -2880, 112)
    print("  steps to the other side past an open door:", len(walk(c, start, goal) or ()))
    low, high = (x - 10, y - 48, z - 100), (x + 14, y + 48, z + 80)
    c.add(low, high, [(1, 0, 0, high[0]), (-1, 0, 0, -low[0]), (0, 1, 0, high[1]), (0, -1, 0, -low[1]), (0, 0, 1, high[2]), (0, 0, -1, -low[2])], "solid")
    c.known.clear()
    closed = walk(c, start, goal)
    print("  past a closed one:", "no way" if closed is None else len(closed))
    assert closed is None


def last(name, m, entities):
    plain = ("prop_static", "info_node", "path_", "light", "env_", "ambient", "logic_", "prop_dynamic", "point_spotlight", "info_target", "func_smoke", "phys_", "point_template", "info_landmark", "item_dynamic", "assault_")
    first = {}
    for i, e in enumerate(entities):
        if not e.kind.startswith(plain) and ("origin" in e.keys or e.keys.get("model", "")[:1] == "*"):
            first.setdefault(e.kind, []).append("#%d %s" % (i, place(m, e)))
    for kind, where in sorted(first.items()):
        print("  %s %d: %s" % (kind, len(where), ", ".join(where[:4])))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    GAME = Game(sys.argv[1])
    maps, prison.EVERY = load(GAME), prison.acting.read_all(GAME)
    parts = {f.__name__: f for f in (count, squads, striders, snipers, hoppers, turrets, mortar, ropes, rockets, holds, bar, prison.scenes, last)}
    assert sum(e.kind == "combine_mine" for n in NAMES for e in maps[n][1]) == 49
    for part in sys.argv[2:] or parts:
        for n in LAST if part == "last" else NAMES:
            print("==", part, n)
            parts[part](n, *maps[n])
