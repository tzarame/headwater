"""Do doors and other entities made of brushes stop the light of lamps when a map is baked? openspec/changes/ray-tracing/design.md. Holds no game data.

python3 -P tools/light-study/entity_shadows.py "<folder that contains hl2>" [map ...]      ten seconds for all maps

As detail_shadows.py: the baked light of a style that one lamp alone has against the light worked out from its record, where no wall is in the
way but an entity is, by the class of the entity.
"""
import collections
import multiprocessing
import os
import re
import statistics
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
import detail_shadows  # noqa: E402
from detail_shadows import U, crosses, walls  # noqa: E402
from gamefiles import Game, Map  # noqa: E402


def entities(m):
    """[(class, planes)] of all solid brushes of entities, where they stand at the start"""
    d, at = m.data, lambda lump: m.lumps[lump][0]
    out = []
    for text in d[at(0) : sum(m.lumps[0][:2])].decode("latin1").split("}"):
        keys = dict(re.findall(r'"([^"]+)" "([^"]*)"', text))
        if not re.fullmatch(r"\*\d+", keys.get("model", "")):
            continue
        shift = [float(x) for x in keys.get("origin", "0 0 0").split()]
        todo, brushes = [U("<i", d, at(14) + 48 * int(keys["model"][1:]) + 36)[0]], set()
        while todo:
            node = todo.pop()
            if node >= 0:
                todo += U("<2i", d, at(5) + 32 * node + 4)
                continue
            first, count = U("<2H", d, at(10) + 32 * (-1 - node) + 24)
            brushes.update(U("<%dH" % count, d, at(17) + 2 * first))
        for b in brushes:
            side, sides, contents = U("<3i", d, at(18) + 12 * b)
            if contents & 1:
                planes = [U("<4f", d, at(1) + 20 * U("<H", d, at(19) + 8 * s)[0]) for s in range(side, side + sides)]
                out.append((keys["classname"], [(x, y, z, far + x * shift[0] + y * shift[1] + z * shift[2]) for x, y, z, far in planes]))
    return out


def one(job):
    m, found = Map(Game(job[0]), "maps/%s.bsp" % job[1]), collections.defaultdict(list)
    if m.version != 20:
        return {}
    own, still = entities(m), walls(m)
    names = [None]

    def way(planes, a, b):
        """Stands in for `crosses` there: remembers which class is in the way, and tells whether a wall is"""
        hit = {name for name, brush in own if crosses(brush, a, b)}
        names[0] = hit
        return any(crosses(p, a, b) for p in still)

    # One brush that stands for all, so that this is asked once for each sample.
    detail_shadows.walls, before, detail_shadows.crosses, plain = lambda _: [None], detail_shadows.walls, way, crosses
    classes = []

    class Out(list):
        def append(self, row):
            classes.append(names[0])
            super().append(row)

    rows, _ = detail_shadows.samples(m, Out())
    detail_shadows.walls, detail_shadows.crosses = before, plain
    for (ratio, is_wall), hit in zip(rows, classes):
        if not is_wall and len(hit) < 2:
            found[next(iter(hit), "nothing")].append(ratio)
    return dict(found)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    names = sys.argv[2:] or [p[5:-4] for p in Game(sys.argv[1]).maps()]
    found = collections.defaultdict(list)
    with multiprocessing.Pool(4) as pool:
        for part in pool.imap_unordered(one, [(sys.argv[1], n) for n in names]):
            for name, rows in part.items():
                found[name] += rows
    for name, v in sorted(found.items(), key=lambda own: -len(own[1])):
        middle = ["%.2f" % q for q in statistics.quantiles(v)] if len(v) > 1 else v
        print("%-24s samples %6d, baked / worked out: quartiles %s, dark (below 0.1) %.0f%%" % (name, len(v), middle, 100 * sum(r < 0.1 for r in v) / len(v)))
