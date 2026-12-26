"""Which rule moves the helper bones? Candidates compared on the files. docs/formats/animation.md, 3.3. Holds no game data.

python3 -P tools/model-study/helpers.py "<folder that contains hl2>"      about a minute, 3 processes
"""
import collections
import math
import multiprocessing
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import model  # noqa: E402
from anim import Skeleton, apart, apply, helper, matrix, mean, multiply  # noqa: E402
from gamefiles import Game, clean  # noqa: E402

# Weight of a sample by x = angle to the sample / its limit, for x < 1.
SHAPES = {
    "linear": lambda x: 1 - x,
    "square": lambda x: (1 - x) ** 2,
    "cosine": lambda x: math.cos(math.pi / 2 * x),
    "smooth step": lambda x: 1 - 3 * x * x + 2 * x**3,
    "equal": lambda x: 1.0,
}


def rules():
    """name -> function(bone, turn of its control) giving turn and place"""
    rest = lambda b, q=None: (b["quat"], b["place"])
    first = lambda b, q=None: (b["rule"][0][3], b["rule"][0][2])

    def nearest(b, q):
        r = min(b["rule"], key=lambda r: apart(q, r[1]))
        return r[3], r[2]

    def weighted(shape, away=nearest, reach=1.0, fill=None, only=None):
        """away: when no sample is within its limit; fill: what gets the share that is missing to 1"""
        def go(b, q):
            items = [(apart(q, r[1]) * r[0] / reach, r) for r in b["rule"]]
            items = sorted(((shape(x), r[3], r[2]) for x, r in items if x < 1), key=lambda i: -i[0])[:only]
            total = sum(i[0] for i in items)
            if fill and total < 1:
                items.append((1 - total, *fill(b, q)))
            return mean(items) if fill or total > 1e-9 else away(b, q)
        return go

    linear = SHAPES["linear"]
    return {
        "rest pose": rest, "nearest sample": nearest,
        "1 / angle, no limit": lambda b, q: mean([(1 / max(apart(q, r[1]), 1e-6), r[3], r[2]) for r in b["rule"]]),
        "1 / angle^2, no limit": lambda b, q: mean([(1 / max(apart(q, r[1]), 1e-6) ** 2, r[3], r[2]) for r in b["rule"]]),
        **{name: weighted(shape) for name, shape in SHAPES.items()},
        "linear, away: rest": weighted(linear, rest), "linear, away: first": weighted(linear, first),
        "linear, rest fills up to 1 (chosen)": helper,
        "linear, first fills up to 1": weighted(linear, fill=first), "linear, nearest fills up to 1": weighted(linear, fill=nearest),
        "linear, limit is of half the angle": weighted(linear, reach=2.0), "linear, two heaviest": weighted(linear, only=2),
    }


RULES = rules()


def holders(s):
    out, todo, seen = [s], [clean(p) for p in s.included], {s.path}
    while todo:
        path = todo.pop(0)
        if path not in seen:
            seen.add(path)
            out.append(Skeleton(game, path))
            todo += [clean(p) for p in out[-1].included]
    return out


def movements(s):
    """(skeleton, animation) of all that is a full pose, not an addition"""
    out = []
    for h in holders(s):
        for n in sorted({q["animations"][0] for q in h.sequences if not q["flags"] & 4 and q["animations"]}):
            if n < len(h.animations) and not h.animations[n]["flags"] & 0x24:
                out.append((h, h.animations[n]))
    return out


def own(s, h, pose):
    """Turn and place of every bone of s from a pose of h"""
    names = {b["name"].lower(): i for i, b in enumerate(h.bones)}
    return [pose.get(names.get(b["name"].lower())) or (b["quat"], b["place"]) for b in s.bones]


def stretch(path):
    """Edges of the mesh that touch a helper bone, in moments of real movements"""
    r, s, chance = collections.Counter(), Skeleton(game, path), random.Random(path)
    helped = [i for i, b in enumerate(s.bones) if b["rule"]]
    r["bones"] += len(helped)
    vvd = model.read_vvd(game.read(path[:-3] + "vvd"))
    mesh = model.triangles(model.read_mdl(s.d), vvd, model.read_vtx(game.read(path[:-3] + "dx90.vtx")))
    held = {i for i, w in enumerate(vvd["weights"]) if any(b in helped for b in w[3 : 3 + w[6]])}
    edges = sorted({tuple(sorted(e)) for _, c in mesh for i in range(0, len(c), 3) for e in ((c[i], c[i + 1]), (c[i + 1], c[i + 2])) if e[0] in held or e[1] in held})
    edges = [e for e in chance.sample(edges, min(500, len(edges))) if math.dist(vvd["vertices"][e[0]][:3], vvd["vertices"][e[1]][:3]) > 0.1]
    used = sorted({v for e in edges for v in e})
    # An edge belongs to the helper bone with the largest share in its ends.
    kinds = [s.bones[max((w, b) for v in e for w, b in zip(vvd["weights"][v][:3], vvd["weights"][v][3:6]) if w > 0 and b in helped)[1]]["name"].split("_")[-1].lower() for e in edges]
    length = [math.dist(vvd["vertices"][a][:3], vvd["vertices"][b][:3]) for a, b in edges]
    # A vertex is shifted by share * matrix * place in the bone, so the place in the bone is needed once.
    parts = {v: [(w, b, apply(s.bones[b]["inverse"], vvd["vertices"][v][:3])) for w, b in zip(vvd["weights"][v][:3], vvd["weights"][v][3:6]) if w > 0] for v in used}
    ways = movements(s)
    for _ in range(12):
        h, a = chance.choice(ways)
        pose = own(s, h, h.pose(a, chance.randrange(a["frames"])))
        world = []
        for i, b in enumerate(s.bones):
            world.append(matrix(*pose[i]) if b["parent"] < 0 else multiply(world[b["parent"]], matrix(*pose[i])))
        for name, rule in RULES.items():
            for i in helped:
                b = s.bones[i]
                world[i] = multiply(world[b["parent"]], matrix(*rule(b, pose[b["control"]][0])))
            place = {}
            for v in used:
                points = [(w, apply(world[b], p)) for w, b, p in parts[v]]
                place[v] = [sum(w * p[k] for w, p in points) for k in range(3)]
            for (x, y), before, kind in zip(edges, length, kinds):
                share = abs(math.log(max(math.dist(place[x], place[y]), 1e-3) / before))
                r["stretch", name, "sum"] += share
                r["stretch", name, "square"] += share * share
                r["stretch", name, "torn"] += share > math.log(2)
                r["by bone", name, kind, "sum"] += share
                r["by model", name, path, "sum"] += share
        r["edges"] += len(edges)
        for kind in kinds:
            r["by bone", "edges", kind, "sum"] += 1
    return r


def key(b):
    """Bones with the same samples are studied once."""
    return b["name"].lower(), tuple(tuple(round(v, 4) for v in (r[0], *r[1], *r[2], *r[3])) for r in b["rule"])


def jumps(path):
    """Neighbouring frames of real movements"""
    r, s, chance = collections.Counter(), Skeleton(game, path), random.Random(path)
    helped = [b for b in s.bones if b["rule"]]
    ways = [(h, a) for h, a in movements(s) if a["frames"] > 2]
    for _ in range(300):
        h, a = chance.choice(ways)
        start = chance.randrange(a["frames"] - 2)
        poses = [own(s, h, h.pose(a, start + k)) for k in range(3)]
        for b in helped:
            turns = [p[b["control"]][0] for p in poses]
            near = sum(apart(turns[0], x[1]) * x[0] < 1 for x in b["rule"])
            r["samples within their limit", b["name"].split("_")[-1].lower(), min(near, 4)] += 1
            step = [math.degrees(apart(turns[k], turns[k + 1])) for k in (0, 1)]
            for name, rule in RULES.items():
                got = [rule(b, q)[0] for q in turns]
                moved = [math.degrees(apart(got[k], got[k + 1])) for k in (0, 1)]
                r["jump", name, "more than 2 x control + 1"] += sum(m > 2 * c + 1 for m, c in zip(moved, step))
                r["jump", name, "sum"] += sum(moved)
                r["jump", name, "worst"] = max(r["jump", name, "worst"], max(m - 2 * c for m, c in zip(moved, step)))
            r["steps"] += 2
    return r


def along(a, b, share):
    c = sum(x * y for x, y in zip(a, b))
    b, c = (b, c) if c >= 0 else ([-v for v in b], -c)
    angle = math.acos(min(1.0, c))
    if angle < 1e-4:
        return a
    return tuple((math.sin((1 - share) * angle) * x + math.sin(share * angle) * y) / math.sin(angle) for x, y in zip(a, b))


def samples(sets):
    """What the samples say themselves: every sample at its own place, the even bend of elbows, a sample left out, sweeps over the borders"""
    r, chance = collections.Counter(), random.Random(1)
    for name, count, b in sets:
        short = name.split("_")[-1].lower()
        ways = [(chance.choice(b["rule"])[1], tuple(chance.gauss(0, 1) for _ in range(4))) for _ in range(6)]
        for title, rule in RULES.items():
            for i, x in enumerate(b["rule"]):
                off = math.degrees(apart(rule(b, x[1])[0], x[3]))
                r["own sample", title, "count"] += count
                r["own sample", title, "sum"] += count * off
                r["own sample", title, "off by more than 5"] += count * (off > 5)
                others = {**b, "rule": b["rule"][:i] + b["rule"][i + 1 :]}
                if any(apart(x[1], o[1]) * o[0] < 0.999 for o in others["rule"]):
                    r["left out", title, "count"] += count
                    r["left out", title, "sum"] += count * math.degrees(apart(rule(others, x[1])[0], x[3]))
            if short in ("elbow", "knee"):
                a, z = b["rule"]
                for k in range(1, 20):
                    off = math.degrees(apart(rule(b, along(a[1], z[1], k / 20))[0], along(a[3], z[3], k / 20)))
                    r["half of the bend", title, "worst"] = max(r["half of the bend", title, "worst"], off)
            for a, z in ways:
                size = math.hypot(*z)
                z = tuple(v / size for v in z)
                steps = max(2, round(math.degrees(apart(a, z)) * 4))
                before = None
                for k in range(steps + 1):
                    now = rule(b, along(a, z, k / steps))[0]
                    if before:
                        r["sweep by 0.25", title, "worst"] = max(r["sweep by 0.25", title, "worst"], math.degrees(apart(before, now)))
                        r["sweep by 0.25", title, "over 5"] += apart(before, now) > math.radians(5)
                    before = now
                r["sweep by 0.25", title, "count"] += 1
    return r


def run(job):
    return globals()[job[0]](job[1])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    paths, sets, unlike, at_rest = [], {}, {}, 0
    for p in sorted(game.index):
        if p.startswith("models/") and p.endswith(".mdl"):
            s = Skeleton(game, p)
            helped = [b for b in s.bones if b["rule"]]
            for b in helped:
                sets.setdefault(key(b), [0, b])[0] += 1
                at_rest += apart(b["rule"][0][3], b["quat"]) < math.radians(1)
            if helped:
                paths.append(p)
                unlike.setdefault((frozenset(map(key, helped)), tuple(s.included)), p)
    work = [(name, count, b) for (name, _), (count, b) in sets.items()]
    print("models %d, helper bones %d, unlike sets of samples %d, unlike sets of movements %d" % (len(paths), sum(count for _, count, _ in work), len(work), len(unlike)))
    print("first sample has the turn of the rest pose within 1 degree: %d" % at_rest)
    jobs = [("stretch", p) for p in paths] + [("jumps", p) for p in unlike.values()] + [("samples", work[i::6]) for i in range(6)]
    total = collections.Counter()
    with multiprocessing.get_context("fork").Pool(3) as pool:
        for r in pool.imap_unordered(run, jobs):
            for k, v in r.items():
                total[k] = max(total[k], v) if k[-1] == "worst" else total[k] + v
    t = total
    print("edges x moments %d, steps between frames %d" % (t["edges"], t["steps"]))
    print("%-36s %8s %8s %7s | %7s %6s %6s | %6s %6s | %6s | %6s | %6s %6s" % ("rule", "stretch", "square", "torn", "jumps", "worst", "way", "own", "off 5", "left", "half", "sweep", "over 5"))
    print("jumps: " + ", ".join("%s %d" % (name, t["jump", name, "more than 2 x control + 1"]) for name in RULES))
    for name in RULES:
        n, m = t["edges"], t["steps"]
        print("%-36s %8.4f %8.4f %6.2f%% | %6.3f%% %6.1f %6.3f | %6.2f %5.1f%% | %6.1f | %6.2f | %6.1f %6d" % (
            name, t["stretch", name, "sum"] / n, math.sqrt(t["stretch", name, "square"] / n), 100 * t["stretch", name, "torn"] / n,
            100 * t["jump", name, "more than 2 x control + 1"] / m, t["jump", name, "worst"], t["jump", name, "sum"] / m,
            t["own sample", name, "sum"] / t["own sample", name, "count"], 100 * t["own sample", name, "off by more than 5"] / t["own sample", name, "count"],
            t["left out", name, "sum"] / max(1, t["left out", name, "count"]), t["half of the bend", name, "worst"], t["sweep by 0.25", name, "worst"], t["sweep by 0.25", name, "over 5"]))
    kinds = sorted((k[2] for k in t if k[:2] == ("by bone", "edges")), key=lambda k: -t["by bone", "edges", k, "sum"])[:9]
    print("%-36s %s" % ("mean stretch by bone", " ".join("%9s" % k for k in kinds)), "  models where less than linear")
    for name in RULES:
        less = sum(t["by model", name, p, "sum"] < t["by model", "linear", p, "sum"] for p in paths)
        print("%-36s %s   %d" % (name, " ".join("%9.4f" % (t["by bone", name, k, "sum"] / t["by bone", "edges", k, "sum"]) for k in kinds), less))
    for bone in sorted({k[1] for k in t if k[0] == "samples within their limit"}):
        row = [t["samples within their limit", bone, k] for k in range(5)]
        print("%-12s samples within their limit, 0 1 2 3 4+: %s" % (bone, " ".join("%5.1f%%" % (100 * v / sum(row)) for v in row)))
