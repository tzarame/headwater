"""Every connection that a map adds while it is played: docs/behaviour/map-logic.md, 2.7. Reads HL2, the episodes and Lost Coast. Holds no game data.

python3 -P tools/map-study/addoutput.py "<folder that holds hl2>" [all]      three seconds; `all` prints each of them
"""
import collections
import os
import re
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
from check_maps import Entity  # noqa: E402

ADDED = re.compile(r"(\w+) ([^:]+):(\w+):([^:]*):(\d+(?:\.\d+)?):(-?\d+)")   # output, target, input, parameter, delay, count


def entities(path):
    with open(path, "rb") as f:
        start, length = struct.unpack("<2i", (f.read(16)[8:] + bytes(8))[:8])
        f.seek(start)
        text = f.read(length).rstrip(b"\0").decode("latin1")
    return [Entity(b) for b in re.findall(r"\{(.*?)\n\}", text, re.S)]


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    twice = 0
    for top in "hl2", "episodic", "ep2", "lostcoast":
        folder, last, added, inner, to = os.path.join(sys.argv[1], top, "maps"), *(collections.Counter() for _ in range(4))
        for file in sorted(f for f in os.listdir(folder) if f.endswith(".bsp")) if os.path.isdir(folder) else []:
            for i, e in enumerate(entities(os.path.join(folder, file))):
                last.update(o[5] for o in e.out)
                same = [o for o, n in collections.Counter(e.out).items() if n > 1]
                twice += len(same)
                for o in e.out:
                    if o[2].lower() == "addoutput":
                        parts = ADDED.fullmatch(o[3])
                        assert parts, "%s #%d: another way to write it: %s" % (file, i, o[3])
                        added[file[:-4]] += 1
                        inner[parts[6]] += 1
                        to[parts[2] if parts[2].startswith("!") else "a name"] += 1
                        if "all" in sys.argv or parts[6] == "0":
                            print("  %s #%d %s %s.%s +%s to %s: %s" % (file[:-4], i, e.kind, e.name, o[0], o[4], o[1], o[3]))
        print("%s: last field of the plain connections %s; added %d %s, their last field %s, they go to %s" % (top, dict(last), sum(added.values()), dict(added), dict(inner), dict(to)))
    print("plain connections that one object holds twice, letter for letter:", twice)
