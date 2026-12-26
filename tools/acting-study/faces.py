"""Faces, mouths and captions: every formula, shape and word is read, every caption is found. docs/formats/animation.md, 4.10, and
docs/behaviour/acting.md, section 6. Holds no game data.

python3 -P tools/acting-study/faces.py "<folder that contains hl2>"      about twenty seconds
python3 -P tools/acting-study/faces.py "<folder that contains hl2>" steps       only what the steps 8, 10, 13 and 14 can mean, ten seconds
python3 -P tools/acting-study/faces.py "<folder that contains hl2>" stay        only how long a caption stays after its sound, ten seconds
"""
import collections
import itertools
import math
import os
import random
import re
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "sound-study"), os.path.join(HERE, "..", "model-study"), os.path.join(HERE, "..", "map-study"), os.path.join(HERE, "..", "combat-study")]
import gamefiles  # noqa: E402
from anim import half  # noqa: E402
from check_sounds import Sounds, chunks, path  # noqa: E402
from model import U, text  # noqa: E402
from ravenholm import seconds  # noqa: E402
from scenes import acts, read_all  # noqa: E402

Counter = collections.Counter


def face(d):
    """(names of the shapes, names of the controllers, [(shape, formula)])"""
    count, at = U("<2i", d, 260)
    shapes = [text(d, p + U("<i", d, p)[0]) for p in range(at, at + 4 * count, 4)]
    count, at = U("<2i", d, 268)
    controls = [text(d, p + U("<i", d, p + 4)[0]) for p in range(at, at + 20 * count, 20)]
    count, at = U("<2i", d, 276)
    formulas = []
    for p in range(at, at + 12 * count, 12):
        shape, steps, first = U("<3i", d, p)
        formulas.append((shape, [U("<if" if U("<i", d, q)[0] == 1 else "<2i", d, q) for q in range(p + first, p + first + 8 * steps, 8)]))
    return shapes, controls, formulas


STEPS = {8: lambda x: -x, 10: lambda x: x, 13: max, 14: min}


def solve(shapes, formulas, values, steps_of=STEPS):
    """Values of the shapes for the values of the controllers"""
    out = [0.0] * len(shapes)
    for shape, steps in formulas:
        stack = []
        for kind, v in steps:
            if kind in (1, 2, 3):
                stack.append(v if kind == 1 else values[v] if kind == 2 else out[v])
            elif kind in (8, 10):
                stack.append(steps_of[kind](stack.pop()))
            else:
                b, a = stack.pop(), stack.pop()
                stack.append(a + b if kind == 4 else a - b if kind == 5 else a * b if kind == 6 else (a / b if b else 0.0) if kind == 7 else steps_of[kind](a, b))
        assert len(stack) == 1
        out[shape] = stack[0]
    return out


def meshes(d):
    count, at = U("<2i", d, 232)
    for part in range(at, at + 16 * count, 16):
        variants, first = U("<i", d, part + 4)[0], U("<i", d, part + 12)[0]
        for v in range(part + first, part + first + 148 * variants, 148):
            for m in range(U("<i", d, v + 72)[0]):
                yield v + U("<i", d, v + 76)[0] + 116 * m


def models(game):
    found, steps, largest = Counter(), Counter(), 0
    for path in sorted(game.index):
        if not path.endswith(".mdl"):
            continue
        d = game.read(path)
        if not U("<i", d, 260)[0]:
            continue
        shapes, controls, formulas = face(d)
        steps.update(kind for _, f in formulas for kind, _ in f)
        found.update({"models": 1, "formulas": len(formulas), "models with a step above 7": any(kind > 7 for _, f in formulas for kind, _ in f)})
        count, at = U("<2i", d, 292)
        if count:  # the mouth: bone, direction, number of a shape
            found.update({"mouth records": count, "of them with the shape mouth": shapes[U("<i", d, at + 16)[0]] == "mouth"})
        if "right_lid_droop" in controls:
            at = lambda **now: solve(shapes, formulas, [now.get(c, 0.0) for c in controls])
            found["a blink lets go of the raised lid"] += at(right_lid_raiser=1, blink=1)[shapes.index("upper_right_raiser")] < 0.01 < at(right_lid_raiser=1)[shapes.index("upper_right_raiser")]
        for m in meshes(d):
            vertices, (count, first) = U("<i", d, m + 8)[0], U("<2i", d, m + 16)
            for q in range(m + first, m + first + 60 * count, 60):
                shape, edges, (many, at, pair) = U("<i", d, q)[0], U("<4f", d, q + 4), U("<3i", d, q + 20)
                numbers = [U("<H", d, q + at + 16 * i)[0] for i in range(many)]
                assert shape < len(shapes) and pair < len(shapes) and len(set(numbers)) == many and max(numbers) < vertices
                found.update({"shapes of meshes": 1, "moved vertices": many, "with a pair": pair > 0, "edges 0 1 10 11": edges == (0, 1, 10, 11)})
                for i in range(0, many, 5):
                    largest = max(largest, *(abs(half(v)) for v in U("<3H", d, q + at + 16 * i + 4)))
    print(dict(found), "steps", dict(steps), "largest shift %.2f" % largest)


TWO = {
    "larger": max, "smaller": min, "first": lambda a, b: a, "second": lambda a, b: b, "sum": lambda a, b: a + b, "a - b": lambda a, b: a - b, "b - a": lambda a, b: b - a,
    "product": lambda a, b: a * b, "quotient": lambda a, b: a / b if b else 0.0, "mean": lambda a, b: (a + b) / 2, "distance": lambda a, b: abs(a - b), "root of squares": math.hypot,
    "a > b": lambda a, b: float(a > b), "a < b": lambda a, b: float(a < b), "sum cut to 0..1": lambda a, b: min(1.0, max(0.0, a + b)), "product cut to 0..1": lambda a, b: min(1.0, max(0.0, a * b)),
    "a or b": lambda a, b: a or b, "a + b - ab": lambda a, b: a + b - a * b, "nothing": lambda a, b: 0.0, "remainder": lambda a, b: math.fmod(a, b) if b else 0.0, "b if a else 0": lambda a, b: b if a else 0.0,
    "a if a < b else 0": lambda a, b: a if a < b else 0.0, "larger by size": lambda a, b: a if abs(a) >= abs(b) else b, "smaller by size": lambda a, b: a if abs(a) <= abs(b) else b}
ONE = {"minus": lambda x: -x, "same": lambda x: x, "1 - x": lambda x: 1 - x, "size": abs, "cut to 0..1": lambda x: min(1.0, max(0.0, x)), "square": lambda x: x * x, "nothing": lambda x: 0.0, "1 / x": lambda x: 1 / x if x else 0.0}
UNEVEN = "sneer_left right_upper_raiser left_upper_raiser right_mouth_drop left_mouth_drop".split()  # Alyx: formulas of both sides name the right one


class Head:
    def __init__(self, game, path):
        self.d = d = game.read(path)
        self.shapes, self.controls, self.formulas = face(d)
        count, at = U("<2i", d, 268)
        self.limits = [U("<2f", d, p + 12) for p in range(at, at + 20 * count, 20)]
        moved = {U("<i", d, q + k)[0] for m in meshes(d) for q in range(m + U("<i", d, m + 20)[0], m + U("<i", d, m + 20)[0] + 60 * U("<i", d, m + 16)[0], 60) for k in (0, 28)}
        self.moving = [i for i in moved if i and not self.shapes[i].endswith("neutral")]
        needs = [set() for _ in self.shapes]
        for shape, steps in self.formulas:
            needs[shape] = {v for kind, v in steps if kind == 2}.union(*(needs[v] for kind, v in steps if kind == 3))
        groups, rnd = sorted({tuple(sorted(needs[i])) for i in self.moving}), random.Random(9)
        some = lambda i: rnd.choice((*self.limits[i], rnd.uniform(*self.limits[i])))
        self.sets = [[some(i) for i in range(count)] for _ in range(60)]
        for _ in range(25):  # few controllers at once: otherwise they hold one another down
            for g in groups:
                share = rnd.choice((0.15, 0.3, 0.5))
                self.sets.append([some(i) if i in g and (len(g) < 4 or rnd.random() < share) else 0.0 for i in range(count)])
        self.dead = {i for i in self.moving if not needs[i]}

    def mirrored(self, values):
        out = list(values)
        for i, n in enumerate(self.controls):
            other = n.replace("right_", "@").replace("left_", "right_").replace("@", "left_")
            if other in self.controls and other != n:
                out[self.controls.index(other)] = values[i]
            elif n.endswith("_sideways"):
                out[i] = -values[i]
        return out

    def fault(self, steps_of):
        """What is wrong with the face for these meanings of the steps, or None"""
        if any(solve(self.shapes, self.formulas, [0.0] * len(self.controls), steps_of)[i] for i in self.moving):
            return "the face at rest is not at rest"
        missing = set(self.moving) - self.dead
        for values in self.sets:
            out = solve(self.shapes, self.formulas, values, steps_of)
            if any(not -1e-6 <= out[i] <= 1 + 1e-6 for i in self.moving):
                return "a shape leaves 0..1"
            missing = {i for i in missing if out[i] < 0.02}
        if missing:
            return "a shape is never seen"
        for values in self.sets[:60]:
            values = [0.0 if n in UNEVEN else v for n, v in zip(self.controls, values)]
            one, two = (solve(self.shapes, self.formulas, v, steps_of) for v in (values, self.mirrored(values)))
            for i in self.moving:
                n = self.shapes[i]
                other = n[:-1] + {"R": "L", "L": "R"}.get(n[-1], "?")
                if other in self.shapes and abs(one[i] - two[self.shapes.index(other)]) > 1e-6:
                    return "left is not the mirror of right"


def steps(game):
    effects = Counter()
    for path in ("models/alyx.mdl", "models/vortigaunt.mdl", "models/vortigaunt_slave.mdl"):
        for _, f in face(game.read(path))[2]:
            kinds = Counter(kind for kind, _ in f)
            odd = tuple(sorted((k, n) for k, n in kinds.items() if k > 7))
            if odd:
                effects["+".join("%d x e%d" % (n, k) for k, n in odd), 1 - sum(kinds[k] for k in (1, 2, 3)) + sum(kinds[k] for k in (4, 5, 6, 7))] += 1
    print("height of the stack after a formula is 1, so for the effects e of the steps:", dict(effects))
    readable = Head(game, "models/barney.mdl")
    print("a readable head, the same demands:", readable.fault(STEPS) or "no fault", "; limits of jaw_drop", readable.limits[readable.controls.index("jaw_drop")])
    heads = [Head(game, "models/%s.mdl" % n) for n in ("vortigaunt", "alyx")]
    grid = [i / 8 for i in range(9)]
    same13 = [n for n, f in TWO.items() if all(abs(f(0.0, y) - y) < 1e-9 for y in grid)]  # AU17: the readable heads have it without the step
    same14 = [n for n, f in TWO.items() if all(abs(f(x, 1.0) - x) < 1e-9 for x in grid)]  # AU31
    print("agree with the readable heads: 13 may be %s; 14 may be %s" % (same13, same14))
    faults, left = Counter(), []
    for a, b, e in itertools.product(same13, same14, ONE):
        meaning = {8: ONE[e], 10: STEPS[10], 13: TWO[a], 14: TWO[b]}
        fault = next(filter(None, (h.fault(meaning) for h in heads)), None)
        faults[fault] += 1
        if not fault:
            left.append((a, b, e))
    print("of %d threes: %s; left (13, 14, 8): %s" % (sum(faults.values()), dict(faults), left))
    rows = [("13, 14, 8 = %s, %s, %s" % t, {**STEPS, 13: TWO[t[0]], 14: TWO[t[1]], 8: ONE[t[2]]}) for t in left] + [("10 = " + n, {**STEPS, 10: ONE[n]}) for n in ("1 - x", "square")]
    for name, meaning in rows:  # which shapes hang on what is still open
        differ = Counter()
        for title, h in zip(("vortigaunt", "alyx"), heads):
            for values in h.sets[::4]:
                one, two = solve(h.shapes, h.formulas, values), solve(h.shapes, h.formulas, values, meaning)
                differ.update(title + " " + h.shapes[i] for i in h.moving if abs(one[i] - two[i]) > 1e-6)
        print("   %s: other values than ours in %s" % (name, sorted(differ) or "no shape"))
    print("step 10, faults:", {n: next(filter(None, (h.fault({**STEPS, 10: f}) for h in heads)), None) for n, f in ONE.items()})
    for h in heads:
        at, shifts = {n: h.shapes.index(n) for n in ("AU26R", "AU26ZR")}, collections.defaultdict(dict)
        for k, m in enumerate(meshes(h.d)):
            count, first = U("<2i", h.d, m + 16)
            for q in range(m + first, m + first + 60 * count, 60):
                many, start = U("<2i", h.d, q + 20)
                for i in range(q + start, q + start + 16 * many, 16):
                    shifts[U("<i", h.d, q)[0]][k, U("<H", h.d, i)[0]] = [half(v) for v in U("<3H", h.d, i + 4)]
        near, far = shifts[at["AU26R"]], shifts[at["AU26ZR"]]
        chin = max(set(near) & set(far), key=lambda v: math.hypot(*far[v]))
        way = []
        for jaw in (0, 0.5, 1, 1.5, 2):
            out = solve(h.shapes, h.formulas, [jaw if n == "jaw_drop" else 0.0 for n in h.controls])
            way.append("%.2f" % math.hypot(*(out[at["AU26R"]] * a + out[at["AU26ZR"]] * b for a, b in zip(near[chin], far[chin]))))
        print("the chin for jaw_drop 0, 0.5, 1, 1.5, 2:", way)


def captions(game, name):
    d = game.read(name)
    magic, version, blocks, size, count, start = U("<4s5I", d)
    assert (magic, version) == (b"VCCD", 1) and len(d) == start + blocks * size
    out = {}
    for i in range(count):
        number, block, at, length = U("<IiHH", d, 24 + 12 * i)
        assert block < blocks and at + length <= size
        out[number] = d[start + block * size + at : start + block * size + at + length].decode("utf-16-le").rstrip("\0")
    return out


def voices(game, scenes):
    names = [n for n in game.index if re.fullmatch(r"resource/closecaption_\w+\.dat", n)]
    every = {n: captions(game, n) for n in names}
    english, spoken = every["resource/closecaption_english.dat"], Counter()
    for s in scenes.values():
        for _, e in acts(s):
            if e["kind"] == "speak":
                spoken["with a caption" if zlib.crc32((e["caption"][1] or e["what"][0]).lower().encode()) in english else "without"] += 1
    print("caption files %d, events of speech %s" % (len(every), dict(spoken)))
    signs = re.findall(r'(?m)^"[^"]+"\s+"([^"]+)"', game.read("expressions/phonemes.txt").decode("latin1"))
    listed = {int(v, 16) if v.startswith("0x") else ord(v) for v in signs}
    found, unknown = Counter(), Counter()
    for n in game.index:
        if n.startswith("sound/") and n.endswith(".wav"):
            for title, body in chunks(game.read(n)):
                if title == b"VDAT":
                    t = body.decode("latin1")
                    sounds = re.findall(r"(?m)^\s*(\d+) (\S+) ([\d.]+) ([\d.]+)(?: [\d.]+)?\s*$", t.partition("EMPHASIS")[0])
                    found.update({"files with VDAT": 1, "with sounds of speech": bool(sounds), "sounds": len(sounds)})
                    unknown.update((n, s) for n, s, *_ in sounds if int(n) not in listed)
    print(dict(found), "not in phonemes.txt %d: %s" % (sum(unknown.values()), dict(unknown.most_common(12))))


def stay(game, scenes, tail=1.75):
    """The authors say of one spoken line how long it is seen; how many lines can be read at the pace of speech with the same rest after the sound"""
    known, sounds = Sounds(game).entries, {}
    for s in scenes.values():
        for _, e in acts(s):
            waves = known.get(e["what"][0].lower(), {}).get("wave list", []) if e["kind"] == "speak" else []
            waves = [w for w in waves if path(w) in game.index]
            if waves:
                sounds[(e["caption"][1] or e["what"][0]).lower()] = min(seconds(game, path(w)) for w in waves)
    told = re.findall(r'"([^"]+)"\s+"[^"]*<len:(\d+)>', game.read("resource/closecaption_english.txt").decode("utf-16"))
    own = {n.lower(): int(v) - sounds[n.lower()] for n, v in told if n.lower() in sounds}
    print("lines that say themselves how long they are seen %d, spoken ones and what is left after the sound:" % len(told), {n: round(v, 2) for n, v in own.items()})
    assert {round(v, 2) for v in own.values()} == {tail}
    for name in "english", "russian", "german", "french", "polish":
        lines = {n: re.sub("<[^>]*>", "", c).strip() for n, c in ((n, captions_of[zlib.crc32(n.encode())]) for captions_of in [captions(game, "resource/closecaption_%s.dat" % name)] for n in sounds if zlib.crc32(n.encode()) in captions_of)}
        pace = sorted(len(c) / sounds[n] for n, c in lines.items() if sounds[n] > 1)
        pace = pace[len(pace) // 2]
        share = [sum(sounds[n] + rest >= len(c) / pace for n, c in lines.items()) / len(lines) for rest in (0, 1, tail, 2.5)]
        print("%-8s %d lines, speech %.1f letters a second; read in time with 0, 1, %.2f and 2.5 s after the sound: %s" % (name, len(lines), pace, tail, " ".join("%.2f" % v for v in share)))
        assert share[2] > 0.9
    pauses = [b["start"] - a["end"] for s in scenes.values() for a, b in itertools.pairwise(sorted((e for _, e in acts(s) if e["kind"] == "speak"), key=lambda e: e["start"]))]
    print("from the end of a line to the next one, middle: %.2f s" % sorted(pauses)[len(pauses) // 2])
    for rest in 0, tail:
        at_once = []
        for s in scenes.values():
            spoken = [(e["start"], e["end"]) for _, e in acts(s) if e["kind"] == "speak"]
            at_once += [sum(x <= a + 1e-6 < y + rest for x, y in spoken) for a, _ in spoken]
        at_once.sort()
        print("lines seen at once with %.2f s: 19 of 20 times at most %d" % (rest, at_once[len(at_once) * 19 // 20]))


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    gamefiles.ARCHIVES = ["hl2_pak", "hl2_textures", "hl2_sound_vo_english", "hl2_sound_misc", "hl2_misc"]
    g = gamefiles.Game(sys.argv[1])
    if "stay" in sys.argv:
        stay(g, read_all(g))
        sys.exit()
    steps(g)
    if len(sys.argv) == 2:
        stay(g, read_all(g))
        models(g)
        voices(g, read_all(g))
