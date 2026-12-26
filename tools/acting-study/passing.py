"""Doors and people: which closed doors lie across the ways of the stored graphs, what the doors allow, who opens them, links of nodes that the map
switches, and where the hand is when a person opens a door. Repeats the numbers of docs/behaviour/acting.md, 5.4. Holds no game data.

python3 -P tools/acting-study/passing.py "<folder that holds hl2>" [doors] [links] [hands]      5 seconds
"""
import collections
import math
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "model-study"), os.path.join(HERE, "..", "map-study")]
from anim import Skeleton, matrices  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from ways import read_graph  # noqa: E402

Counter = collections.Counter
KINDS = ("prop_door_rotating", "func_door", "func_door_rotating")
LEAF = (48, 108)  # width and height of door01_left.mdl, whose origin is the middle of the hinge
NOT_FOR_PEOPLE, SOLID_FOR_NOBODY, LOCKED, NO_USE, STARTS_OPEN = 512, 8, 2048, 32768, 1


def boxes(m, e):
    """the closed door: a brush, or a leaf from the hinge along the turn of the model"""
    model = e.keys.get("model", "")
    at = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
    if model[:1] == "*":
        b = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(model[1:]))
        return [b[k] + at[k] for k in range(3)], [b[k + 3] + at[k] for k in range(3)]
    a = math.radians(float(e.keys.get("angles", "0 0 0").split()[1]) + 90)
    end = at[0] + LEAF[0] * math.cos(a), at[1] + LEAF[0] * math.sin(a)
    return [min(at[0], end[0]) - 3, min(at[1], end[1]) - 3, at[2] - LEAF[1] / 2], [max(at[0], end[0]) + 3, max(at[1], end[1]) + 3, at[2] + LEAF[1] / 2]


def cuts(low, high, a, b):
    """does the straight line from a to b go through the box"""
    first, last = 0.0, 1.0
    for k in range(3):
        d = b[k] - a[k]
        if abs(d) < 1e-9:
            if not low[k] <= a[k] <= high[k]:
                return False
            continue
        t, u = sorted(((low[k] - a[k]) / d, (high[k] - a[k]) / d))
        first, last = max(first, t), min(last, u)
    return first <= last


def openers(entities, name):
    """who sends the door something that opens it"""
    return [i for i, e in enumerate(entities) for o in e.out if name and o[2].lower() in ("open", "openawayfrom", "toggle", "unlock") and re.fullmatch(re.escape(o[1].lower()).replace(r"\*", ".*"), name)]


def doors(game, maps):
    seen, itself, told = Counter(), [], Counter()
    for name, (m, entities) in maps.items():
        d = game.read("maps/graphs/%s.ain" % name)
        if not d:
            continue
        _, _, nodes, links, _ = read_graph(d)
        middle = [(*n["place"][:2], n["place"][2] + n["feet"][0] + 36) for n in nodes]
        walked = [(middle[a], middle[b]) for a, b, ways in links if ways[0] & 1]
        for i, e in enumerate(entities):
            if e.kind not in KINDS:
                continue
            low, high = boxes(m, e)
            across = sum(cuts(low, high, a, b) for a, b in walked)
            signals = openers(entities, e.name)
            state = "open at first" if e.flags & STARTS_OPEN or e.keys.get("spawnpos") in ("1", "2") else "locked" if e.flags & LOCKED else "not locked"
            seen[e.kind, "all"] += 1
            seen[e.kind, "a way of people leads through"] += across > 0
            if across:
                by = "the map opens or unlocks it" if signals else "nobody opens it"
                bit = "bit 512, not for people" if e.kind != "prop_door_rotating" and e.flags & NOT_FOR_PEOPLE else "bit 8, nobody feels it" if e.kind != "prop_door_rotating" and e.flags & SOLID_FOR_NOBODY else ""
                told[e.kind, state, by, bit] += 1
                if state == "not locked" and not bit and (e.kind == "prop_door_rotating" or not signals):
                    itself.append((name, i, e, across, len(signals)))
    for k, v in sorted(seen.items()):
        print("  %s, %s: %d" % (*k, v))
    for k, v in sorted(told.items()):
        print("  %4d x %s" % (v, ", ".join(w for w in k if w)))
    print("doors that people meet closed and not locked:")
    for name, i, e, across, signals in itself:
        print("  %s #%d %s %s at %s bits %d returns after %s, links %d, opened by the map %d" % (name, i, e.kind, e.name, e.keys.get("origin", e.keys.get("model")), e.flags, e.keys.get("returndelay", e.keys.get("wait")), across, signals))


def links(game, maps):
    kinds, near = Counter(), Counter()
    for name, (m, entities) in maps.items():
        closed = [boxes(m, e) for e in entities if e.kind in KINDS]
        for e in entities:
            if e.kind in ("info_node_link", "info_node_link_controller"):
                kinds[e.kind, "on" if e.keys.get("initialstate") == "1" else "off", "but not for " + e.keys["allowuse"] if e.keys.get("allowuse") else ""] += 1
                at = e.point()
                near[e.kind, "at a door"] += any(all(low[k] - 48 <= at[k] <= high[k] + 48 for k in range(3)) for low, high in closed)
    print(*sorted(kinds.items()), *near.items(), sep="\n  ")


def hands(game, maps):
    """how far forward and to the left the hands are in the three movements, and when the hand is the farthest"""
    s = Skeleton(game, "models/humans/male_shared.mdl")
    number = {b["name"].split("Bip01_")[-1]: i for i, b in enumerate(s.bones)}
    for q in s.sequences:
        if q["name"].lower().startswith("open_door"):
            a = s.animations[q["animations"][0]]
            rows = [matrices(s.bones, s.pose(a, f)) for f in range(a["frames"])]
            for hand in ("L_Hand", "R_Hand"):
                way = [[m[number[hand]][k][3] for k in range(3)] for m in rows]
                far = max(range(len(way)), key=lambda f: way[f][0])
                print("  %s %s: farthest at %.2f s of %.2f: %s; every 0.3 s %s" % (q["name"], hand, far / a["fps"], (a["frames"] - 1) / a["fps"], [round(v) for v in way[far]], [tuple(round(v) for v in w) for w in way[::9]]))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    assert cuts((0, 0, 0), (1, 1, 1), (-1, 0.5, 0.5), (2, 0.5, 0.5)) and not cuts((0, 0, 0), (1, 1, 1), (-1, 2, 0.5), (2, 2, 0.5))
    g = Game(sys.argv[1])
    every = {n: v for n, v in load(g).items() if n.startswith(("d1_", "d2_", "d3_")) and not n.endswith("camera")}
    parts = dict(doors=doors, links=links, hands=hands)
    for part in sys.argv[2:] or parts:
        print("==", part)
        parts[part](g, every)
