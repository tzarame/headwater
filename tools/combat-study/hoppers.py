"""The hopping mine, combine_mine: whom the maps lay it for, where a lamp fits on it, the beat of its warning, and the colours of lamps that tell a state.
Repeats the numbers of docs/behaviour/enemies.md, section 19. Holds no game data.

python3 -P tools/combat-study/hoppers.py "<folder that holds hl2>"      3 seconds
"""
import collections
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study")]
import draw  # noqa: E402
from check_maps import Game, load  # noqa: E402
from reasons import wave  # noqa: E402

Counter = collections.Counter
MODEL, SKIN = "models/props_combine/combine_mine01.mdl", "materials/models/combine_mine/combine_mine03.vtf"


def laid(maps):
    """asleep and awake: goods within 150 units, height over the floor of the world, angles"""
    lies = {True: [], False: []}
    for name, (m, entities) in maps.items():
        goods = [e.point() for e in entities if e.kind.startswith(("item_", "weapon_")) and "origin" in e.keys]
        for i, e in enumerate(entities):
            if e.kind != "combine_mine":
                continue
            asleep, (x, y, z) = e.keys.get("startdisarmed") == "1", e.point()
            floor = z
            while z - floor < 160 and not m.leaf((x, y, floor))[1]:
                floor -= 0.5
            lies[asleep].append((any(math.dist(g, (x, y, z)) <= 150 for g in goods), z - floor, name, e.keys.get("locksilently"), e.keys.get("angles", "0 0 0").split()))
    for asleep, found in lies.items():
        print("%d %s: goods within 150 at %d; locksilently %s; over the floor of the world %s" % (
            len(found), "asleep" if asleep else "awake", sum(f[0] for f in found), dict(Counter(f[3] for f in found)), sorted(round(f[1]) for f in found)))
    assert [len(lies[a]) for a in (True, False)] == [12, 37] and all(f[4][0] == f[4][2] == "0" for f in lies[True] + lies[False])


def told(maps):
    """signals from and to mines, and who asks whether a mine is there"""
    for name, (_, entities) in maps.items():
        mines = {e.name for e in entities if e.kind == "combine_mine" and e.name}
        filters = {e.name for e in entities if e.keys.get("filterclass") == "combine_mine"}
        seen = Counter("%s -> %s.%s" % (o[0], o[1], o[2]) for e in entities if e.kind == "combine_mine" for o in e.out)
        seen.update("%s.%s -> %s.%s" % (e.name or e.kind, o[0], o[1], o[2]) for e in entities for o in e.out if o[1].lower() in mines)
        seen.update("%s that feels only mines: %s -> %s.%s" % (e.kind, o[0], o[1], o[2]) for e in entities if e.keys.get("filtername", "").lower() in filters - {""} for o in e.out)
        for what, times in seen.items():
            print("  %s: %d x %s" % (name, times, what))


def lamp(game):
    """the flat green circle on top: its place, its colour, and from how low one can see it over the rim"""
    draw.game = game
    w, h, points = draw.read_vtf(game.read(SKIN))
    circle, rest = set(), []
    for corners, *_ in draw.faces(MODEL, "statesblend", ""):
        s, t = (sum(p[k] for p in corners) / 3 % 1 for k in (3, 4))
        colour = points[int(t * h) % h * w + int(s * w) % w]
        green = colour[1] > 120 and colour[0] < 60
        circle.update((p[:3], colour[:3]) for p in corners) if green else rest.extend(p[:3] for p in corners)
    radius = max(math.hypot(*p[:2]) for p, _ in circle)
    height = max(p[2] for p, _ in circle)
    rim = max((p for p in rest if math.hypot(*p[:2]) < 6), key=lambda p: p[2])
    far = math.degrees(math.atan2(rim[2] - height, math.hypot(*rim[:2]) + radius))
    print("the circle: radius %.1f at %.1f over the bottom, colours %s; the rim is %.1f high at %.1f: nothing of the circle is seen from lower than %.0f degrees, eyes 64 high lose it at %.0f" % (
        radius, height, Counter(c for _, c in circle).most_common(2), rim[2], math.hypot(*rim[:2]), far, (64 - height) / math.tan(math.radians(far))))
    assert 4 < radius < 4.5 and rim[2] > height


def beat(game):
    """when the warning loop is loud: loudness of every 0.05 s"""
    rate, samples = wave(game, "sound/npc/roller/mine/combine_mine_active_loop1.wav")
    step = rate // 20
    loud = [max(map(abs, samples[i : i + step])) / 32768 for i in range(0, len(samples), step)]
    on = [i for i, v in enumerate(loud) if v > 0.2]
    starts = [i for i in on if i - 1 not in on]
    runs = [(i / 20, next(k for k in range(i, len(loud) + 1) if k not in on) / 20) for i in starts]
    print("the warning, %.2f s: loud from, to %s" % (len(samples) / rate, runs))
    assert len(runs) == 2


def colours(maps):
    """what colour the maps give to a sprite when something changes, and which sprites those are"""
    sent, lamps = Counter(), Counter()
    for _, entities in maps.values():
        sprites = {e.name: e for e in entities if e.kind == "env_sprite" and e.name}
        for name in {o[1].lower() for e in entities for o in e.out if o[2].lower() == "color"} & set(sprites):
            keys = sprites[name].keys
            lamps[os.path.basename(keys["model"]).split(".")[0].lower(), float(keys.get("scale", 1)) * 64] += 1
        for e in entities:
            for o in e.out:
                if o[2].lower() == "color" and o[1].lower() in sprites:
                    r, g, b = (float(v) for v in o[3].split())
                    sent["red" if r > 2 * max(g, b) else "green" if g > 2 * max(r, b) else o[3]] += 1
    print("colours sent to sprites:", dict(sent), "; the sprites, by picture and width:", lamps.most_common(8))
    assert sent["red"] + sent["green"] > 50


def seen(game):
    """how wide the bright middle of the lamp is on the screen; the picture is as bright as half its middle out to a third of its half width"""
    w, h, points = draw.read_vtf(game.read("materials/sprites/glow01.vtf"))
    row = [max(points[h // 2 * w + x][:3]) for x in range(w // 2, w)]
    bright = 2 * sum(v >= row[0] / 2 for v in row) / w
    for size in 16, 32, 48, 64:
        print("  a lamp %d wide, its bright middle %.0f: %s" % (size, size * bright, ", ".join("%.1f points at %d" % (size * bright * 320 / math.tan(math.radians(37.5)) / far, far) for far in (200, 500, 1000))), "on a screen of 640")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    one = Game(sys.argv[1])
    all_maps = load(one)
    laid(all_maps)
    told(all_maps)
    lamp(one)
    beat(one)
    colours(all_maps)
    seen(one)
