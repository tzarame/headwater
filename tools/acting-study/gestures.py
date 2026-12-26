"""How gestures lie over a pose, how a head is turned, proofs on the files. docs/formats/animation.md, 4.6-4.9. Holds no game data.

python3 -P tools/acting-study/gestures.py "<folder that contains hl2>"      about half a minute
"""
import collections
import math
import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study"))
from anim import Skeleton, matrix, multiply  # noqa: E402
from gamefiles import Game  # noqa: E402
from model import U, text  # noqa: E402

PEOPLE = ["models/%s.mdl" % n for n in ("barney", "alyx", "kleiner", "eli", "mossman", "breen", "police", "humans/group01/male_07", "humans/group01/female_01")]
STILL = ((0.0, 0.0, 0.0, 1.0), (0.0, 0.0, 0.0))
Counter = collections.Counter


def after(a, b):
    """Quaternion product a * b: b turns first, in the space that a makes."""
    (ax, ay, az, aw), (bx, by, bz, bw) = a, b
    return aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz


def between(a, b, share):
    """The even way from one turn to another, the short one"""
    c = sum(x * y for x, y in zip(a, b))
    b, c = (b, c) if c >= 0 else (tuple(-v for v in b), -c)
    if c > 0.9999:
        q = tuple(x + (y - x) * share for x, y in zip(a, b))
    else:
        angle = math.acos(c)
        q = tuple((math.sin((1 - share) * angle) * x + math.sin(share * angle) * y) / math.sin(angle) for x, y in zip(a, b))
    size = math.hypot(*q)
    return tuple(v / size for v in q)


def angle(a, b=STILL[0]):
    return 2 * math.degrees(math.acos(min(1, abs(sum(x * y for x, y in zip(a, b))))))


class Person:
    """A model with all that it includes; poses are bone name -> (turn, place)"""

    def __init__(self, game, path):
        self.parts, todo, seen = [], [path], set()
        while todo:
            path = todo.pop(0).lower()
            if path not in seen:
                seen.add(path)
                self.parts.append(Skeleton(game, path))
                todo += self.parts[-1].included
        self.bones = self.parts[0].bones
        self.table = {}
        for s in self.parts:
            for q in s.sequences:
                self.table.setdefault(q["name"].lower(), (s, q))

    def idle(self):
        s, q = next((s, q) for s in self.parts for q in s.sequences if q["action"] == "ACT_IDLE" and q["share"] > 0)
        return {**{b["name"]: (b["quat"], tuple(b["place"])) for b in self.bones}, **clip(s, q, 0)}

    def world(self, pose):
        out = []
        for b in self.bones:
            own = matrix(*pose[b["name"]])
            out.append(own if b["parent"] < 0 else multiply(out[b["parent"]], own))
        return out


def middle(s, q):
    return s.animations[q["animations"][q["grid"][0] // 2]]


def clip(s, q, cycle, animation=None):
    """The pose of a sequence at a share of its length; bones without a record are left out"""
    a = animation or middle(s, q)
    if a["flags"] & 0x20:
        return {}
    t = max(0.0, min(1.0, cycle)) * (a["frames"] - 1)
    first = min(int(t), max(0, a["frames"] - 2))
    one = s.pose(a, first)
    two = s.pose(a, first + 1) if t - first > 1e-6 else one
    rest = lambda i: STILL if a["flags"] & 4 else (s.bones[i]["quat"], s.bones[i]["place"])
    out = {}
    for i in set(one) | set(two):
        (p, v), (r, w) = one.get(i) or rest(i), two.get(i) or rest(i)
        out[s.bones[i]["name"]] = between(p, r, t - first), tuple(x + (y - x) * (t - first) for x, y in zip(v, w))
    return out


def layers(s, q):
    """(sequence, parameter, flags, start, peak, tail, end)"""
    count, first = U("<2i", s.d, q["at"] + 148)
    return [U("<hhi4f", s.d, q["at"] + first + 24 * i) for i in range(count)]


def put(s, q, pose, movement, weight, order="own * addition"):
    """Lays a movement over a pose, bone by bone"""
    for share, b in zip(q["weights"], s.bones):
        n, w = b["name"], share * weight
        if w <= 0 or n not in pose:
            continue
        turn, place = pose[n]
        if q["flags"] & 4:
            if n in movement:
                add, shift = between(STILL[0], movement[n][0], w), movement[n][1]
                pose[n] = after(turn, add) if order == "own * addition" else after(add, turn), tuple(a + w * b for a, b in zip(place, shift))
        else:
            to, there = movement.get(n) or (b["quat"], b["place"])
            pose[n] = between(turn, to, w), tuple(a + w * (b - a) for a, b in zip(place, there))


def lay(s, q, pose, cycle, weight=1.0, smooth=True, cross=True, stretched=True, order="own * addition"):
    """Section 4.7 of the description. The switches are for the comparison of rules."""
    if not q["animations"]:
        return pose
    if any(q["weights"]):
        put(s, q, pose, clip(s, q, cycle), weight, order)
    for number, _, flags, start, peak, tail, end in layers(s, q):
        if not start <= peak <= tail <= end:  # NaN in broken files
            continue
        inner, share, falls = cycle, 1.0, False
        if end > 0:
            if not start <= cycle < end:
                continue
            falls = cycle > tail
            share = (cycle - start) / (peak - start) if cycle < peak else (end - cycle) / (end - tail) if falls else 1.0
            inner = (cycle - start) / (end - start)
        if smooth and flags & 64:
            share = share * share * (3 - 2 * share)
        w = weight * share
        if cross and flags & 128 and falls:
            w = w / (1 - weight + w) if w > 0 else 0.0
        inside = s.sequences[number]
        if not stretched and inside["flags"] & 1 and end > 0 and middle(s, inside)["frames"] > 1:
            inner = (cycle - start) * (middle(s, q)["frames"] - 1) / (middle(s, inside)["frames"] - 1) % 1
        lay(s, inside, pose, inner, w, smooth, cross, stretched, order)
    return pose


def twins(people):
    """Additions whose files also hold the whole movement: which product gives it back"""
    seen, own, other = set(), [], []
    for person in people:
        for s in person.parts:
            if s.path in seen:
                continue
            seen.add(s.path)
            whole = collections.defaultdict(list)
            for a in s.animations:
                if not a["flags"] & 0x24:
                    whole[a["frames"]].append(a)
            for d in s.animations:
                if d["flags"] & 0x24 != 4 or d["frames"] < 5:
                    continue
                times = [d["frames"] * k // 4 for k in (1, 2, 3)]
                adds, best = [s.pose(d, t) for t in times], None
                if max((angle(t) for p in adds for t, _ in p.values()), default=0) < 4:
                    continue
                for a in whole[d["frames"]]:
                    start, sums = s.pose(a, 0), [0, 0, 0]
                    for t, p in zip(times, adds):
                        there = s.pose(a, t)
                        for b, (turn, _) in p.items():
                            if b in start and b in there and angle(turn) > 3:
                                sums = [sums[0] + angle(after(start[b][0], turn), there[b][0]), sums[1] + angle(after(turn, start[b][0]), there[b][0]), sums[2] + 1]
                    if sums[2]:
                        best = min(best or (999, 999), (sums[0] / sums[2], sums[1] / sums[2]), key=min)
                if best and min(best) < 0.05:  # an exact twin, by either product
                    own.append(best[0])
                    other.append(best[1])
    print("additions with a whole twin %d: own * addition is off by at most %.2f degrees, addition * own by %.2f to %.2f" % (len(own), max(own), min(other), max(other)))
    assert len(own) > 15 and max(own) < 0.05 < min(other)


def windows(people):
    seen, length, loops, flags, broken = set(), Counter(), Counter(), Counter(), 0
    for person in people:
        for s in person.parts:
            if s.path in seen:
                continue
            seen.add(s.path)
            for q in s.sequences:
                for number, _, f, start, peak, tail, end in layers(s, q):
                    inside = s.sequences[number]
                    if not start <= peak <= tail <= end or not inside["animations"]:
                        broken += 1
                        continue
                    flags[f] += 1
                    frames = middle(s, inside)["frames"]
                    if end == 0 or frames == 1:
                        continue
                    steps = middle(s, q)["frames"] - 1
                    if inside["flags"] & 1:
                        loops["loop is as long as peak to tail" if abs((tail - peak) * steps - frames + 1) < 0.05 else "other"] += 1
                    else:
                        length["frames - 1 = window" if abs((end - start) * steps - frames + 1) < 0.05 else "other"] += 1
    print("layers: flags %s, broken %d; once: %s; loops: %s" % (dict(flags), broken, dict(length), dict(loops)))


def smoothness(people, count=5):
    """A gesture was cut out of one smooth movement: the right rule gives the least shaking back"""
    rules = {"linear edges": dict(smooth=False), "no crossfade": dict(cross=False), "addition * own": dict(order=""), "loops at their own speed": dict(stretched=False)}
    worse, total = Counter(), 0
    for person in people[:6]:
        names = sorted(n for n, (s, q) in person.table.items() if len(layers(s, q)) >= 5 and "gesture" in s.path)
        for n in random.Random(4).sample(names, min(count, len(names))):
            s, q = person.table[n]
            steps, base, shake = middle(s, q)["frames"] - 1, person.idle(), {}
            for rule, how in [("ours", {}), *rules.items()]:
                frames = [lay(s, q, dict(base), f / steps, **how) for f in range(0, steps + 1)]
                shake[rule] = sum(angle(between(a[b][0], c[b][0], 0.5), m[b][0]) ** 2 for a, m, c in zip(frames, frames[1:], frames[2:]) for b in base if "Finger" not in b)
            total += 1
            for rule in rules:
                worse[rule] += shake[rule] > shake["ours"]
    print("gestures %d, more shaking than with our rule: %s" % (total, dict(worse)))


def heads(people):
    worst = 0
    for person in people:
        base = person.idle()
        s = person.parts[0]
        count, at = U("<2i", s.d, 240)
        p = next(p for p in range(at, at + 92 * count, 92) if text(s.d, p + U("<i", s.d, p)[0]) == "eyes")
        bone, m = U("<i", s.d, p + 8)[0], U("<12f", s.d, p + 12)

        def look(pose):
            e = multiply(person.world(pose)[bone], (m[:4], m[4:8], m[8:]))
            return math.degrees(math.atan2(e[1][0], e[0][0])), math.degrees(math.asin(max(-1, min(1, e[2][0]))))

        straight = look(base)
        for name, axis in (("head_rot_z", 0), ("spine_rot_z", 0), ("body_rot_z", 0), ("head_rot_y", 1)):
            t, q = person.table[name]
            for column, value in ((0, q["ends"][0]), (2, q["ends"][2])):
                pose = dict(base)
                put(t, q, pose, clip(t, q, 0, t.animations[q["animations"][column]]), 1)
                turned = look(pose)[axis] - straight[axis]
                worst = max(worst, abs(turned - (value if axis == 0 else -value)))
    print("heads, spines and bodies of %d people turn by the value of the parameter, worst difference %.1f degrees" % (len(people), worst))
    assert worst < 3


def hands(people):
    """The graph of gesture_updown has +1 at its top: that is up"""
    higher = Counter()
    for person in people:
        ids = [i for i, b in enumerate(person.parts[0].bones) if b["name"] in ("ValveBiped.Bip01_L_Hand", "ValveBiped.Bip01_R_Hand")]
        for name, (t, q) in person.table.items():
            if name.endswith("apexarms") and q["grid"] == (3, 3) and q["ends"][1] == 1 and q["ends"][3] == -1:
                height = []
                for animation in q["animations"][:9]:
                    pose = person.idle()
                    put(t, q, pose, clip(t, q, 0, t.animations[animation]), 1)
                    height.append(max(person.world(pose)[i][2][3] for i in ids))
                higher[sum(height[:3]) > sum(height[6:]) + 3] += 1
    print("gestures with the parameter gesture_height: hands higher at +1 than at -1:", dict(higher))


def main(root):
    game = Game(root)
    people = [Person(game, p) for p in PEOPLE]
    hands(people)
    twins(people)
    windows(people)
    heads(people)
    smoothness(people)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
