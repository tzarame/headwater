"""The stored graphs of nodes, and whether people can walk to the places where scenes and scripts want them.
docs/behaviour/acting.md, section 5. Holds no game data.

python3 -P tools/acting-study/ways.py "<folder that contains hl2>" [map ...]      without maps only the graphs are checked: 5 seconds
"""
import collections
import heapq
import math
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "physics-study"), os.path.join(HERE, "..", "model-study"), os.path.join(HERE, "..", "map-study")]
import bodies  # noqa: E402
from check_maps import Game, load  # noqa: E402
from scenes import acts, key, read_all, whom  # noqa: E402

U, Counter = struct.unpack_from, collections.Counter
HALF, TALL, STEP = 13.0, 72.0, 20.0  # a person: the box that the models of people carry, and the step of our player
# they open, move or break: a way is not closed by them
MOVING = ("prop_door_rotating", "func_door", "func_door_rotating", "func_movelinear", "func_tracktrain", "func_breakable", "func_brush", "momentary_rot_button",
          "func_rotating", "func_button", "prop_dynamic")


def read_graph(d):
    """(version, revision of the map, nodes, links, numbers of the nodes in the text of the map)"""
    version, revision, count = U("<3i", d)
    at, nodes, links = 12, [], []
    for _ in range(count):
        v = U("<14fBHh", d, at)
        nodes.append(dict(place=v[:3], yaw=v[3], feet=v[4:14], kind=v[14], flags=v[15], zone=v[16]))
        at += 61
    for _ in range(U("<i", d, at)[0]):
        v = U("<2h10B", d, at + 4 + 14 * len(links))
        links.append((v[0], v[1], v[2:]))
    at += 4 + 14 * len(links)
    assert at + 4 * count == len(d), "bytes are left"
    return version, revision, nodes, links, U("<%di" % count, d, at)


def graphs(game, maps):
    found, human = Counter(), Counter()
    for name, (m, entities) in maps.items():
        d = game.read("maps/graphs/%s.ain" % name)
        version, revision, nodes, links, ids = read_graph(d)
        found.update(graphs=1, nodes=len(nodes), links=len(links))
        found["revision of the map is the same"] += revision == U("<i", m.data, 1032)[0]
        there = {int(e.keys["nodeid"]): e for e in entities if e.kind.startswith("info_node") and "link" not in e.kind and "nodeid" in e.keys}
        found["nodes at the place of the entity with their number"] += sum(i in there and math.dist(there[i].point()[:2], n["place"][:2]) < 0.1 for i, n in zip(ids, nodes))
        human.update(ways[0] for *_, ways in links)
        assert all(nodes[a]["zone"] == nodes[b]["zone"] for a, b, _ in links)
    print(dict(found), "\nhow a person takes a link:", dict(human))


class World:
    def __init__(self, game, m, entities, models):
        self.scene, self.sides = bodies.Scene(game, m, entities, models), {}
        _, _, self.nodes, self.links, _ = read_graph(game.read("maps/graphs/%s.ain" % os.path.basename(m.name)))
        self.feet = [(*n["place"][:2], n["place"][2] + n["feet"][0]) for n in self.nodes]
        self.next = collections.defaultdict(list)
        for a, b, ways in self.links:
            if ways[0] & 1:
                for x, y in ((a, b), (b, a)):
                    self.next[x].append((y, math.dist(self.feet[a], self.feet[b])))

    def near(self, low, high):
        for t in self.scene.still.near(low, high):
            if t.kind not in MOVING:
                for b in t.bodies:
                    if all(b.low[i] < high[i] and b.high[i] > low[i] for i in range(3)):
                        if id(b) not in self.sides:
                            self.sides[id(b)] = b, [(n, max(bodies.dot(n, p) for p in b.points)) for n in b.normals]
                        yield b, self.sides[id(b)][1]

    def free(self, x, y, z):
        """Room for a person whose feet are at z; a step is allowed for"""
        low, high = (x - HALF, y - HALF, z + STEP), (x + HALF, y + HALF, z + TALL)
        middle, half = (x, y, z + (STEP + TALL) / 2), (HALF, HALF, (TALL - STEP) / 2)
        return not any(all(bodies.dot(n, middle) - sum(abs(v) * h for v, h in zip(n, half)) < d - 0.02 for n, d in sides) for _, sides in self.near(low, high))

    def floor(self, x, y, z, up, down, half=4.0):
        best = None
        for b, sides in self.near((x - half, y - half, z - down), (x + half, y + half, z + up)):
            top = b.high[2]
            for n, d in sides:
                side = n[0] * x + n[1] * y - (abs(n[0]) + abs(n[1])) * half - d
                if n[2] > 1e-6:
                    top = min(top, -side / n[2])
                elif side + n[2] * (z + up) >= 0:
                    break
            else:
                if z - down <= top <= z + up + 0.01 and (best is None or top > best):
                    best = top
        return best

    def stand(self, p):
        for half in (HALF, 4.0):
            z = self.floor(*p, STEP, 60, half)
            if z is not None and self.free(p[0], p[1], z):
                return p[0], p[1], z

    def straight(self, a, b):
        steps, z = max(1, math.ceil(math.dist(a[:2], b[:2]) / 8)), a[2]
        for i in range(1, steps + 1):
            x, y = (a[k] + (b[k] - a[k]) * i / steps for k in (0, 1))
            z = self.floor(x, y, z, STEP, STEP + 4)
            if z is None or not self.free(x, y, z):
                return False
        return abs(z - b[2]) < STEP

    def way(self, a, b):
        """What leads from a to b: 'straight', 'nodes' or why nothing does; and the length"""
        a, b = self.stand(a), self.stand(b)
        if not a or not b:
            return "no room at the %s" % ("end" if a else "start"), 0
        if self.straight(a, b):
            return "straight", math.dist(a, b)
        doors = lambda p: {i: d for d, i in sorted((math.dist(p, self.feet[i]), i) for i in self.next)[:8] if d < 800 and self.straight(p, self.feet[i])}
        first, last, done = doors(a), doors(b), set()
        todo = [(d, i) for i, d in first.items()]
        heapq.heapify(todo)
        while todo:
            d, i = heapq.heappop(todo)
            if i == -1:
                return "nodes", d
            if i not in done:
                done.add(i)
                if i in last:
                    heapq.heappush(todo, (d + last[i], -1))
                for j, more in self.next[i]:
                    heapq.heappush(todo, (d + more, j))
        return "no node near" if not first or not last else "no way between the nodes", 0


def moves(entities, scenes):
    """(what asks, who, from, to)"""
    names = collections.defaultdict(list)
    for e in entities:
        if e.name:
            names[e.name].append(e)
    is_person = lambda e: e.kind.startswith(("npc_", "generic_actor", "cycler_actor")) and not e.kind.startswith(("npc_manhack", "npc_headcrab", "npc_zombie", "npc_crow", "npc_ich"))
    for e in entities:
        if e.kind == "logic_choreographed_scene" and key(e.keys["scenefile"]) in scenes:
            before = {}
            for a, x in sorted(acts(scenes[key(e.keys["scenefile"])]), key=lambda v: v[1]["start"]):
                who = [p for p in whom(a["name"], e, names) if is_person(p)]
                to = whom(x["what"][0], e, names) if x["kind"] == "move" else []
                if who and to and "origin" in to[0].keys:
                    start = before.get(a["name"])
                    yield "next move of a scene" if start else "first move of a scene", who[0].name, start or tuple(who[0].point()), tuple(to[0].point())
                    before[a["name"]] = tuple(to[0].point())
        elif e.kind == "scripted_sequence" and e.keys.get("m_fmoveto") in ("1", "2", "3"):
            for p in [p for p in names.get(e.keys.get("m_iszentity", "").lower(), []) if is_person(p)][:1]:
                yield "script", p.name, tuple(p.point()), tuple(e.point())


def main(root, *wanted):
    game = Game(root)
    maps = load(game)
    for name, (m, _) in maps.items():
        m.name = name
    graphs(game, maps)
    if not wanted:
        return
    scenes, total, models, sample = read_all(game), collections.defaultdict(Counter), {}, random.Random(5)
    for name in wanted:
        world = World(game, *maps[name], models)
        ground = [x for x in world.links if world.nodes[x[0]]["kind"] == world.nodes[x[1]]["kind"] == 2]
        for title, some in (("links open to a person", [x for x in ground if x[2][0] == 1]), ("links closed to a person", [x for x in ground if x[2][0] == 0])):
            for a, b, _ in sample.sample(some, min(40, len(some))):
                total[title]["can be walked" if world.straight(world.feet[a], world.feet[b]) else "cannot"] += 1
        for what, who, a, b in moves(maps[name][1], scenes):
            found, length = world.way(a, b)
            total[what][found] += 1
            if not length and found != "straight":
                print("  %s %s: %s from %s to %s" % (name, who, found, [round(v) for v in a], [round(v) for v in b]))
    print(*("%s: %s" % (k, dict(v)) for k, v in total.items()), sep="\n")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(*sys.argv[1:])
