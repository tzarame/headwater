"""Repeats the proofs of docs/formats/animation.md on the bought game. Reads only, takes about 20 seconds on two cores.

python3 -P tools/model-study/check_bones.py "<folder that contains hl2>"
"""
import math
import multiprocessing
import os
import re
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import anim
import model
from anim import U
from check import cross, dot, sub, turn
from gamefiles import Game, Map, clean

FEET = "ValveBiped.Bip01_L_Foot", "ValveBiped.Bip01_R_Foot"


def difference(a, b):
    """Degrees between two quaternions"""
    a, b = ([v / math.hypot(*q) for v in q] for q in (a, b))
    chord = min(math.dist(a, b), math.dist(a, [-v for v in b]))
    return math.degrees(4 * math.asin(min(1, chord / 2)))


def grade(value, *limits):
    return next(("up to %g" % x for x in limits if value <= x), "more than %g" % limits[-1])


def check_bones(s, r):
    rest = anim.matrices(s.bones, {}, helped=False)
    for b, m in zip(s.bones, rest):
        back = anim.multiply(b["inverse"], m)
        r["rest pose times stored inverse is nothing", all(abs(back[i][j] - (i == j)) < (0.05 if j == 3 else 0.005) for i in range(3) for j in range(4))] += 1
        r["angles as Rz*Ry*Rx equal the quaternion", difference(anim.from_angles(b["angles"]), b["quat"]) < 0.1] += 1
        if b["rule"]:
            r["helper bone: known control, unit turns", 0 <= b["control"] < len(s.bones) and all(abs(math.hypot(*q) - 1) < 0.01 for _, at, _, turned in b["rule"] for q in (at, turned))] += 1
            r["helper bone: has a record in an animation of its file", any(s.bones[bone] is b for a in s.animations for _, _, bone, _ in s.records(a, 0))] += 1
    count, at = U("<2i", s.d, 240)
    for p in range(at, at + 92 * count, 92):
        bone, m = U("<i", s.d, p + 8)[0], [U("<3f", s.d, p + 12 + 16 * i) for i in range(3)]
        r["attachment: known bone, true turn", bone < len(s.bones) and all(abs(dot(m[i], m[j]) - (i == j)) < 0.01 for i in range(3) for j in range(3))] += 1
    count, at = U("<2i", s.d, 232)
    base = 1
    for p in range(at, at + 16 * count, 16):
        variants, step = U("<2i", s.d, p + 4)
        r["part: +8 is the product of earlier counts", step == base] += 1
        base *= variants


def check_animations(s, r):
    for a in s.animations:
        length = a["length"]
        last = (a["frames"] - 1) // length if length else 0
        for part in range(last + 1):
            frames = min(length + 1, a["frames"] - length * part) if length else a["frames"]
            for d, at, bone, flags in s.records(a, part):
                r["record: delta bit equal to that of the animation", bool(flags & 16) == bool(a["flags"] & 4)] += 1
                at += 4 + 6 * (flags >> 1 & 1) + 8 * (flags >> 5 & 1) + 6 * (flags & 1)
                for _ in range((flags >> 3 & 1) + (flags >> 2 & 1)):
                    for offset in U("<3h", d, at):
                        run, covered = at + offset, 0
                        while offset and covered < frames:
                            assert 0 < d[run] <= d[run + 1]
                            covered, run = covered + d[run + 1], run + 2 + 2 * d[run]
                        if offset:
                            r["curve covers exactly the frames of its part", covered == frames] += 1
                    at += 6
        poses = {}
        for part in range(last if length else 0):  # two parts store the same frame
            t = length * (part + 1)
            if t >= a["frames"]:
                continue
            one = s.pose(dict(a, parts=a["parts"][part : part + 1], length=0), length)
            for bone, (quat, place) in s.pose(a, t).items():
                if bone in one:
                    r["joint of parts, turns differ by", grade(difference(quat, one[bone][0]), 0.05, 0.5)] += 1
                    size = max(8, math.hypot(*place))
                    r["joint of parts, places differ by share", grade(math.dist(place, one[bone][1]) / size, 0.001, 0.01)] += 1
                elif not a["flags"] & 4:
                    r["bone without a record: other part has the rest pose within", grade(difference(quat, s.bones[bone]["quat"]), 0.05, 0.5)] += 1
        if a["flags"] & 1 and a["frames"] > 1:
            poses = [s.pose(a, t) for t in (0, a["frames"] - 1)]
            r["looped: last frame repeats the first", all(difference(q, poses[1][b][0]) < 0.2 for b, (q, _) in poses[0].items() if b in poses[1])] += 1


def check_sequences(s, r):
    count, at = U("<2i", s.d, 300)
    names = [anim.text(s.d, p + U("<i", s.d, p)[0]).lower() for p in range(at, at + 20 * count, 20)]
    for q in s.sequences:
        good = all(0 <= n < len(s.animations) for n in q["animations"])
        r["sequence: animation numbers valid", good] += 1
        if good and len(q["animations"]) == 1:
            r["sequence: loop bit equal to that of the animation", bool(q["flags"] & 1) == bool(s.animations[q["animations"][0]]["flags"] & 1)] += 1
        first = q["parameters"][0]
        if good and first >= 0 and names[first] == "move_yaw" and q["grid"][1] == 1:
            for i, n in enumerate(q["animations"]):
                moves = s.animations[n]["moves"]
                if moves and math.hypot(*moves[-1][8:10]) > 5:
                    want = q["ends"][0] + (q["ends"][2] - q["ends"][0]) * i / (q["grid"][0] - 1)
                    got = math.degrees(math.atan2(moves[-1][9], moves[-1][8]))
                    r["walk grid: direction of the step is the parameter", abs((got - want + 180) % 360 - 180) < 10] += 1


def moved(a, t):
    """Way of the model from frame 0 to frame t"""
    before, start = (0, 0, 0), 0
    for end, _, v0, v1, _, x, y, z, *place in a["moves"]:
        if t <= end:
            f = (t - start) / (end - start)
            way = v0 * f + (v1 - v0) * f * f / 2
            return before[0] + way * x, before[1] + way * y, before[2] + way * z
        before, start = place, end
    return before


def check_steps(s, r):
    for a in s.animations:
        before = (0, 0, 0)
        for m in a["moves"]:
            way, before = sub(m[8:11], before), m[8:11]
            if math.hypot(*way) > 1:
                r["movement: step is (v0 + v1) / 2 along the direction", math.dist(way, [(m[2] + m[3]) / 2 * v for v in m[5:8]]) < 0.1 + 0.02 * math.hypot(*way)] += 1
    names = {b["name"]: i for i, b in enumerate(s.bones)}
    if FEET[0] not in names or not s.path.startswith("models/humans/"):
        return
    walks = [a for a in s.animations if "walk" in a["name"].lower() and not a["flags"] & 4 and a["moves"] and math.hypot(*a["moves"][-1][8:11]) > 20]
    for a in walks[:40]:
        slides = {"added": [], "left out": []}
        feet = []
        for t in range(a["frames"]):
            m = anim.matrices(s.bones, s.pose(a, t))
            feet.append(([[row[3] for row in m[names[f]]] for f in FEET], moved(a, t)))
        for (p, way), (q, next_way) in zip(feet, feet[1:]):
            low = min((0, 1), key=lambda f: p[f][2] + q[f][2])
            step = sub(q[low], p[low])
            slides["left out"].append(math.hypot(step[0], step[1]))
            slides["added"].append(math.hypot(step[0] + next_way[0] - way[0], step[1] + next_way[1] - way[1]))
        for name, v in slides.items():
            r["walk: lower foot slides in a frame, movement " + name, grade(sorted(v)[len(v) // 2], 0.5, 1)] += 1


def outside(box, points):
    return max(max(box[k] - p[k], p[k] - box[k + 3]) for p in points for k in range(3))


def check_mesh(s, r):
    path = s.path
    data = game.read(path[:-3] + "vvd")
    if data is None or not s.sequences:
        return
    static, many = bool(U("<i", s.d, 152)[0] & 16), "one bone" if len(s.bones) == 1 else "many bones"
    vvd, mdl, vtx = model.read_vvd(data), model.read_mdl(s.d), model.read_vtx(game.read(path[:-3] + "dx90.vtx"))
    for w in vvd["weights"]:
        n = w[6]
        r["weights: 1 to 3 known bones, sum 1", 1 <= n <= 3 and max(w[3 : 3 + n]) < len(s.bones) and abs(sum(w[:n]) - 1) < 0.001 and not any(w[n:3])] += 1
    corners = [c for _, c in model.triangles(mdl, vvd, vtx)]
    edges = [(c[i], c[i + 1]) for c in corners for i in range(0, len(c), 3)]
    helped = {i for i, w in enumerate(vvd["weights"]) if any(s.bones[b]["rule"] for b in w[3 : 3 + w[6]])}
    touched = [e for e in edges if e[0] in helped or e[1] in helped][::4]
    edges = edges[:: len(edges) // 700 + 1]
    used = sorted({i for e in edges + touched for i in e})
    number = {v: i for i, v in enumerate(used)}
    rest, weights = [vvd["vertices"][i][:3] for i in used], [vvd["weights"][i] for i in used]
    holders, todo = [s], list(s.included)
    while todo:
        holders.append(anim.Skeleton(game, clean(todo.pop(0))))
        todo += holders[-1].included
    whole = [(h, q) for h in holders for q in h.sequences if not q["flags"] & 4 and q["animations"] and max(q["animations"]) < len(h.animations)
             and not h.animations[q["animations"][0]]["flags"] & 4]
    idle = next(((h, q) for h, q in whole if q["action"] == "ACT_IDLE" and q["share"] > 0), None)
    for n, (h, q) in enumerate(whole[:: len(whole) // 8 + 1] + [idle] * bool(idle)):
        a, names = h.animations[q["animations"][0]], {b["name"]: i for i, b in enumerate(h.bones)}
        pose = h.pose(a, a["frames"] // 2 if n else 0)
        points = anim.skin(s.bones, anim.matrices(s.bones, pose, names), rest, weights)
        if n == 0 and h is s and q is s.sequences[0]:
            r["first sequence is the rest pose, flag 0x10 " + ("set" if static else "not set"), max(map(math.dist, points, rest)) < 0.1] += 1
            if not static:
                r["box of the model holds the rest pose", outside(mdl["box"], rest) < 0.1] += 1
                r["box of the model holds the first sequence", outside(mdl["box"], points) < 0.1] += 1
        if h is s:
            r["box of the sequence holds the mesh, " + many, outside(q["box"], points) < 1 + 0.02 * max(q["box"][k + 3] - q["box"][k] for k in range(3))] += 1
        if len(s.bones) > 1:
            wrong = [(*w[:3], *((b + 1) % len(s.bones) for b in w[3:6]), w[6]) for w in weights]
            for name, p in (("", points), (", control with bone + 1", anim.skin(s.bones, anim.matrices(s.bones, pose, names), rest, wrong))):
                for i, j in edges:
                    before, after = math.dist(rest[number[i]], rest[number[j]]), math.dist(p[number[i]], p[number[j]])
                    r["edge torn" + name, abs(after - before) > 1 and not before / 3 < after < before * 3] += 1
        if any(b["rule"] and names.get(s.bones[b["control"]]["name"]) in pose for b in s.bones):
            plain = anim.skin(s.bones, anim.matrices(s.bones, pose, names, helped=False), rest, weights)
            for power, name in ((1, "mean"), (2, "mean square")):
                ruled, still = (sum(abs(math.dist(p[number[i]], p[number[j]]) - math.dist(rest[number[i]], rest[number[j]])) ** power for i, j in touched) for p in (points, plain))
                r["helper bone: with its rule the %s stretch of edges is less than without" % name, ruled < still] += 1
        if (h, q) == idle and FEET[0] in {b["name"] for b in s.bones} and n:
            low, high = min(p[2] for p in points), max(p[2] for p in points)
            r["person in ACT_IDLE: feet at 0 within 2, height 55 to 85", abs(low) < 2 and 55 < high - low < 85] += 1


def in_piece(piece, p):
    points, corners = piece
    for t in corners:
        a, b, c = (points[i] for i in t)
        n = cross(sub(b, a), sub(c, a))
        if dot(n, sub(p, a)) > 0.5 * math.hypot(*n):
            return False
    return True


def check_solids(s, r):
    data, shape = game.read(s.path[:-3] + "phy"), game.read(s.path[:-3] + "vvd")
    if data is None:
        return
    phy, names = model.read_phy(data), {b["name"].lower(): i for i, b in enumerate(s.bones)}
    blocks = [v.lower() for v in re.findall(r'solid\s*\{[^}]*?"name"\s+"([^"]*)"', phy["text"])]
    r["PHY: a text block for every solid", len(blocks) == len(phy["solids"])] += 1
    if len(blocks) < 2:
        return
    vvd = model.read_vvd(shape)
    for name, pieces in zip(blocks, phy["solids"]):
        r["PHY with many solids: name is a bone", name in names] += 1
        bone = names[name]
        own = [v[:3] for v, w in zip(vvd["vertices"], vvd["weights"]) if w[6] == 1 and w[3] == bone]
        for p in own[:: len(own) // 30 + 1]:
            r["vertex inside the solid of its bone, bone space", any(in_piece(q, anim.apply(s.bones[bone]["inverse"], p)) for q in pieces)] += 1
            r["vertex inside the solid of its bone, model space", any(in_piece(q, p) for q in pieces)] += 1


def check_model(path):
    r, s = Counter(), anim.Skeleton(game, path)
    for check in (check_bones, check_animations, check_sequences, check_steps, check_mesh, check_solids):
        check(s, r)
    return r


def check_map(path):
    """Models without flag 0x10: which pose sinks less into the solid parts of the map?"""
    r, m, cache = Counter(), Map(game, path), {}
    for e in m.entities():
        name = clean(e.get("model", ""))
        if not name.endswith(".mdl"):
            continue
        if game.read(name) is None:
            r["entity: model missing", name] += 1
            continue
        kind = "npc" if e["classname"].startswith("npc_") else e["classname"]
        r["entities with a model", kind] += 1
        for key in ("defaultanim", "sequence"):
            if e.get(key):
                r["entity: sequence named by the key is found", key, bool(anim.find(game, name, e[key].lower()))] += 1
        if kind not in ("prop_physics", "prop_dynamic", "prop_ragdoll", "prop_door_rotating", "npc"):
            continue
        if name not in cache:
            s, cache[name] = anim.Skeleton(game, name), None
            if not U("<i", s.d, 152)[0] & 16 and game.read(name[:-3] + "vvd"):
                h, q = anim.find(game, name, "0")
                vvd = model.read_vvd(game.read(name[:-3] + "vvd"))
                step = len(vvd["vertices"]) // 60 + 1
                rest = [v[:3] for v in vvd["vertices"][::step]]
                pose = h.pose(h.animations[q["animations"][0]], 0)
                cache[name] = rest, anim.skin(s.bones, anim.matrices(s.bones, pose, {b["name"]: i for i, b in enumerate(h.bones)}), rest, vvd["weights"][::step])
        if cache[name]:
            t, origin = turn([float(v) for v in e.get("angles", "0 0 0").split()]), [float(v) for v in e["origin"].split()]
            for pose, points in zip(("rest pose", "first sequence"), cache[name]):
                for p in points:
                    r["vertices in solid leaves, %s, %s" % (kind, pose), m.leaf([dot(t[k], p) + origin[k] for k in range(3)])[1]] += 1
    return r


def run(job):
    return globals()[job[0]](job[1])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    jobs = [("check_map", p) for p in game.maps() if os.path.getsize(game.index[p])]
    jobs += [("check_model", p) for p in sorted(game.index) if p.endswith(".mdl")]
    total = Counter()
    with multiprocessing.get_context("fork").Pool(2) as pool:
        for r in pool.imap_unordered(run, jobs, 4):
            total.update(r)
    groups = defaultdict(dict)
    for name, count in total.items():
        groups[name[0] if len(name) < 3 else ": ".join(map(str, name[:-1]))][name[-1]] = count
    for name, counts in sorted(groups.items()):
        print("%-75s %s" % (name, ", ".join("%s %d" % (k, v) for k, v in sorted(counts.items(), key=str))))
