"""Repeats the evidence behind the engine's own rules in docs/behaviour/sound.md, sections 2.3 and 6.2. Holds no game data.

python3 -P tools/sound-study/steps_and_distance.py <game folder> [steps] [distance]
"""
import array
import math
import os
import statistics
import struct
import sys

TOOLS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(TOOLS, "model-study"), os.path.join(TOOLS, "map-study")]
import anim  # noqa: E402
import check_maps  # noqa: E402
import check_sounds  # noqa: E402

mean, median = statistics.mean, statistics.median
FEET = "ValveBiped.Bip01_L_Foot", "ValveBiped.Bip01_R_Foot"


def cycles(game):
    """Walking and running of people straight ahead: (speed, seconds for one step, landings of each foot in the cycle)"""
    seen = set()
    for path in sorted(p for p in game.index if p.startswith("models/") and p.endswith(".mdl") and "zombie" not in p and "vortigaunt" not in p):
        if FEET[0].encode() not in game.read(path):
            continue
        s = anim.Skeleton(game, path)
        feet = [next(i for i, b in enumerate(s.bones) if b["name"] == name) for name in FEET]
        for q in s.sequences:
            action = q["action"].upper()
            if not action.startswith(("ACT_WALK", "ACT_RUN")) or "FIRE" in action or q["flags"] & 5 != 1:
                continue
            (wide, high), first, last = q["grid"], q["ends"][0], q["ends"][2]
            a = s.animations[q["animations"][(round(-first / (last - first) * (wide - 1)) if wide > 1 else 0) + wide * (high // 2)]]
            frames = a["frames"] - 1
            way = sum(math.hypot(*m[5:8]) * (m[2] + m[3]) / 2 for m in a["moves"])
            if not way or (a["name"], frames, round(way)) in seen:
                continue
            seen.add((a["name"], frames, round(way)))
            speed, ahead, places = way * a["fps"] / frames, a["moves"][0][5:8], []
            for f in range(frames):
                m = anim.matrices(s.bones, s.pose(a, f), None, False)
                places.append([(sum(m[k][i][3] * ahead[i] for i in range(3)), m[k][2][3]) for k in feet])
            landings = []
            for k in range(2):
                low = min(p[k][1] for p in places)
                # the foot is down while it is low and stands still on the ground
                down = [abs((places[(f + 1) % frames][k][0] - places[f][k][0]) * a["fps"] + speed) < 0.35 * speed and places[f][k][1] < low + 4 for f in range(frames)]
                landings.append(sum(down[f] and not down[f - 1] and not down[f - 2] for f in range(frames)))
            yield speed, frames / a["fps"] / 2, landings


def line(points):
    x, y = zip(*points)
    slope, start = statistics.linear_regression(x, y)
    return start, slope


def steps(game, sounds):
    found = list(cycles(game))
    print("cycles %d, one landing of each foot in %d" % (len(found), sum(x[2] == [1, 1] for x in found)))
    points = sorted({(round(v / 2) * 2, round(t, 3)) for v, t, _ in found})
    rules = {"always the same time": lambda p: (lambda t: lambda v: t)(mean(t for _, t in p)),
             "always the same length": lambda p: (lambda way: lambda v: way / v)(mean(v * t for v, t in p)),
             "length = a + b x speed": lambda p: (lambda a, b: lambda v: a / v + b)(*line([(v, v * t) for v, t in p]))}
    for name, rule in rules.items():  # each point is predicted from the others
        wrong = [abs(rule(points[:i] + points[i + 1 :])(v) / t - 1) for i, (v, t) in enumerate(points)]
        print("  %-24s wrong by %.0f%% (median), %.0f%% at most" % (name, 100 * median(wrong), 100 * max(wrong)))
    print("  points %d, a = %.1f units, b = %.3f s" % (len(points), *line([(v, v * t) for v, t in points])))
    for who in "citizen", "combines", "metropolice", "barney", "alyx", "eli":
        walk, run = (mean(loudness(sounds, "npc_%s.%sfootstep%s" % (who, kind, side))[0] for side in ("left", "right")) for kind in ("", "run"))
        print("  %-12s running is louder by %.1f dB" % (who, run - walk))


def number(text):
    return 1 if "VOL" in text.upper() else mean(float(x) for x in text.split(",") if x.strip())


def file_loudness(game, path, known={}):
    """The loudest eighth of a second and the whole sound, dB below full scale"""
    if path not in known:
        known[path] = None
        d = game.read(path)
        part = dict(reversed(list(check_sounds.chunks(d)))) if d[:4] == b"RIFF" else {b"fmt ": b"\0" * 16}
        kind, channels, rate, _, _, bits = struct.unpack_from("<HHIIHH", part[b"fmt "])
        if kind == 1:
            data = part[b"data"]
            values = array.array("h", data[: len(data) // 2 * 2]) if bits == 16 else [(b - 128) * 256 for b in data]
            size = rate // 32 * channels
            power = [sum(v * v for v in values[i : i + size]) / size for i in range(0, len(values), size)]
            if any(power):
                known[path] = [10 * math.log10(p / 32768**2) for p in (max(mean(power[i : i + 4]) for i in range(len(power))), mean(power))]
    return known[path]


def loudness(sounds, name):
    entry = sounds.entries[name.lower()]
    found = [x for w in entry["wave list"] for f in sounds.files(w) if (x := file_loudness(sounds.game, f))]
    return [mean(x[k] for x in found) + 20 * math.log10(number(entry.get("volume", "1"))) for k in (0, 1)] if found else None


def attenuation(level):
    table = sorted(check_sounds.ATTENUATION.items())
    for (a, x), (b, y) in zip(table, table[1:]):
        if level <= b:
            return x + (y - x) * max(0, level - a) / (b - a)
    return table[-1][1]


def background(sounds, scapes, name, volume=1, depth=0):
    """Power of the endless sounds around the player"""
    total = 0
    for kind, body in scapes.get(name.lower(), ()):
        b = check_sounds.keys(body) if isinstance(body, list) else {}
        louder = volume * number(b.get("volume", "1"))
        if kind.lower() == "playlooping" and "position" not in b:
            total += sum(10 ** (x[1] / 10) * louder**2 for f in sounds.files(b["wave"])[:1] if (x := file_loudness(sounds.game, f)))
        elif kind.lower() == "playsoundscape" and "positionoverride" not in b and depth < 4:
            total += background(sounds, scapes, b["name"], louder, depth + 1)
    return total


def distance(game, sounds):
    scapes, radii, full = check_sounds.scape_table(game), [], []
    for _, entities in check_maps.load(game).values():
        around = [10 * math.log10(p) for e in entities if e.kind == "env_soundscape" and (p := background(sounds, scapes, e.keys["soundscape"]))]
        for e in entities:
            entry = sounds.entries.get(e.keys.get("message", "").lower()) if e.kind == "ambient_generic" and not e.flags & 1 else None
            radius = float(e.keys.get("radius") or 0)
            if not entry or radius in (0, 1250) or not check_sounds.level(entry):  # 1250 is what the editor puts there
                continue
            weak = attenuation(check_sounds.level(entry))
            radii.append((check_sounds.level(entry), weak, radius))
            own, health = loudness(sounds, e.keys["message"]), float(e.keys.get("health") or 10) / 10
            if around and own and health and radius <= 10000:
                # at the radius the sound is as loud as the background
                full.append(radius * weak * 10 ** ((median(around) - own[1] - 20 * math.log10(health)) / 20))
    logs = [math.log(r) for _, _, r in radii]
    for title, x in ("1 / attenuation", [-math.log(a) for _, a, _ in radii]), ("10^(level / 20)", [level / 20 * math.log(10) for level, _, _ in radii]):
        print("radius against %s: power %.2f, correlation %.2f, sounds %d" % (title, statistics.linear_regression(x, logs)[0], statistics.correlation(x, logs), len(x)))
    print("radius x attenuation: geometric mean %.0f" % math.exp(mean(math.log(r * a) for _, a, r in radii if r <= 10000)))
    print("full volume up to this distance at attenuation 1: quarters %s, sounds %d" % ([round(q) for q in statistics.quantiles(full)], len(full)))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    game = check_sounds.gamefiles.Game(sys.argv[1])
    for part in sys.argv[2:] or ["steps", "distance"]:
        print("==", part)
        {"steps": steps, "distance": distance}[part](game, check_sounds.Sounds(game))
