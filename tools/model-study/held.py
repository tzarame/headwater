"""Where weapons point in the hands of people when bones of the same name are put together. docs/formats/animation.md, section 7.1. Holds no game data.

python3 -P tools/model-study/held.py "<folder that contains hl2>"
"""
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from anim import Skeleton, matrices, multiply  # noqa: E402
from gamefiles import Game  # noqa: E402
from model import U, text  # noqa: E402

HAND, POINT = "ValveBiped.Bip01_R_Hand", "ValveBiped.Anim_Attachment_RH"
PAIRS = {
    "models/police.mdl": {"w_pistol": "PISTOL", "w_smg1": "SMG1"},
    "models/combine_soldier.mdl": {"w_smg1": "SMG1", "w_irifle": "AR2", "w_shotgun": "SHOTGUN"},
    "models/humans/group03/male_07.mdl": {"w_smg1": "SMG1", "w_irifle": "AR2", "w_shotgun": "SHOTGUN", "w_rocket_launcher": "RPG"},
    "models/barney.mdl": {"w_irifle": "AR2", "w_smg1": "SMG1"},
    "models/monk.mdl": {"w_annabelle": "SHOTGUN"},
    "models/alyx.mdl": {"w_alyx_gun": "PISTOL"},
}


def back(m):
    """The opposite of a turn and a shift"""
    turned = [[m[j][i] for j in range(3)] for i in range(3)]
    return tuple((*r, -sum(r[k] * m[k][3] for k in range(3))) for r in turned)


def muzzle(s, posed):
    count, at = U("<2i", s.d, 240)
    points = {text(s.d, p + U("<i", s.d, p)[0]): p for p in range(at, at + 92 * count, 92)}
    p = points.get("muzzle", at)  # the first point where none has this name
    v = U("<12f", s.d, p + 12)
    return multiply(posed[U("<i", s.d, p + 8)[0]], (v[:4], v[4:8], v[8:]))


def shooting(game, path, kind):
    """Up to two (skeleton, sequence) in which this model shoots this kind of weapon"""
    out, todo = [], [path]
    while todo:
        s = Skeleton(game, todo.pop(0))
        out += [(s, q) for q in s.sequences if q["action"].startswith("ACT_RANGE_ATTACK_" + kind) and not q["flags"] & 4]
        todo += s.included
    return out[:2]


def main(root):
    game, worst, count = Game(root), 1.0, 0
    for path, weapons in PAIRS.items():
        holder = Skeleton(game, path)
        bones = {b["name"]: i for i, b in enumerate(holder.bones)}
        for name, kind in weapons.items():
            gun = Skeleton(game, "models/weapons/%s.mdl" % name)
            still = matrices(gun.bones, gun.pose(gun.animations[gun.sequences[0]["animations"][0]], 0))
            own = {b["name"]: i for i, b in enumerate(gun.bones)}
            for s, q in shooting(game, path, kind):
                pose = s.pose(s.animations[q["animations"][len(q["animations"]) // 2]], 0)
                posed = matrices(holder.bones, pose, {b["name"]: i for i, b in enumerate(s.bones)})
                ways = []
                for mine, theirs in ((own[HAND], HAND), (0, POINT)):
                    m = multiply(multiply(posed[bones[theirs]], back(still[mine])), muzzle(gun, still))
                    ways.append((m[0][0], math.dist([r[3] for r in m], [r[3] for r in posed[bones[HAND]]])))
                worst, count = min(worst, ways[0][0]), count + 1
                print("%-34s %-18s %-22s same bone %.2f, %2.0f from the hand; at %s %.2f" % (path, name, q["name"], *ways[0], POINT.split(".")[1], ways[1][0]))
    print("poses %d, the muzzle looks forward at least by %.2f" % (count, worst))
    assert count and worst > 0.9


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
