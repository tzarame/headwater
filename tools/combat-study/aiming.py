"""Where a person points the weapon in every cell of the aiming grids. See docs/formats/animation.md, 4.11. Holds no game data.

python3 -P tools/combat-study/aiming.py "<folder that holds hl2>"      under a second

A line: sequence, the aiming layer in it, then for every cell the values of aim_yaw and aim_pitch it stands for and the way of the muzzle (left +, down +).
At the end: how far both differ in calm poses, without the row "straight up", and what else has such a layer.
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", n) for n in ("model-study", "acting-study")]
from anim import Skeleton, matrices, multiply  # noqa: E402
from gamefiles import Game  # noqa: E402
from gestures import Person, clip, layers, put  # noqa: E402
from held import HAND, back, muzzle  # noqa: E402
from model import U, text  # noqa: E402

WHO = {"models/police.mdl": ("w_pistol", "w_smg1"), "models/combine_soldier.mdl": ("w_smg1", "w_irifle", "w_shotgun"), "models/humans/group03/male_07.mdl": ("w_smg1", "w_irifle", "w_shotgun", "w_rocket_launcher"),
       "models/barney.mdl": ("w_irifle",), "models/monk.mdl": ("w_annabelle",), "models/alyx.mdl": ("w_alyx_gun",)}


def names(s):
    count, at = U("<2i", s.d, 300)
    return [text(s.d, p + U("<i", s.d, p)[0]) for p in range(at, at + 20 * count, 20)]


def aims(s, q):
    """the layers of a sequence, and of its layers, that hang on aim_yaw"""
    if q["parameters"][0] >= 0 and names(s)[q["parameters"][0]] == "aim_yaw":
        return [q]
    return [x for l in layers(s, q) if l[3] <= l[4] for x in aims(s, s.sequences[l[0]])]


def way(person, gun, still, pose):
    """(left, down) of the muzzle in degrees"""
    bones = {b["name"]: i for i, b in enumerate(person.bones)}
    own = next(i for i, b in enumerate(gun.bones) if b["name"] == HAND)
    m = multiply(multiply(person.world(pose)[bones[HAND]], back(still[own])), muzzle(gun, still))
    return math.degrees(math.atan2(m[1][0], m[0][0])), math.degrees(math.atan2(-m[2][0], math.hypot(m[0][0], m[1][0])))


def base(person, s, q):
    """the pose of a sequence without its aiming layers"""
    pose = person.idle()
    put(s, q, pose, clip(s, q, 0), 1.0)
    return pose


def main(root):
    game, off = Game(root), []
    for path, guns in WHO.items():
        person = Person(game, path)
        for name in guns:
            gun = Skeleton(game, "models/weapons/%s.mdl" % name)
            still = matrices(gun.bones, gun.pose(gun.animations[gun.sequences[0]["animations"][0]], 0))
            kind = {"w_pistol": "PISTOL", "w_smg1": "SMG1", "w_irifle": "AR2", "w_shotgun": "SHOTGUN", "w_annabelle": "SHOTGUN", "w_alyx_gun": "PISTOL", "w_rocket_launcher": "RPG"}[name]
            for s, q in person.table.values():
                if q["action"] not in ("ACT_RANGE_ATTACK_" + kind, "ACT_IDLE_ANGRY_" + kind, "ACT_IDLE_ANGRY"):
                    continue
                for a in aims(s, q):
                    wide, high = a["grid"]
                    y0, p0, y1, p1 = a["ends"]
                    print(path[7:-4], name, q["name"], q["action"], "|", a["name"], a["grid"])
                    for row in range(high):
                        line = []
                        for column in range(wide):
                            pose = base(person, s, q)
                            put(s, a, pose, clip(s, a, 0, s.animations[a["animations"][column + wide * row]]), 1.0)
                            asked = y0 + (y1 - y0) * column / (wide - 1), p0 + (p1 - p0) * row / (high - 1)
                            shown = way(person, gun, still, pose)
                            line.append("(%4.0f %4.0f: %4.0f %4.0f)" % (*asked, *shown))
                            if "IDLE" in q["action"] and asked[1] > -60:
                                off.append(max(abs(a - b) for a, b in zip(asked, shown)))
                        print("     ", *line)
        with_layer = sorted({q["action"] for s, q in person.table.values() if q["action"] and not q["flags"] & 0x400 and aims(s, q)})
        print(path[7:-4], "aims in", *with_layer)
    off.sort()
    print("calm poses, cells %d: the muzzle is off by %.0f degrees in the middle case, %.0f in the worst" % (len(off), off[len(off) // 2], off[-1]))
    assert off[len(off) // 2] < 6


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
