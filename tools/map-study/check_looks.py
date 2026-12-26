"""Repeats the counts about how things of a map are shown and started: docs/formats/materials.md, 10.2, 10.7, 10.9, 10.10, and
docs/behaviour/map-logic.md, 3.5, 3.8, 3.9. Holds no game data.

python3 -P tools/map-study/check_looks.py "<folder that contains hl2>"
"""
import collections
import math
import os
import re
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from check_maps import Game, load  # noqa: E402

U, Counter = struct.unpack_from, collections.Counter


def materials(m):
    """Names of the materials of TEXINFO, without the folder and the place of a cubemap; the same with them"""
    d, at, names = m.data, lambda lump: m.lumps[lump][0], []
    for i in range(m.lumps[2][1] // 32):
        start = at(43) + U("<i", d, at(44) + 4 * U("<i", d, at(2) + 32 * i + 12)[0])[0]
        names.append(d[start : d.find(b"\0", start)].decode("latin1").lower())
    whole = [names[U("<i", d, at(6) + 72 * i + 68)[0]] for i in range(m.lumps[6][1] // 72)]
    return [re.sub(r"(_-?\d+){3}$", "", re.sub(r"^maps/[^/]+/", "", n)) for n in whole], whole


def looks(maps):
    modes, covers, fog, stops, ajar, makers = (Counter() for _ in range(6))
    for name, (m, entities) in maps.items():
        short = materials(m)[0] if m.version == 20 else None
        named = collections.defaultdict(list)
        for e in entities:
            named[e.name].append(e)
        patterns = {e.keys["templatename"].lower() for e in entities if e.kind == "npc_template_maker"}
        for e in entities:
            k = e.keys
            what = "brush" if k.get("model", "").startswith("*") else e.kind if e.kind.startswith(("env_", "prop_dynamic")) else "other"
            if k.get("rendermode", "0") != "0":
                modes[what, "mode " + k["rendermode"], "amount 0" if k.get("renderamt") == "0" else ""] += 1
            if e.kind == "func_areaportalwindow":
                for t in named[k["target"].lower()]:
                    first, count = U("<2i", m.data, m.lumps[14][0] + 48 * int(t.keys["model"][1:]) + 40)
                    used = {short[U("<h", m.data, m.lumps[7][0] + 56 * f + 10)[0]] for f in range(first, first + count)}
                    covers["dev/dev_windowportal" if "dev/dev_windowportal" in used else " + ".join(sorted(n.split("_")[0] for n in used))] += 1
            if e.kind == "env_fog_controller":
                fog.update(["controllers"] + [n for n in ("fogenable", "fogblend", "fogradial") if k.get(n) == "1"])
            if e.kind == "func_tracktrain" and any(o[0].lower() == "onpass" for t in named[k.get("target", "").lower()][:1] for o in t.out):
                stops["speed above 0" if float(k.get("speed") or 0) > 0 else "speed 0"] += 1
            if e.kind == "prop_door_rotating" and k.get("spawnpos") == "3":
                ajar[k["angles"], k["ajarangles"]] += 1
            if e.kind.startswith("npc_") and e.flags & 2048:
                makers["bit 2048, " + ("a maker names it" if e.name in patterns else "no maker names it")] += 1
    print("not mode 0:", *("%s %s %s: %d" % (*a, n) for a, n in sorted(modes.items())), sep="\n  ")
    print("what closes a window:", dict(covers), "\nfog:", dict(fog), "\ntrains whose first stop has OnPass:", dict(stops))
    print("doors that start ajar, (angles, ajarangles):", dict(ajar), "\npeople:", dict(makers))


def cubemaps(maps, step=7):
    """Is the cubemap that a material names the nearest one to the face"""
    place, checked = Counter(), 0
    for m, _ in maps.values():
        if m.version != 20:
            continue
        d, at, whole = m.data, lambda lump: m.lumps[lump][0], materials(m)[1]
        cubes = [U("<3i", d, at(42) + 16 * i) for i in range(m.lumps[42][1] // 16)]
        for f in range(m.lumps[7][1] // 56):
            found = re.fullmatch(r"maps/.*_(-?\d+)_(-?\d+)_(-?\d+)", whole[U("<h", d, at(7) + 56 * f + 10)[0]])
            if not found:
                continue
            mine = tuple(map(int, found.groups()))
            assert mine in cubes, "a material names a cubemap that is not there"
            if f % step:
                continue
            first, count = U("<ih", d, at(7) + 56 * f + 4)
            corners = [U("<3f", d, at(3) + 12 * U("<2H", d, at(12) + 4 * abs(e))[e < 0]) for e in U("<%di" % count, d, at(13) + 4 * first)]
            middle = [sum(c[x] for c in corners) / count for x in range(3)]
            far = math.dist(middle, mine)
            place[min(5, sum(math.dist(middle, c) < far for c in set(cubes)))] += 1
            checked += 1
    print("cubemaps by name: faces %d, nearer ones on the map: %s" % (checked, {k: "%.0f%%" % (100 * v / checked) for k, v in sorted(place.items())}))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    everything = load(Game(sys.argv[1]))
    looks(everything)
    cubemaps(everything)
