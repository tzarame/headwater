"""Repeats the counts of docs/behaviour/map-logic.md, 3.14, and acting.md, 7.3, 7.4, 7.7 and 7.8, on an installed game. Holds no game data.

python3 -P tools/vehicle-study/check_people.py "<folder that holds hl2>" [parents] [hands] [queues] [conditions]      two seconds
"""
import collections
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", n) for n in ("combat-study", "sound-study", "model-study", "map-study")]
import moves  # noqa: E402
from anim import Skeleton, find, matrices  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402

WAY = ["d1_trainstation_0%d" % i for i in range(1, 7)] + ["d1_canals_" + n for n in "01 01a 02 03 05 06 07 08 09 10 11 12 13".split()]
IDLE = dict(playeractorproximity="0", playertargetproximity="0", actortargetproximity="0", playeractorfov="360", playertargetfov="360", playeractorfovtruecone="0",
            playertargetfovtruecone="0", requiredtime="0", mintimeout="0", maxtimeout="0", minimumstate="1", maximumstate="3", spawnflags="0")
PARENTS = ("setparent", "clearparent", "setparentattachment", "setparentattachmentmaintainoffset")


def told(maps, inputs):
    """(map, number, sender, connection, receiver or None)"""
    for name, (_, entities) in maps.items():
        named = {e.name: e for e in reversed(entities) if e.name}
        for i, e in enumerate(entities):
            for o in e.out:
                if o[2].lower() in inputs:
                    yield name, i, e, o, named.get(o[1].lower())


def parents(game, maps):
    count, receivers, first = collections.Counter(), collections.defaultdict(collections.Counter), 0
    order = collections.Counter()
    for name, _, e, o, to in told(maps, PARENTS):
        kind = o[2].lower() + (" with nothing" if o[2].lower() == "setparent" and not o[3] else "")
        count[kind] += 1
        receivers[kind][to.kind if to else "not on the map"] += 1
        if kind == "setparentattachment":
            chosen = [x for x in e.out if x[1].lower() == o[1].lower() and x[2].lower() == "setparent" and float(x[4] or 0) <= float(o[4] or 0)]
            order["parent from the map" if to and to.keys.get("parentname") else "SetParent of the same sender" if chosen else "elsewhere"] += 1
            if chosen:
                gap = min(float(o[4] or 0) - float(x[4] or 0) for x in chosen)
                order["later than SetParent by %.2f" % gap] += 1
        if kind in ("setparent with nothing", "clearparent"):
            print("  %s #%d %s: %s" % (name, _, e.kind, ",".join(o)))
    print(dict(count))
    for kind, c in receivers.items():
        print("  %s: %s" % (kind, dict(c.most_common(6))))
    print("where the parent of SetParentAttachment comes from:", dict(order))
    print("parentname with a point after a comma:", sum("," in e.keys.get("parentname", "") for _, entities in maps.values() for e in entities))


def hands(game, maps):
    for name, i, e, o, to in told(maps, ("giveweapon",)):
        print("  %s #%d %s %s: %s" % (name, i, e.kind, e.name, ",".join(o)))
    given = sorted({(n, o[1].lower()) for n, (_, entities) in maps.items() for e in entities for o in e.out if o[1].lower().endswith("_weapon")})
    print("signals to <name of a person>_weapon:", given)
    for path, names in (("models/humans/group01/male_01.mdl", ("d1_t01_luggage_drop", "takepackage", "canals_matt_ohshit")), ("models/police.mdl", ("pushplayer",))):
        for sequence in names:
            s, q = find(game, path, sequence)
            a = moves.middle(s, q)
            print("  %-22s %.2f s, events %s" % (q["name"], moves.seconds(a), [("%.2f" % (share * moves.seconds(a)), n, note) for share, n, note in moves.events(s.d, q)]))
            if sequence == "pushplayer":
                hand = {b["name"]: k for k, b in enumerate(s.bones)}["ValveBiped.Bip01_L_Hand"]
                way = [matrices(s.bones, s.pose(a, f))[hand][0][3] for f in range(a["frames"])]
                print("  the left hand is farthest, %.0f units ahead, at %.2f s" % (max(way), way.index(max(way)) / a["fps"]))
    for w in ("w_suitcase_passenger", "w_package", "w_crowbar"):
        assert "ValveBiped.Bip01_R_Hand" in [b["name"] for b in Skeleton(game, "models/weapons/%s.mdl" % w).bones]


def queues(game, maps):
    for name, (_, entities) in maps.items():
        for i, e in enumerate(entities):
            if e.kind == "ai_goal_actbusy_queue":
                people = [p for p in entities if p.kind == "npc_citizen" and p.name.startswith("citizen_queue")]
                print("  %s #%d %s: must reach the front %s, people %d" % (name, i, e.name, e.keys.get("mustreachfront", "0"), len(people)))
                for o in e.out:
                    print("      " + ",".join(o))
    for name, i, e, o, _ in told(maps, ("movequeueup",)):
        print("  %s #%d %s %s: %s" % (name, i, e.kind, e.name, ",".join(o)))
    for name, (_, entities) in maps.items():
        for e in entities:
            if e.name == "logic_anim_dispenser":
                print("  %s %s: %s" % (name, e.name, "; ".join(",".join(o) for o in e.out)))
    posts = [e for _, entities in maps.values() for e in entities if e.kind == "ai_goal_police"]
    print("posts %d, radius from %s to %s, outputs %s" % (len(posts), min(float(e.keys["policeradius"]) for e in posts), max(float(e.keys["policeradius"]) for e in posts),
                                                        dict(collections.Counter(o[0] for e in posts for o in e.out))))


def asks(e):
    """The keys of ai_script_conditions that ask for something; 2 is "does not matter" where the words are no and yes"""
    names = "classname targetname hammerid origin angles startdisabled actor target"
    found = {k: v for k, v in e.keys.items() if k not in names.split() and v != IDLE.get(k, "2")}
    for who in ("actor", "target"):
        if "player%sfov" % who not in found:
            found.pop("player%sfovtruecone" % who, None)
    return found


def conditions(game, maps):
    every = [(name, i, e) for name, (_, entities) in maps.items() for i, e in enumerate(entities) if e.kind == "ai_script_conditions"]
    for title, chosen in (("all maps", every), ("the way", [c for c in every if c[0] in WAY])):
        count = collections.Counter(k for _, _, e in chosen for k in asks(e))
        print("%s: %d objects on %d maps, off at the start %d, the target is itself %d; ask for %s" % (
            title, len(chosen), len({c[0] for c in chosen}), sum(e.keys["startdisabled"] == "1" for *_, e in chosen), sum(e.keys.get("target", "").lower() == e.name for *_, e in chosen), dict(count.most_common())))
    print("playerblockingactor:", collections.Counter(e.keys["playerblockingactor"] for *_, e in every))
    print("time out (least, most, is there a signal):", dict(collections.Counter((e.keys.get("mintimeout"), e.keys.get("maxtimeout"), any(o[0] == "OnConditionsTimeout" for o in e.out))
                                                                              for *_, e in every if {e.keys.get("mintimeout", "0"), e.keys.get("maxtimeout", "0")} != {"0"})))
    for name, i, e in every:
        if name in WAY:
            print("  %s #%d %s: actor %s, target %s, %s" % (name, i, e.name, e.keys.get("actor"), "itself" if e.keys.get("target", "").lower() == e.name else e.keys.get("target"), asks(e)))
    entities = {e.name: e for e in maps["d1_trainstation_06"][1]}
    s, q = find(game, "models/barney.mdl", "crowbar_grab")
    a, own = moves.middle(s, q), Skeleton(game, "models/barney.mdl")
    hand = {b["name"]: k for k, b in enumerate(own.bones)}["ValveBiped.Bip01_R_Hand"]
    posed = matrices(own.bones, s.pose(a, round(3.1 * a["fps"])), {b["name"]: k for k, b in enumerate(s.bones)})[hand]
    x, y, z = entities["hint_railing"].point()  # 9 above the floor, he looks along +Y
    print("t06: hand of Barney at 3.10 s of crowbar_grab (%.0f %.0f %.0f), the push from %s" % (x - posed[1][3], y + posed[0][3], z - 9 + posed[2][3], entities["physexplo_throw_crowbar"].keys["origin"]))
    assert posed[0][3] > 0


def main(root, *wanted):
    game = Game(root)
    maps = load(game)
    for part in (parents, hands, queues, conditions):
        if not wanted or part.__name__ in wanted:
            print("==", part.__name__)
            part(game, maps)


if __name__ == "__main__":
    main(*sys.argv[1:])
