"""Readers of bones, sequences and animations written from docs/formats/animation.md. Any broken rule raises an error."""
import math

from model import U, text


def half(v):
    """A 16-bit float: sign, 5 bits of power, 10 bits of fraction."""
    power, part = v >> 10 & 31, v & 1023
    assert power < 31
    return (-1 if v & 0x8000 else 1) * (part * 2**-24 if power == 0 else (1 + part / 1024) * 2 ** (power - 15))


def fourth(x, y, z, negative):
    w = math.sqrt(max(0, 1 - x * x - y * y - z * z))
    return x, y, z, -w if negative else w


def turn48(d, at):
    x, y, z = U("<3H", d, at)
    return fourth(x / 32768 - 1, y / 32768 - 1, (z & 0x7FFF) / 16384 - 1, z >> 15)


def turn64(d, at):
    v = U("<Q", d, at)[0]
    return fourth(*(((v >> 21 * i & 0x1FFFFF) - 1048576) / 1048576 for i in range(3)), v >> 63)


def from_angles(a):
    """Quaternion of the turn Rz(a[2]) * Ry(a[1]) * Rx(a[0]), radians."""
    (sx, cx), (sy, cy), (sz, cz) = ((math.sin(v / 2), math.cos(v / 2)) for v in a)
    return sx * cy * cz - cx * sy * sz, cx * sy * cz + sx * cy * sz, cx * cy * sz - sx * sy * cz, cx * cy * cz + sx * sy * sz


def curve(d, at, frame):
    """Runs of (stored, covered, values): the last stored value holds until the end of the run."""
    while True:
        stored, covered = d[at], d[at + 1]
        assert 0 < stored <= covered
        if frame < covered:
            return U("<h", d, at + 2 + 2 * min(frame, stored - 1))[0]
        frame -= covered
        at += 2 + 2 * stored


def matrix(quat, place):
    """3 rows of 4 numbers"""
    x, y, z, w = quat
    return ((1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w), place[0]),
            (2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w), place[1]),
            (2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y), place[2]))


def multiply(a, b):
    """First b, then a."""
    return tuple(tuple(r[0] * b[0][j] + r[1] * b[1][j] + r[2] * b[2][j] + (r[3] if j == 3 else 0) for j in range(4)) for r in a)


def apply(m, p):
    return tuple(r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3] for r in m)


class Skeleton:
    """The part of an MDL about bones and movement, with its ANI."""

    def __init__(self, game, path):
        self.path, self.d = path, game.read(path)
        d = self.d
        count, at = U("<2i", d, 156)
        self.bones = []
        for p in range(at, at + 216 * count, 216):
            name, parent = U("<2i", d, p)
            assert -1 <= parent < len(self.bones)
            m = U("<12f", d, p + 96)
            self.bones.append(dict(name=text(d, p + name), parent=parent, place=U("<3f", d, p + 32), quat=U("<4f", d, p + 44), angles=U("<3f", d, p + 60),
                                   place_step=U("<3f", d, p + 72), angle_step=U("<3f", d, p + 84), inverse=(m[:4], m[4:8], m[8:]), control=None, rule=[]))
            kind, rule = U("<2i", d, p + 164)
            if kind == 2:
                self.bones[-1]["control"], samples, first = U("<3i", d, p + rule)
                self.bones[-1]["rule"] = [(U("<f", d, q)[0], U("<4f", d, q + 4), U("<3f", d, q + 20), U("<4f", d, q + 32))
                                          for q in range(p + rule + first, p + rule + first + 48 * samples, 48)]
        blocks, table = U("<2i", d, 352)
        self.blocks = [U("<2i", d, table + 8 * i) for i in range(blocks)]
        self.ani = game.read(path[:-3] + "ani") if blocks else None
        count, at = U("<2i", d, 180)
        self.animations = []
        for p in range(at, at + 100 * count, 100):
            back, name, fps, flags, frames, moves, moves_at = U("<2if4i", d, p)
            assert back == -p and frames > 0
            sections, length = U("<2i", d, p + 80)
            parts = [U("<2i", d, p + sections + 8 * i) for i in range(frames // length + 2)] if length else [U("<2i", d, p + 52)]
            moves = [U("<2i9f", d, p + moves_at + 44 * i) for i in range(moves)]
            self.animations.append(dict(name=text(d, p + name), at=p, fps=fps, flags=flags, frames=frames, moves=moves, parts=parts, length=length))
        count, at = U("<2i", d, 188)
        self.sequences = []
        for p in range(at, at + 212 * count, 212):
            back, name, action, flags = U("<4i", d, p)
            grid = U("<2i", d, p + 68)
            assert back == -p and grid[0] * grid[1] == U("<i", d, p + 56)[0]
            table = U("<%dh" % (grid[0] * grid[1]), d, p + U("<i", d, p + 60)[0])
            self.sequences.append(dict(name=text(d, p + name), at=p, action=text(d, p + action), share=U("<i", d, p + 20)[0], flags=flags, box=U("<6f", d, p + 32), grid=grid,
                                       animations=table, parameters=U("<2i", d, p + 76), ends=U("<4f", d, p + 84),
                                       weights=U("<%df" % len(self.bones), d, p + U("<i", d, p + 156)[0])))
        count, at = U("<2i", d, 336)
        self.included = [text(d, p + U("<i", d, p + 4)[0]) for p in range(at, at + 8 * count, 8)]

    def records(self, animation, part):
        """(data, start of the record, bone, flags) of every record of one part of an animation"""
        block, at = animation["parts"][part]
        d, at, end = (self.d, animation["at"] + at, len(self.d)) if block == 0 else (self.ani, self.blocks[block][0] + at, self.blocks[block][1])
        before = -1
        while True:
            bone, flags, step = U("<BBh", d, at)
            if bone == 255:
                return
            assert before < bone < len(self.bones) and step >= 0 and at + step < end
            yield d, at, bone, flags
            if step == 0:
                return
            before, at = bone, at + step

    def pose(self, animation, frame):
        """bone -> (quaternion, place) in its parent; bones that are not listed keep the rest pose"""
        length, out = animation["length"], {}
        for d, at, bone, flags in self.records(animation, frame // length if length else 0):
            b, t, at, delta = self.bones[bone], frame % length if length else frame, at + 4, flags & 16
            quat, place = ((0, 0, 0, 1), (0, 0, 0)) if delta else (b["quat"], b["place"])
            if flags & 2:
                quat, at = turn48(d, at), at + 6
            if flags & 32:
                quat, at = turn64(d, at), at + 8
            if flags & 1:
                place, at = [half(v) for v in U("<3H", d, at)], at + 6
            value = lambda base, step: [(0 if delta else b[base][k]) + (curve(d, at + o, t) * b[step][k] if o else 0) for k, o in enumerate(U("<3h", d, at))]
            if flags & 8:
                quat, at = from_angles(value("angles", "angle_step")), at + 6
            if flags & 4:
                place = value("place", "place_step")
            out[bone] = quat, place
        return out


def apart(a, b):
    """Angle between two turns, radians, 0 to pi"""
    return 2 * math.acos(min(1.0, abs(a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3])))


def mean(items):
    """Weighted mean of (weight, turn, place). A turn is written by two quaternions, q and -q: the one nearer to the heaviest turn counts."""
    lead, total = max(items, key=lambda i: i[0])[1], sum(i[0] for i in items)
    q, p = [0.0] * 4, [0.0] * 3
    for w, turn, place in items:
        s = w if sum(x * y for x, y in zip(turn, lead)) >= 0 else -w
        q = [a + s * b for a, b in zip(q, turn)]
        p = [a + w * b / total for a, b in zip(p, place)]
    size = math.hypot(*q)
    return tuple(v / size for v in q), tuple(p)


def helper(bone, quat):
    """Turn and place of a helper bone for a turn of its control. The rule was chosen by helpers.py."""
    items = [(1 - apart(quat, turn) * per_radian, own, place) for per_radian, turn, place, own in bone["rule"]]
    items = [i for i in items if i[0] > 0]
    left = 1 - sum(i[0] for i in items)
    return mean(items + ([(left, bone["quat"], bone["place"])] if left > 0 else []))


def matrices(bones, pose, names=None, helped=True):
    """Bone to model for every bone. The pose may come from another skeleton: then names maps a bone name to its number there."""
    out = []
    own_pose = [pose.get(i if names is None else names.get(b["name"])) or (b["quat"], b["place"]) for i, b in enumerate(bones)]
    for i, b in enumerate(bones):
        own = matrix(*(helper(b, own_pose[b["control"]][0]) if helped and b["rule"] else own_pose[i]))
        out.append(own if b["parent"] < 0 else multiply(out[b["parent"]], own))
    return out


def skin(bones, posed, vertices, weights):
    """Places of the vertices after the bones have moved."""
    move = [multiply(m, b["inverse"]) for m, b in zip(posed, bones)]
    out = []
    for v, (*w, a, b, c, count) in zip(vertices, weights):
        points = [apply(move[bone], v) for bone in (a, b, c)[:count]]
        out.append(tuple(sum(x * p[k] for x, p in zip(w, points)) for k in range(3)))
    return out


def find(game, path, sequence):
    """(skeleton that holds the sequence, sequence) searched by name or number in the model, then in the models it includes"""
    todo = [path]
    while todo:
        s = Skeleton(game, todo.pop(0))
        for i, q in enumerate(s.sequences):
            if sequence in (str(i), q["name"].lower()):
                return s, q
        todo += s.included
    raise KeyError(sequence)
