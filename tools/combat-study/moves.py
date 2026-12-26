"""Sequences, animation events, hit boxes and attachments of models. See docs/behaviour/weapons.md and enemies.md.

python3 -P tools/combat-study/moves.py "<folder that holds hl2>" models/weapons/v_pistol.mdl [part of a sequence name ...]
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../model-study"))
from anim import Skeleton
from gamefiles import Game
from model import U, text


def events(d, q):
    """(share of the length, number or name, text) of every event of a sequence: animation.md, 4.9"""
    count, at = U("<2i", d, q["at"] + 24)
    out = []
    for p in range(q["at"] + at, q["at"] + at + 80 * count, 80):
        share, number, kind = U("<f2i", d, p)
        name = text(d, p + U("<i", d, p + 76)[0]) if kind & 0x400 else str(number)
        out.append((share, name, d[p + 12 : p + 76].split(b"\0")[0].decode("latin1")))
    return out


def middle(s, q):
    """The animation in the middle of the grid, or None"""
    return s.animations[q["animations"][len(q["animations"]) // 2]] if q["animations"] else None


def seconds(animation):
    return (animation["frames"] - 1) / animation["fps"]


def travel(animation):
    """Length of the path of an animation in units: animation.md, 4.5"""
    return sum((m[2] + m[3]) / 2 for m in animation["moves"])


def boxes(s):
    """(bone, group, low corner, high corner) of every hit box of every set: animation.md, 7"""
    d, out = s.d, []
    count, at = U("<2i", d, 172)
    for p in range(at, at + 12 * count, 12):
        _, n, first = U("<3i", d, p)
        for b in range(p + first, p + first + 68 * n, 68):
            bone, group = U("<2i", d, b)
            assert 0 <= bone < len(s.bones) and 0 <= group <= 10
            out.append((s.bones[bone]["name"], group, U("<3f", d, b + 8), U("<3f", d, b + 20)))
    return out


def attachments(s):
    count, at = U("<2i", s.d, 240)
    return [(text(s.d, p + U("<i", s.d, p)[0]), s.bones[U("<i", s.d, p + 8)[0]]["name"]) for p in range(at, at + 92 * count, 92)]


def everything(game, path):
    """(skeleton, sequence) for the model and the models it includes"""
    todo, seen = [path], set()
    while todo:
        path = todo.pop(0)
        if path.lower() in seen:
            continue
        seen.add(path.lower())
        s = Skeleton(game, path)
        yield from ((s, q) for q in s.sequences)
        todo += s.included


def main(root, path, *parts):
    game = Game(root)
    s = Skeleton(game, path)
    print(path, "bones", len(s.bones), "attachments", attachments(s))
    if not parts:
        for bone, group, low, high in boxes(s):
            print("  box %-34s group %d size %s" % (bone, group, " x ".join("%.0f" % (b - a) for a, b in zip(low, high))))
    for s, q in everything(game, path):
        a = middle(s, q)
        if a is None or parts and not any(p.lower() in (q["name"] + q["action"]).lower() for p in parts):
            continue
        notes = "; ".join("%.2f s %s %s" % (share * seconds(a), name, note) for share, name, note in events(s.d, q))
        print("%-30s %-34s %5.2f s %3g fps%s%s | %s" % (q["name"], q["action"], seconds(a), a["fps"], " loop" if q["flags"] & 1 else "",
                                                     " path %.0f" % travel(a) if a["moves"] else "", notes))


if __name__ == "__main__":
    main(*sys.argv[1:])
