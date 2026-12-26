"""The openings that script_intro shows: what a map sends second by second from a start on, and where such objects stand. See docs/behaviour/opening.md. Holds no game data.

python3 -P tools/map-study/opening.py "<folder that holds hl2>" first      the first minute of d1_trainstation_01
python3 -P tools/map-study/opening.py "<folder that holds hl2>" from <map> <name of a relay or a scene> [<name> ...]      the same from any relay, with its seconds counted from 0
python3 -P tools/map-study/opening.py "<folder that holds hl2>" where      script_intro, point_viewcontrol, func_train, light_dynamic on all maps
python3 -P tools/map-study/opening.py "<folder that holds hl2>" eyes       how high the eyes of the player are, by everything that puts a view there: movement.md, 9.1
"""
import collections
import fnmatch
import heapq
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("acting-study", "vehicle-study", "combat-study", "model-study")]
import scenes as acting  # noqa: E402
from check_maps import Game, load  # noqa: E402

CALLS = {"logic_relay": ("trigger", "ontrigger"), "logic_choreographed_scene": ("start", None)}


def chain(entities, scenes, start):
    """[(second, sender, name, input, value)] of everything that follows from [(second, entity, output)]; nothing that a player, a train or a switched off relay decides"""
    named = collections.defaultdict(list)
    for e in entities:
        named[e.name.lower()].append(e)
    queue, out, count, off = [], [], 0, {e.name.lower() for e in entities if e.keys.get("startdisabled") == "1"}
    for second, e, output in start:
        heapq.heappush(queue, (second, count, e, output))
        count += 1
    while queue and len(out) < 5000:
        now, _, e, output = heapq.heappop(queue)
        for o in e.out:
            if o[0].lower() != output:
                continue
            out.append((now + float(o[4]), count, e.name or e.kind, o[1], o[2], o[3]))
            count += 1
            for name in [o[1].lower()] if "*" not in o[1] else [n for n in named if fnmatch.fnmatch(n, o[1].lower())]:
                for to in named.get(name, []):
                    call = CALLS.get(to.kind)
                    if not call or o[2].lower() != call[0] or to.kind == "logic_relay" and name in off:
                        continue
                    if call[1]:
                        heapq.heappush(queue, (now + float(o[4]), count, to, call[1]))
                        count += 1
                        continue
                    scene = scenes.get(acting.key(to.keys["scenefile"]))
                    for second, done in marks(scene) if scene else []:
                        heapq.heappush(queue, (now + float(o[4]) + second, count, to, done))
                        count += 1
    return [(second, *rest) for second, _, *rest in sorted(out, key=lambda x: x[:2])]


def marks(scene):
    """(second, output) of a scene that nothing holds up"""
    events = scene["events"] + [e for _, e in acting.acts(scene)]
    last = max((max(e["start"], e["end"]) for e in events), default=0)
    return [(e["start"], "ontrigger" + e["what"][0]) for e in events if e["kind"] == "signal"] + [(0, "onstart"), (last, "oncompletion")]


def show(rows):
    for second, sender, name, what, value in rows:
        print("%7.2f  %-26s %-26s %s %s" % (second, sender, name, what, value))


def first(maps, scenes):
    _, entities = maps["d1_trainstation_01"]
    show(chain(entities, scenes, [(0, e, k) for e in entities if e.kind == "logic_auto" for k in ("onnewgame", "onmapspawn")]))


def where(maps):
    for kind in "script_intro", "point_viewcontrol", "func_train", "light_dynamic":
        for name, (_, entities) in maps.items():
            for i, e in enumerate(entities):
                if e.kind == kind:
                    keys = {k: v for k, v in e.keys.items() if k not in ("classname", "hammerid", "origin", "targetname", "spawnflags")}
                    print("%s %s #%d %s bits %d %s; told: %s" % (kind, name, i, e.name, e.flags, keys, dict(collections.Counter(o[2] for f in entities for o in f.out if o[1].lower() == e.name.lower()))))


def eyes(game, maps):
    from anim import Skeleton, matrices
    from check_airboat import attachments
    from reasons import wall

    for path in "models/blackout.mdl", "models/vehicles/prisoner_pod_inner.mdl", "models/airboat.mdl", "models/buggy.mdl":
        s = Skeleton(game, path)
        for q in s.sequences:
            if q["name"].startswith(("enter", "exit")) and q["animations"]:
                a = s.animations[q["animations"][0]]
                frame = 0 if q["name"].startswith("enter") else a["frames"] - 1
                m = dict(attachments(s, matrices(s.bones, s.pose(a, frame))))["vehicle_driver_eyes"]
                print("  %s %s, the end where the player stands: %.1f %.1f %.1f" % (path, q["name"], *(row[3] for row in m)))
    for path in "models/editor/playerstart.mdl", "models/player.mdl":
        print("  %s: box %s" % (path, [round(v) for v in struct.unpack_from("<6f", game.read(path), 104)]))
    _, entities = maps["d1_trainstation_01"]
    camera, feet = (next(e for e in entities if e.name == n).point() for n in ("camera_train", "point_teleport_destination"))
    print("  d1_trainstation_01: the camera in the copy of the train %.0f, the feet of the player in the train %.0f: %.0f" % (camera[2], feet[2], camera[2] - feet[2]))
    assert camera[2] - feet[2] == 64
    for name, (m, entities) in maps.items():
        for e in entities:
            if e.kind == "info_target" and ("doorslot_look" in e.name or e.name == "pod_people_look") and not name.startswith(("background", "intro")):
                x, y, z = e.point()
                print("  %s %s: %.0f above the floor" % (name, e.name, wall(m, (x, y, z), (x, y, z - 200))))
    m, entities = maps["d1_trainstation_02"]
    x, y, z = next(e for e in entities if e.kind == "info_player_start" and e.flags & 1).point()
    print("  d1_trainstation_02 starts over a floor at %.2f" % (z + 8 - wall(m, (x, y, z + 8), (x, y, z - 200))))


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    maps = dict(sorted(load(game).items()))
    if sys.argv[2] == "where":
        where(maps)
    elif sys.argv[2] == "eyes":
        eyes(game, maps)
    elif sys.argv[2] == "first":
        first(maps, acting.read_all(game))
    else:
        entities, scenes = maps[sys.argv[3]][1], acting.read_all(game)
        asked = [e for e in entities if e.name.lower() in [n.lower() for n in sys.argv[4:]] and e.kind in CALLS]
        show(chain(entities, scenes, [(second, e, output) for e in asked for second, output in ([(0, "ontrigger")] if e.kind == "logic_relay" else marks(scenes[acting.key(e.keys["scenefile"])]))]))
