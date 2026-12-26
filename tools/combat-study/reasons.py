"""What the files say for the numbers that the project chose itself: docs/behaviour/weapons.md, enemies.md, hud.md, vehicles.md. Holds no game data.

python3 -P tools/combat-study/reasons.py "<folder that holds hl2>" [part ...]      about 20 seconds; the parts are the functions at the end
"""
import collections
import itertools
import math
import os
import random
import re
import statistics
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("sound-study", "model-study", "map-study", "physics-study", "light-study")]
import check_sounds  # noqa: E402
import moves  # noqa: E402
from anim import matrices  # noqa: E402
from check_light import blocked, lamps  # noqa: E402
from check_maps import load  # noqa: E402
from details import hit  # noqa: E402
from gamefiles import Game, clean  # noqa: E402
from gravity_gun import Weights, speed  # noqa: E402
from samples import cube, leaf_samples  # noqa: E402

Counter = collections.Counter
HEARD = """Grenade.Blip Weapon_PhysCannon.OpenClaws Weapon_PhysCannon.CloseClaws WallHealth.Start WallHealth.LoopingContinueCharge SuitRecharge.Start SuitRecharge.ChargingLoop
Player.DrownStart Player.DrownContinue Jeep.GaussCharge""".split()
FOES = ("npc_combine_s", "npc_metropolice", "npc_zombie", "npc_antlion", "npc_antlionguard", "npc_fastzombie", "npc_poisonzombie", "npc_turret_floor", "npc_strider")


def share(values, *shares):
    values = sorted(values)
    return [round(values[int(s * (len(values) - 1))], 2) for s in shares]


def every(maps, *kinds):
    return [(n, e) for n, (_, entities) in maps.items() for e in entities if e.kind.startswith(kinds)]


def movement(game, path, name):
    return next((s, q, moves.middle(s, q)) for s, q in moves.everything(game, path) if q["name"].lower() == name)


def wave(game, path):
    """(samples in a second, samples of the first channel) of a PCM sound"""
    part = dict(reversed(list(check_sounds.chunks(game.read(path)))))
    kind, channels, rate, _, _, bits = struct.unpack_from("<HHIIHH", part[b"fmt "])
    data = part[b"data"]
    if kind != 1:
        return rate, None
    return rate, struct.unpack("<%dh" % (len(data) // 2), data[: len(data) // 2 * 2])[::channels] if bits == 16 else [(v - 128) * 256 for v in data][::channels]


def sounds(game, maps):
    table = check_sounds.Sounds(game)
    for name in HEARD:
        out = []
        for w in table.entries[name.lower()]["wave list"]:
            rate, x = wave(game, check_sounds.path(w))
            if x is None:
                continue
            step = rate // 50
            loud = [math.sqrt(sum(v * v for v in x[i : i + step]) / step) for i in range(0, len(x) - step, step)]
            last = max(i for i, v in enumerate(loud) if v > max(loud) / 10)
            out.append("%.2f s, louder than a tenth of its peak until %.2f" % (len(x) / rate, (last + 1) / 50))
        print("  %-36s %s" % (name, "; ".join(out)))
    for model, name in ("smg1", "altfire"), ("smg1", "reload"), ("pistol", "reload"), ("irifle", "ir_reload"), ("357", "reload"), ("physcannon", "hold_idle"):
        s, q, a = movement(game, "models/weapons/v_%s.mdl" % model, name)
        print("  v_%s %s %s %.2f s%s" % (model, name, q["action"], moves.seconds(a), ", loop" if q["flags"] & 1 else ""))


def blasts(game, maps):
    """explosions with and without a radius"""
    found = Counter((int(e.keys.get("imagnitude") or 0), int(e.keys.get("iradiusoverride") or 0)) for _, e in every(maps, "env_explosion") if not e.flags & 1)
    print("  env_explosion that hurts, (harm, radius): times", sorted(found.items()))
    skill = dict(re.findall(r'(?m)^\s*(sk_\w+)\s+"([^"]+)"', game.read("cfg/skill.cfg").decode("latin1")))
    print("  SMG1 grenade", skill["sk_plr_dmg_smg1_grenade"], skill["sk_smg1_grenade_radius"], " grenade", skill["sk_plr_dmg_fraggrenade"], skill["sk_fraggrenade_radius"])


def shots(game, maps):
    """how far foes are seen from where grenades of the SMG1 and crossbows lie; the chest of a soldier"""
    for kind in "item_ammo_smg1_grenade", "weapon_crossbow":
        far, places = [], 0
        for name, e in every(maps, kind):
            m, entities = maps[name]
            eye = [a + b for a, b in zip(e.point(), (0, 0, 56))]
            seen = [math.dist(eye, f.point()) for f in entities if f.kind in FOES and "origin" in f.keys and math.dist(eye, f.point()) < 8000 and not blocked(m, eye, [a + b for a, b in zip(f.point(), (0, 0, 48))])]
            places += bool(seen)
            far += seen
        print("  %s: %d places with a foe in sight, %d pairs, quarters and middle of the distances %s" % (kind, places, len(far), share(far, 0.25, 0.5, 0.75)))
    for gravity in 600, 700:
        print("  gravity %d: thrown at 45 degrees as far as 1335 needs %.0f a second" % (gravity, math.sqrt(1335 * gravity)))
    print("  chest of a soldier", [[round(b - a, 1) for a, b in zip(low, high)] for _, group, low, high in moves.boxes(moves.Skeleton(game, "models/combine_soldier.mdl")) if group == 2])


def burning(game, maps):
    """the policeman who runs burning on d1_canals_01a, the barrel beside another one, the barrel that is pushed on d1_canals_01"""
    m, entities = maps["d1_canals_01a"]
    start = next(e for e in entities if e.name == "gallery_flaming_cop_maker").point()
    end = next(e for e in entities if e.keys.get("filtername") == "filter_gallery_flaming_cop")
    box = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(end.keys["model"][1:]))
    way = end.point()[1] + box[1] - 16 - start[1]
    for name in "moveonfire", "run_all":
        _, q, a = movement(game, "models/police.mdl", name)
        v = moves.travel(a) / moves.seconds(a)
        print("  policeman, %s %s: %.0f units at %.0f a second, %.1f s; health 26 lasts if he loses less than %.1f a second" % (name, q["action"], way, v, way / v - 0.2, 26 / (way / v - 0.2)))
    for name in "d1_canals_01", "d1_canals_01a":
        for i, e in enumerate(maps[name][1]):
            for o in e.out:
                if o[2].lower() == "ignoredangersounds" or o[1].lower() == "barrelpush_barrel":
                    print("  %s #%d %s" % (name, i, " ".join(o)))
    print("  trigger_hurt with fire (8), harm:", sorted(Counter(int(e.keys["damage"]) for _, e in every(maps, "trigger_hurt") if e.keys.get("damagetype") == "8").items()))


def push(game, maps):
    """how fast things would turn if the gun pushed them halfway between the middle and the end of their longest side"""
    w, times, full = Weights(game, maps), Counter(clean(e.keys["model"]) for _, e in every(maps, "prop_physics") if e.keys.get("model", "*")[0] != "*"), []
    for path, count in times.items():
        d, mass = game.read(path), w.of_model(path)
        if d and mass and mass >= 2:
            b = struct.unpack_from("<6f", d, 104)
            long, wide, _ = sorted((b[i + 3] - b[i] for i in range(3)), reverse=True)
            full += [math.degrees(speed(mass) * long / 4 / ((long**2 + wide**2) / 12))] * count
    print("  %d things, degrees a second, quarters and middle: %s; 1200 is %.2f of the middle" % (len(full), share(full, 0.25, 0.5, 0.75), 1200 / statistics.median(full)))


def bursts(game, maps):
    """env_gunfire: rows of (least burst, most, least pause, most, shots a second); how bold the maps want people; how long they look for a foe"""
    keys = "minburstsize", "maxburstsize", "minburstdelay", "maxburstdelay", "rateoffire"
    rows = Counter(tuple(float(e.keys[k]) for k in keys) for _, e in every(maps, "env_gunfire"))
    part = lambda r: (r[0] + r[1]) / 2 / r[4] / ((r[0] + r[1]) / 2 / r[4] + (r[2] + r[3]) / 2)
    for r, count in sorted(rows.items(), key=lambda x: part(x[0])):
        print("  fires %3.0f%% of the time: burst %g-%g, pause %g-%g, %g a second: %d" % (100 * part(r), *r, count))
    spread = Counter((e.keys["shootsound"], float(e.keys["spread"]), e.keys.get("bias")) for _, e in every(maps, "env_gunfire"))
    print("  sound, spread in degrees, bias:", sorted(spread.items()))
    assert spread["Weapon_AR2.NPC_Single", 5, "1"] == 14 and spread["Weapon_SMG1.NPC_Single", 5, "1"] == 12
    print("  Aggressiveness:", sorted(Counter(e.keys["aggressiveness"] for _, e in every(maps, "ai_goal_standoff")).items()))
    print("  assaulttimeout:", Counter(float(e.keys["assaulttimeout"]) for _, e in every(maps, "assault_assaultpoint") if "assaulttimeout" in e.keys).most_common(9))
    print("  numgrenades of soldiers:", Counter(e.keys.get("numgrenades") for _, e in every(maps, "npc_combine_s")).most_common(4))


def covers(game, maps):
    near = []
    for name, (_, entities) in maps.items():
        points = [e.point() for e in entities if e.keys.get("hinttype") in ("100", "101")] if any(e.kind == "npc_combine_s" for e in entities) else []
        for a in points:
            near += [min(d)] if (d := [math.dist(a, b) for b in points if math.dist(a, b) > 128 and abs(a[2] - b[2]) < 64]) else []
    print("  %d covers of maps with soldiers, to the next one farther than 128: middle, 9 of 10, 19 of 20: %s" % (len(near), share(near, 0.5, 0.9, 0.95)))


def headcrab(game, maps):
    """the leap that the authors drew for both models: speed in the air"""
    for path, name, first, last in ("models/headcrabclassic.mdl", "canal5b_sewer_jump", 0, 7), ("models/lamarr.mdl", "lockerjump01", 20, 29):
        s, q, a = movement(game, path, name)
        middle = []
        for t in range(first, last + 1):
            world = matrices(s.bones, s.pose(a, t))
            at, start = [0, 0, 0], 0
            for end, _, v0, v1, _, *way, x, y, z in a["moves"]:
                if t <= end:
                    f = (t - start) / (end - start)
                    at = [p + d * (v0 * f + (v1 - v0) * f * f / 2) for p, d in zip(at, way)]
                    break
                at, start = [x, y, z], end
            middle.append([sum(w[k][3] for w in world) / len(world) + at[k] for k in range(3)])
        print("  %s %s, units a second from picture to picture: %s" % (path, name, " ".join("%.0f" % (math.dist(p, r) * a["fps"]) for p, r in zip(middle, middle[1:]))))
    for gravity in 600, 700:
        print("  gravity %d, take-off 430: the eyes of a player, 56 higher, are reached from %.0f" % (gravity, 430 / gravity * math.sqrt(430**2 - 2 * gravity * 56)))


def pushed(game, maps):
    """where a headcrab lands that the gun throws, and how far walls are from where manhacks appear"""
    for gravity in 600, 700:
        for along in 300, 400:
            print("  headcrab, gravity %d, %d along and 150 up: from 32 to %.0f" % (gravity, along, 32 + along * 300 / gravity))
    far, places = [], 0
    for name, (m, entities) in maps.items():
        named = {e.name for e in entities if e.kind == "npc_manhack" and e.name}
        for e in entities:
            if e.kind != "npc_manhack" and e.keys.get("npctype") != "npc_manhack" and e.keys.get("templatename", "").lower() not in named or m.leaf(e.point())[1]:
                continue
            places += 1
            for k in range(16):
                x, y, z = e.point()
                end, _ = hit(m, [x, y, z], [x + 4000 * math.cos(k * math.pi / 8), y + 4000 * math.sin(k * math.pi / 8), z])
                far.append(math.dist((x, y, z), end) if end else 4000)
    print("  manhacks: %d places, to the wall, middle and 3 of 4: %s; nearer than 400: %.0f%%" % (places, share(far, 0.5, 0.75), 100 * sum(d < 400 for d in far) / len(far)))
    for path, name in ("headcrabclassic", "jumpattack_broadcast"), ("headcrabblack", "tele_attack_a"):
        s, q, a = movement(game, "models/%s.mdl" % path, name)
        off = next(at for at, event, _ in moves.events(s.d, q) if event.strip().endswith("JUMPATTACK")) * moves.seconds(a)
        print("  %s %s: %.2f s from the take-off to the end" % (path, name, moves.seconds(a) - off))


def swats(game, maps):
    """from the thing nearest to a zombie to the next one"""
    w, near = Weights(game, maps), []
    for name, (_, entities) in maps.items():
        zombies = [e.point() for e in entities if e.kind == "npc_zombie" and "origin" in e.keys]
        things = [e.point() for e in entities if e.kind == "prop_physics" and not e.flags & 8 and 5 <= w.of(name, e) <= 100] if zombies else []
        for z in zombies:
            level = sorted((t for t in things if abs(t[2] - z[2]) < 72), key=lambda t: math.dist(z, t))
            if len(level) > 1 and math.dist(z, level[0]) < 512:
                near.append(min(math.dist(level[0], t) for t in level[1:]))
    print("  %d zombies, middle %s, at 45 a second %.1f s" % (len(near), share(near, 0.5), statistics.median(near) / 45))
    blows = [(moves.seconds(movement(game, "models/zombie/classic.mdl", "attack" + k)[2]), h) for k, h in zip("abcdef", (10, 10, 10, 10, 25, 25))]
    rate = sum(h for _, h in blows) / sum(t for t, _ in blows)
    print("  its blows take %.1f a second; a thing that takes 25 may come every %.1f s to be no worse" % (rate, 25 / rate))


def hits(game, maps):
    found = re.findall(r'(?m)^\s*(sk_(?:npc_dmg|\w*(?:_dmg|melee|swipe|jump|kick|slash|claw|rake|zap|grenadedamage))\w*)\s+"?([\d.]+)', game.read("cfg/skill.cfg").decode("latin1"))
    found = {k: float(v) for k, v in found if "_plr_dmg" not in k and not k.startswith("sk_plr") and "_take_" not in k}
    print("  harm of enemies:", sorted(Counter(found.values()).items()))
    print("  30 and more:", {k: v for k, v in found.items() if v >= 30})


def heaps(game, maps):
    """things to take that lie together"""
    size, wide = [], []
    for name, (_, entities) in maps.items():
        left = [e.point() for e in entities if e.kind.startswith(("item_", "weapon_")) and "origin" in e.keys and not re.search("charger|crate|dynamic|dissolve", e.kind)]
        while left:
            heap = [left.pop()]
            for p in heap:
                heap += [q for q in left if math.dist(p, q) < 128]
                left = [q for q in left if math.dist(p, q) >= 128]
            size.append(len(heap))
            wide += [max(math.dist(p, q) for p in heap for q in heap)] if len(heap) > 1 else []
    print("  %d heaps, things in one: middle, 9 of 10 %s; as wide as: middle, 19 of 20 %s" % (len(size), share(size, 0.5, 0.9), share(wide, 0.5, 0.95)))


def dark(game, maps, limit=0.02):
    """stretches between walking points where no lamp comes and the light all around is less than a fiftieth"""
    found = []
    for name, (m, entities) in maps.items():
        points = [e.point() for e in entities if e.kind in ("info_node", "info_node_hint")] if m.version == 20 and not name.startswith("back") else []
        lights, left = [l for l in lamps(m) if l.kind not in (3, 5) and not l.weak and l.style == 0] if points else [], []
        for p in ([x, y, z + 40] for x, y, z in points):
            leaf = leaf_samples(m, p)
            if not leaf:
                continue
            at = min(zip(leaf[0], leaf[1]), key=lambda x: math.dist(x[0], p))[1]
            if sum(sum(cube(m.data, at, [s * (i == k) for i in range(3)])) for k in range(3) for s in (1, -1)) / 18 >= limit:
                continue
            if not any(v * sum(l.color) / 3 > limit and not blocked(m, p, [a - b for a, b in zip(l.place, way)]) for l in lights for way, v in [l.light(p)]):
                left.append(p)
        while left:
            part = [left.pop()]
            for p in part:
                on = [q for q in left if math.dist(p, q) < 350 and not blocked(m, p, q)]
                part += on
                left = [q for q in left if q not in on]
            found.append((round(max(math.dist(p, q) for p in part for q in part)), name))
    print("  longest dark stretches:", sorted(found, reverse=True)[:6])


def claws(game, maps):
    """where the striking hand goes on the screen of a player who stands before the zombie, in the tenth of a second before the blow; pushes of the view on maps"""
    for path, names in ("classic", ["attack" + k for k in "abcdef"]), ("fast", ["melee", "br2_attack"]), ("poison", ["melee_01"]), ("classic_torso", ["attack"]):
        for name in names:
            s, q, a = movement(game, "models/zombie/%s.mdl" % path, name)
            for at, event, _ in moves.events(s.d, q):
                if "ATTACK_" in str(event) and "SCREAM" not in event:
                    end = round(at * (a["frames"] - 1))
                    before, now = (matrices(s.bones, s.pose(a, t)) for t in (end - 3, end))
                    ways = {b["name"][-6]: [now[i][k][3] - before[i][k][3] for k in range(3)] for i, b in enumerate(s.bones) if b["name"].endswith("_Hand")}
                    hand, way = max(ways.items(), key=lambda w: math.hypot(*w[1]))
                    print("  %s %s, %s: hand %s goes %.0f to the right of the player, %.0f up" % (path, name, event, hand, way[1], way[2]))
    for top in "hl2", "episodic", "ep2":
        folder = os.path.join(os.path.dirname(game.hl2), top, "maps")
        for file in sorted(f for f in os.listdir(folder) if f.endswith(".bsp")) if os.path.isdir(folder) else []:
            with open(os.path.join(folder, file), "rb") as f:
                start, length = struct.unpack("<2i", (f.read(16)[8:] + bytes(8))[:8])
                f.seek(start)
                found = re.findall(rb'\{[^{}]*"env_viewpunch"[^{}]*\}', f.read(length))
            print("".join("  %s %s: %s\n" % (file, *(re.search(rb'"%s" "([^"]*)' % k, e)[1].decode() for k in (b"targetname", b"punchangle"))) for e in found), end="")


def rush(game, maps):
    """how near a soldier with a shotgun runs while the player reloads: all pellets have to hit, and he has to be there in time"""
    run = movement(game, "models/combine_soldier.mdl", "runaimall1")[2]
    speed = moves.travel(run) / moves.seconds(run)
    near = 15 / math.tan(math.radians(5))      # half of a player's width (acting.md, 5), and the spread of enemies.md, 14.3
    reloads = {gun: moves.seconds(movement(game, "models/weapons/v_%s.mdl" % gun, name)[2]) for gun, name in (("pistol", "reload"), ("smg1", "reload"), ("irifle", "ir_reload"))}
    soonest = min(reloads.values())
    print("  all pellets hit up to %.0f; runs %.0f a second, from 350 there in %.2f s; the player reloads in %s; in time from %.0f and nearer" % (near, speed, (350 - near) / speed, {k: round(v, 2) for k, v in reloads.items()}, near + speed * soonest))
    assert 170 < near < 173 and (350 - near) / speed < soonest


def on_player(way, cone, slices=200):
    """the share of bullets that hit a player: they lie evenly in the cone, the aim is the chest, 47 above the feet, of a box 30 wide and 70 high"""
    r, area = way * math.tan(math.radians(cone)), 0
    for i in range(slices):
        x = -15 + 30 * (i + 0.5) / slices
        if abs(x) < r:
            high = math.sqrt(r * r - x * x)
            area += (min(high, 23) + min(high, 47)) * 30 / slices
    return area / (math.pi * r * r)


def fight(game, maps):
    """what the spread of 5 degrees does to a player"""
    hits = on_player
    numbers = dict(re.findall(r'^(sk_\w+)\s+"([\d.]+)"', game.read("cfg/skill.cfg").decode("latin1"), re.M))
    bullet, pellet, vial = (float(numbers[k]) for k in ("sk_npc_dmg_ar2", "sk_npc_dmg_buckshot", "sk_healthvial"))

    burst, every, pause = 4.5, 0.13, 1.5  # the middle of 2-7 shots, of 1-2 seconds: enemies.md, 3.5
    second = lambda way: burst * bullet * hits(way, 5) / (burst * every + pause)
    for way in 300, 500, 800, 1200:
        dash = 2 * second(way) * 389 / 184  # nine covers of ten are nearer to the next one: covers
        print("  from %4d: %2.0f%% of bullets hit, two soldiers take 100 in %3.0f s, a run of 389 costs %4.1f; of 7 bullets hit %.1f" % (way, 100 * hits(way, 5), 50 / second(way), dash, 7 * hits(way, 5)))
    first = next(c / 10 for c in range(50, 200) if 7 * hits(500, c / 10) <= 1)
    print("  the longest burst, 7 bullets, from the nearest place of a soldier, 500, hits once if the cone is %.1f degrees" % first)
    for cone in 3, 5, 8:
        print("  shotgun, %d degrees: from 350 hit %.1f pellets of 7, 100 are gone in %.0f s; all hit up to %.0f" % (cone, 7 * hits(350, cone), 100 / (7 * pellet * hits(350, cone) / 1.5), 15 / math.tan(math.radians(cone))))
    assert 7.5 < first < 8.2 and 2 * second(500) * 389 / 184 < vial and 3.6 < 7 * hits(350, 5) < 4


def aim(game, maps):
    """how far the nearest foe in sight stands from ammunition; the cone in which one magazine kills one soldier from 700"""
    for gun in "smg1", "ar2":
        near = []
        for name, e in every(maps, "item_ammo_" + gun, "weapon_" + gun):
            if e.kind in ("item_ammo_%s" % gun, "item_ammo_%s_large" % gun, "weapon_" + gun) and "origin" in e.keys and name.startswith(("d1_", "d2_", "d3_")) and not name.endswith("camera"):
                m, entities = maps[name]
                eye = [a + b for a, b in zip(e.point(), (0, 0, 56))]
                seen = [math.dist(eye, f.point()) for f in entities if f.kind in FOES and "origin" in f.keys and not f.flags & 2048 and math.dist(eye, f.point()) < 6000 and not blocked(m, eye, [a + b for a, b in zip(f.point(), (0, 0, 48))])]
                near += [min(seen)] if seen else []
        print("  %s: %d places, to the nearest foe in sight %s" % (gun, len(near), share(near, 0.25, 0.5, 0.75)))
        assert 600 < share(near, 0.5)[0] < 800
    boxes = moves.boxes(moves.Skeleton(game, "models/combine_soldier.mdl"))
    s, _, a = movement(game, "models/combine_soldier.mdl", "combatidle1")
    places, front = {b["name"]: x for b, x in zip(s.bones, matrices(s.bones, s.pose(a, 0)))}, set()
    for bone, _, low, high in boxes:
        for p in ([l + (h - l) * t / 6 for l, h, t in zip(low, high, step)] for step in itertools.product(range(7), repeat=3)):
            y, z = (sum(v * w for v, w in zip(places[bone][k], p)) + places[bone][k][3] for k in (1, 2))
            front |= {(round(y) + i, round(z) + j) for i in (-1, 0, 1) for j in (-1, 0, 1)}
    middle = statistics.fmean(y for y, z in front if 45 <= z <= 52)

    def hits(way, cone):
        r = way * math.tan(math.radians(cone))
        return min(1, sum((y - middle) ** 2 + (z - 48) ** 2 <= r * r for y, z in front) / (math.pi * r * r))

    print("  a soldier from the front: %d square units" % len(front))
    found = {}
    for gun, harm, rounds in ("smg1", 4, 45), ("ar2", 8, 30), ("pistol", 5, 18):
        need = math.ceil(50 / harm)
        found[gun] = next(c / 20 for c in range(10, 200) if hits(700, c / 20) <= need / rounds)
        print("  %s: %d of %d have to hit, cone %.1f degrees" % (gun, need, rounds, found[gun]))
    print("  one bullet from 700 hits in a cone of 1 degree: %.2f; pellets of 7 from 1024 in 5 degrees: %.2f" % (hits(700, 1), 7 * hits(1024, 5)))
    assert abs(found["smg1"] - 3) < 0.2 and abs(found["pistol"] - 1.8) < 0.2 and 7 * hits(1024, 5) < 0.5


def torch(game, maps, limit=0.02):
    """the picture of the flashlight from its middle to its edge; how far from the dark places of the maps the walls are"""
    d = game.read("materials/effects/flashlight001.vtf")
    w, h = struct.unpack_from("<HH", d, 16)
    row = d[len(d) - w * h * 3 + w * (h // 2) * 3 :]
    print("  %d x %d, the middle row from the middle to the edge:" % (w, h), [max(row[3 * x : 3 * x + 3]) for x in range(w // 2, w, 4)])
    ways, places = [], 0
    for name, (m, entities) in maps.items():
        points = [e.point() for e in entities if e.kind in ("info_node", "info_node_hint")] if m.version == 20 and name.startswith(("d1_t", "d1_c", "d3_c17")) else []
        for x, y, z in points[:: max(1, len(points) // 20)]:
            p = [x, y, z + 56]
            leaf = leaf_samples(m, p)
            if not leaf:
                continue
            at = min(zip(leaf[0], leaf[1]), key=lambda s: math.dist(s[0], p))[1]
            if sum(sum(cube(m.data, at, [s * (i == k) for i in range(3)])) for k in range(3) for s in (1, -1)) / 18 >= limit:
                continue
            places += 1
            for k in range(12):
                end = hit(m, p, [p[0] + 4096 * math.cos(k * math.pi / 6), p[1] + 4096 * math.sin(k * math.pi / 6), p[2]])[0]
                ways.append(math.dist(p, end) if end else 4096)
    near = {r: round(sum(v <= r for v in ways) / len(ways), 2) for r in (256, 512, 768, 1024, 1536, 2048)}
    print("  %d dark places, share of the 12 level ways that end at a wall within:" % places, near)
    assert w == h == 128 and 0.7 < near[1024] < 0.9


def police(game, maps):
    """from where a policeman fires, how long he hides, and what the maps say about hearing and about sight through glass"""
    for gun, burst in ("pistol", 3), ("smg1", 7):
        far = next(way for way in range(50, 2000) if burst * on_player(way, 5) < 1)
        hide = sum(moves.seconds(movement(game, "models/police.mdl", name % gun)[2]) for name in ("crouch_to_lowcover%s", "crouch_reload_%s", "lowcover_to_crouch%s"))
        print("  %s: the longest burst, %d, hits once up to %d; down, reload, up: %.1f s" % (gun, burst, far, hide))
        assert abs(far - (500 if burst == 3 else 800)) < 20
    run = movement(game, "models/police.mdl", "run_all")[2]
    print("  runs %.0f a second" % (moves.travel(run) / moves.seconds(run)))
    for name, e in every(maps, "env_microphone"):
        if e.name in ("sewercop_microphone", "machinegunners_microphone", "outpost_microphone"):
            print("  %s %s hears from %s" % (name, e.name, e.keys["maxrange"]))
    for ear in 1040, 1500:
        others = []
        for _, entities in maps.values():
            men = [e for e in entities if e.kind in ("npc_combine_s", "npc_metropolice") and "origin" in e.keys and not e.flags & 2048]
            others += [sum(math.dist(a.point(), b.point()) < ear and a.keys.get("squadname", "") != b.keys.get("squadname", "!") for b in men if a is not b) for a in men]
        print("  a shot heard from %d reaches %.0f men of other squads, middle of %d" % (ear, share(others, 0.5)[0], len(others)))
    kinds = Counter()
    for m, entities in maps.values():
        d, (nodes, leaves, models, lists, brushes) = m.data, (m.lumps[i][0] for i in (5, 10, 14, 17, 18))
        for e in entities:
            if e.keys.get("model", "").startswith("*") and (e.kind == "func_breakable_surf" or e.kind == "func_breakable" and e.keys.get("material", "0") == "0"):
                todo, bits = [struct.unpack_from("<i", d, models + 48 * int(e.keys["model"][1:]) + 36)[0]], 0
                while todo:
                    node = todo.pop()
                    if node >= 0:
                        todo += struct.unpack_from("<2i", d, nodes + 32 * node + 4)
                        continue
                    first, count = struct.unpack_from("<2H", d, leaves + 32 * (-1 - node) + 24)
                    for b in struct.unpack_from("<%dH" % count, d, lists + 2 * first):
                        bits |= struct.unpack_from("<i", d, brushes + 12 * b + 8)[0]
                kinds["solid" if bits & 1 else "window"] += 1
    print("  glass: %s" % dict(kinds))
    assert kinds["window"] > 10 * kinds["solid"]


def canals(game, maps):
    """what the files say for the numbers of barnacles, headcrabs, zombies and scanners"""
    speeds = {}
    for name in "swatleftmid", "swatrightmid", "swatleftlow", "swatrightlow":
        s, q, a = movement(game, "models/zombie/classic.mdl", name)
        at = next(at for at, event, _ in moves.events(s.d, q) if event == "AE_ZOMBIE_SWATITEM")
        hand = next(i for i, b in enumerate(s.bones) if b["name"].endswith(("_L" if "left" in name else "_R") + "_Hand"))
        end = round(at * (a["frames"] - 1))
        path = [[matrices(s.bones, s.pose(a, t))[hand][k][3] for k in range(3)] for t in (end - 1, end, end + 1)]
        speeds[name] = max(math.dist(p, r) for p, r in zip(path, path[1:])) * a["fps"]
    print("  the hand of a zombie when it swats a thing: %s" % {k: round(v) for k, v in speeds.items()})
    print("  thrown at 500 a thing flies %.0f at gravity 700, %.0f at 600" % (500**2 / 700, 500**2 / 600))
    w = Weights(game, maps)
    for kind, close in ("npc_zombie", lambda a, p: math.dist(a, p) < 512 and abs(a[2] - p[2]) < 72), ("npc_barnacle", lambda a, p: math.dist(a[:2], p[:2]) < 128 and 0 < a[2] - p[2] < 520):
        found = []
        for name, (_, entities) in maps.items():
            beasts = [e.point() for e in entities if e.kind == kind and "origin" in e.keys]
            found += [w.of(name, e) for e in entities if beasts and e.kind.startswith("prop_physics") and "origin" in e.keys and not e.flags & 8 and any(close(a, e.point()) for a in beasts)]
        print("  %d things near %s: under 5 kg %d, the heaviest up to 100 %.0f, the lightest above %.0f, above 100 %d" % (len(found), kind, sum(v < 5 for v in found), max(v for v in found if v <= 100), min(v for v in found if v > 100), sum(v > 100 for v in found)))
        assert min(v for v in found if v > 100) >= 150
    hides, bite = [], "models/headcrabclassic.mdl"
    for _, entities in maps.values():
        holes = [e.point() for e in entities if e.keys.get("hinttype") == "450"]
        hides += [min(math.dist(e.point(), h) for h in holes) for e in entities if holes and e.kind == "npc_headcrab" and e.keys.get("startburrowed") == "1"]
    print("  from a buried headcrab to the nearest hole: %s" % sorted(round(d) for d in hides))
    assert not any(400 < d < 3000 for d in hides)
    print("  headcrab at rest: %s" % [round(moves.seconds(movement(game, bite, n)[2]), 2) for n in ("idleb", "idle01")])
    print("  inner circles of cameras: %s" % sorted(Counter(e.keys["innerradius"] for _, e in every(maps, "npc_combine_camera")).items()))


def antlion(game, maps):
    """how an antlion comes out of the sand, how far it strikes, how far it knows of its foes, how many a maker keeps alive"""
    path = "models/antlion.mdl"
    s, q, a = movement(game, path, "digout")
    heights = [[(w[0][3], w[2][3]) for w in matrices(s.bones, s.pose(a, t))] for t in range(a["frames"])]
    out = next(t for t, bones in enumerate(heights) if min(z for _, z in bones) >= 0)
    back = max(z for bones in heights[out:] for _, z in bones)
    print("  out of the floor after %.2f s; comes out %.0f ahead, its back is %.0f high: under the sand of a slope from %.0f degrees" % (out / a["fps"], a["moves"][-1][-3], back, math.degrees(math.atan(back / 90))))
    assert 0.55 < out / a["fps"] < 0.7
    reach = []
    for name in "attack1", "attack2", "attack3", "attack4":
        s, q, a = movement(game, path, name)
        at = next(at for at, event, _ in moves.events(s.d, q) if "MELEE_HIT" in event)
        bones = matrices(s.bones, s.pose(a, round(at * (a["frames"] - 1))))
        front = [w for b, w in zip(s.bones, bones) if re.search("Leg.3|Arm|Fang", b["name"]) and w[0][3] > 25]
        reach += [(w[1][3], w[2][3]) for w in front]
    print("  legs and jaws at the blow: %.0f to %.0f aside, up to %.0f high" % (min(y for y, _ in reach), max(y for y, _ in reach), max(z for _, z in reach)))
    for kind, key in ("npc_antlion", "eludedist"), ("npc_antlion_template_maker", "maxlivechildren"):
        print("  %s: %s" % (key, Counter(e.keys.get(key) for _, e in every(maps, kind)).most_common()))
    print("  one point in a third of a circle, 12 tries: %.3f" % (1 - (2 / 3) ** 12))


def wall(m, a, b):
    """the way from a to the first solid leaf on the way to b, or None"""
    d, (planes, nodes, leaves, models) = m.data, (m.lumps[i][0] for i in (1, 5, 10, 14))
    todo, near = [(struct.unpack_from("<i", d, models + 36)[0], a, b)], None
    while todo:
        node, p, q = todo.pop()
        while node >= 0:
            plane, front, back = struct.unpack_from("<3i", d, nodes + 32 * node)
            *n, far = struct.unpack_from("<4f", d, planes + 20 * plane)
            x, y = (sum(u * v for u, v in zip(n, w)) - far for w in (p, q))
            if (x >= 0) == (y >= 0):
                node = front if x >= 0 else back
                continue
            middle = [u + (v - u) * x / (x - y) for u, v in zip(p, q)]
            todo.append((back if x >= 0 else front, middle, q))
            node, q = front if x >= 0 else back, middle
        if struct.unpack_from("<i", d, leaves + 32 * (-1 - node))[0] & 1 and (near is None or math.dist(a, p) < near):
            near = math.dist(a, p)
    return near


def bolt(game, maps):
    """what is behind a soldier when the player shoots him with a crossbow: lines from the nodes of the graph that see him, on maps where the player has the crossbow"""
    luck, ways, men = random.Random(1), [], []
    for name, (m, entities) in maps.items():
        if name[:3] not in ("d2_", "d3_") or name in ("d2_coast_01", "d2_coast_03", "d2_coast_04", "d3_citadel_04", "d3_citadel_05", "d3_breen_01") or name.endswith("camera"):
            continue
        nodes = [e.point() for e in entities if e.kind in ("info_node", "info_node_hint")]
        for e in entities:
            if e.kind not in ("npc_combine_s", "npc_metropolice") or e.flags & 2048:
                continue
            chest = [a + b for a, b in zip(e.point(), (0, 0, 48))]
            eyes = [[a + b for a, b in zip(n, (0, 0, 60))] for n in nodes if 300 < math.dist(n, e.point()) < 3500]
            luck.shuffle(eyes)
            seen = list(itertools.islice((eye for eye in eyes[:150] if wall(m, eye, chest) is None), 12))
            here = [wall(m, chest, [c + 4000 * (c - a) / math.dist(eye, chest) for a, c in zip(eye, chest)]) or 4000 for eye in seen]
            ways += here
            men += [statistics.median(here)] if here else []
    print("  %d lines, %d men: to the wall or floor behind, quarters %s, by men %s; nearer than 400 %.2f" % (len(ways), len(men), [round(w) for w in share(ways, 0.25, 0.5, 0.75)], [round(w) for w in share(men, 0.25, 0.5, 0.75)], sum(w < 400 for w in ways) / len(ways)))
    assert share(men, 0.5)[0] < 400 < share(ways, 0.5)[0] < 500


def scrape(game, maps):
    """how fast the loudness falls to a half and comes back inside the recordings of scraping; how long a thing is in the air after a hop"""
    script = re.sub(r"//[^\n]*", "", game.read("scripts/game_sounds_physics.txt").decode("latin1"))
    names = {clean("sound/" + w.lstrip("*#@><^)}")) for body in re.findall(r'(?s)"[^"\n]*crape[^"\n]*"\s*\{(.*?)\n\}', script) for w in re.findall(r'"([^"]+loop\d*\.wav)"', body)}
    turns = dict(falls=[], rises=[])
    for name in sorted(n for n in names if game.read(n)):
        rate, samples = wave(game, name)
        if samples is None:
            continue
        hop, wide = rate // 200, rate // 50
        loud = [math.sqrt(sum(v * v for v in samples[i : i + wide]) / wide) for i in range(0, len(samples) - wide, hop)]
        top, last = sorted(loud)[int(0.8 * len(loud))], None
        for i, v in enumerate(loud):
            side = "rises" if v >= top else "falls" if v <= top / 2 else None
            if side:
                turns[side] += [5 * (i - last[1])] if last and last[0] != side else []
                last = side, i
    for side, found in turns.items():
        print("  %s, to a half or back: %d times, milliseconds, quarters %s" % (side, len(found), share(found, 0.25, 0.5, 0.75)))
    print("  a hop of 1 lasts %.3f s at gravity 700, %.3f at 600" % tuple(2 * math.sqrt(2 / g) for g in (700, 600)))
    assert 50 <= share(turns["falls"], 0.5)[0] <= 70 and 30 <= share(turns["rises"], 0.5)[0] <= 50


def places(game, maps):
    """circles that the authors drew for bugbait, how long snipers aim, the phrase and the movement of the vortigaunt at the bait, the butt of a soldier"""
    circles = [float(e.keys["radius"]) for _, e in every(maps, "point_bugbait") if not e.flags & 1]
    print("  %d circles for bugbait, middle %.0f" % (len(circles), statistics.median(circles)))
    print("  snipers: %s" % Counter((e.keys.get("paintinterval"), e.keys.get("paintintervalvariance")) for _, e in every(maps, "npc_sniper")).most_common())
    part = dict(reversed(list(check_sounds.chunks(game.read("sound/vo/coast/bugbait/vort_extract01.wav")))))
    phrase = len(part[b"data"]) / struct.unpack_from("<HHIIHH", part[b"fmt "])[3]
    start, circle = (moves.seconds(movement(game, "models/vortigaunt.mdl", n)[2]) for n in ("heal_start", "heal_cycle"))
    print("  the phrase %.2f s; %.2f and circles of %.2f: %d cover it" % (phrase, start, circle, math.ceil((phrase - start) / circle)))
    s, q, a = movement(game, "models/combine_soldier.mdl", "melee_gunhit")
    at = next(at for at, event, _ in moves.events(s.d, q) if event == "3")
    print("  the butt of a soldier: %.0f ahead after %.2f s" % (max(w[0][3] for w in matrices(s.bones, s.pose(a, round(at * (a["frames"] - 1))))), at * moves.seconds(a)))
    assert math.ceil((phrase - start) / circle) == 4 and 300 < statistics.median(circles) < 400


def chopper(game, maps):
    """how far the gun of the helicopter has to reach, how fast it fires, how long a bomb falls and where the boat can be by then"""
    for name, ring in ("d1_canals_02", "underground_path_basincopter1_"), ("d1_canals_08", "warehouse_loop_"), ("d1_canals_08", "yard_loop_"):
        m, entities = maps[name]
        points = [e.point() for e in entities if e.kind == "path_track" and e.name.lower().startswith(ring)]
        low, high = ([f(p[k] for p in points) for k in range(3)] for f in (min, max))
        height, far = statistics.median(p[2] for p in points), []
        for x in range(round(low[0]), round(high[0]) + 1, 160):
            for y in range(round(low[1]), round(high[1]) + 1, 160):
                floor = wall(m, (x, y, height), (x, y, height - 1500))
                seen = [math.dist((x, y, height - floor + 60), p) for p in points if wall(m, (x, y, height - floor + 60), p) is None] if floor and floor > 80 else []
                far += [max(seen)] if seen else []
        print("  %s %s: from %d places to the farthest point of the path in sight: middle %.0f, at most %.0f" % (name, ring, len(far), statistics.median(far), max(far)))
        assert max(far) < 3000
    rate, samples = wave(game, "sound/npc/attack_helicopter/aheli_weapon_fire_loop3.wav")
    hop = rate // 400
    loud = [math.sqrt(sum(v * v for v in samples[i : i + hop]) / hop) for i in range(0, len(samples) - hop, hop)]
    loud = [v - statistics.fmean(loud) for v in loud]
    period = max(range(8, 120), key=lambda k: sum(a * b for a, b in zip(loud, loud[k:]))) / 400
    print("  the recording of its gun: %.2f s, a shot every %.3f s, %.1f a second" % (len(samples) / rate, period, 1 / period))
    data = game.read("models/combine_helicopter.mdl")
    print("  its model reaches %.0f back and %.0f forward" % (struct.unpack_from("<f", data, 104)[0], struct.unpack_from("<f", data, 116)[0]))
    for name in "d1_canals_09", "d1_canals_10":
        m, entities = maps[name]
        heights = [wall(m, e.point(), e.point()[:2] + [e.point()[2] - 3000]) for e in entities if e.kind == "path_track"]
        print("  %s: %.0f over the bottom, a bomb falls %.2f s at gravity 700, %.2f at 600" % (name, statistics.median(h for h in heights if h), *(math.sqrt(2 * statistics.median(h for h in heights if h) / g) for g in (700, 600))))
    turn, fall = 598 / math.radians(90), 0.95  # vehicles.md, 7: the fastest boat in the tightest circle; d1_canals_13: 264-320 over the water
    print("  while a bomb falls %.2f s the boat gets %.0f aside" % (fall, turn * (1 - math.cos(598 * fall / turn))))


def strider(game, maps):
    """where the feet of a strider stand while it walks, how high it lifts them and for how long"""
    s, q, a = movement(game, "models/combine_strider.mdl", "walk_all")
    poses = [matrices(s.bones, s.pose(a, t)) for t in range(a["frames"])]
    print("  a round of %.2f s goes %.0f" % (moves.seconds(a), moves.travel(a)))
    for i, bone in enumerate(s.bones):
        if ".Foot_" in bone["name"]:
            heights = [p[i][2][3] for p in poses]
            air = sum(z > min(heights) + 8 for z in heights) / a["fps"]
            print("  %s: %.0f aside, lifted by %.0f, %.2f s in the air" % (bone["name"], statistics.fmean(p[i][1][3] for p in poses), max(heights) - min(heights), air))
            assert 0.3 < air < 0.5


def points(game, maps):
    """Points of an attack that hold for ever, and the turrets that stand on the floor: which bits they have and who switches them on"""
    held, told, bits = Counter(), Counter(), Counter()
    for name, e in every(maps, "assault_assaultpoint"):
        if e.keys.get("nevertimeout", "0") != "0":
            held["another one follows" if e.keys.get("nextassaultpoint") else "the last one", name if e.keys.get("nextassaultpoint") else ""] += 1
    for name, (_, entities) in maps.items():
        named = {kind: {e.name for e in entities if e.kind == kind and e.name} for kind in ("assault_assaultpoint", "npc_turret_floor")}
        started = {o[1].lower() for e in entities for o in e.out if o[2].lower() == "enable"}
        told.update(o[2] for e in entities for o in e.out if any(n == o[1].lower() or o[1].endswith("*") and n.startswith(o[1][:-1].lower()) for n in named["assault_assaultpoint"]))
        bits.update((e.flags, "is told Enable" if e.name in started and e.name else "is never told") for e in entities if e.kind == "npc_turret_floor")
    print("  nevertimeout:", dict(held), "; signals to any point:", dict(told))
    print("  npc_turret_floor by bits:", sorted(bits.items()))
    assert held["another one follows", "d2_prison_07"] == 8 and set(told) == {"Kill"} and bits[0, "is never told"] == 24


def raised(game, maps):
    """How far a turret in the floor has to rise until it sees over the floor: helicopter.md, 16.1"""
    sys.path.append(os.path.join(HERE, "..", "vehicle-study"))
    from check_airboat import attachments

    s = moves.Skeleton(game, "models/combine_turrets/ground_turret.mdl")
    pose = s.pose(moves.middle(s, s.sequences[0]), 0)
    eyes = dict(attachments(s, matrices(s.bones, pose)))["eyes"][2][3]
    data = game.read("models/combine_turrets/ground_turret.vvd")
    count, at = struct.unpack_from("<I", data, 16)[0], struct.unpack_from("<I", data, 56)[0]
    gun = next(i for i, b in enumerate(s.bones) if b["name"].endswith(".Gun"))
    barrel = min(struct.unpack_from("<f", data, at + 48 * i + 24)[0] for i in range(count) if data[at + 48 * i + 12] == gun)
    m, entities = maps["d3_c17_10b"]
    doors = {e.name: e for e in entities if e.kind == "func_door"}
    for e in entities:
        if e.kind == "npc_turret_ground":
            door = doors[e.keys["parentname"].lower()]
            box = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(door.keys["model"][1:]))
            shift = door.point()[2] if abs(box[5]) < 200 else 0
            top, way = box[5] + shift, box[5] - box[2] - float(door.keys["lip"])
            need = [top - e.point()[2] - z for z in (eyes, barrel)]
            print("  %s: the lift rises by %g at %s a second; its eyes are over the floor from %.1f on, the whole barrel from %.1f" % (e.name, way, door.keys["speed"], *need))
            assert way == 32 and 27 < need[0] < 28 < need[1] < way


def guns(game, maps):
    """What a dash of 389 from cover to cover costs under a mounted gun and under a turret on the floor, by their cone; a burst of the strider"""
    dash = 389 / 184
    for cone in (1, 1.5, 2, 2.5, 3):
        print("  %.1f degrees, from 1400: gunner %.0f of 100, turret %.0f" % (cone, dash * 8 * 0.6 * 5 * on_player(1400, cone), dash * 15 * 3 * on_player(1400, cone)))
    print("  the strider: bursts that kill, one second of each on the target:", {rate: 100 / 5 / rate for rate in (5, 8, 10, 15, 20)})


def dust(game, maps):
    """How much lighter than the ground the dust in the air is, and how much of the ground the ring of a thumper covers: enemies.md, 13.9"""
    import draw

    draw.game = game
    found = []
    for name, (_, entities) in maps.items():
        if any(e.kind == "prop_thumper" for e in entities):
            keys = next(e.keys for e in entities if e.kind == "light_environment")
            sun, air = (c[3] * statistics.fmean((v / 255) ** 2.2 for v in c[:3]) for c in ([float(v) for v in keys[k].split()] for k in ("_light", "_ambient")))
            slant = math.sin(math.radians(-float(keys["pitch"])))
            found.append(((sun + air) / (sun * slant + air)) ** (1 / 2.2))
            print("  %s: the sun %s over the horizon; what hangs in it is %.2f times as light on the screen as level ground" % (name, keys["pitch"].lstrip("-"), found[-1]))
    print("  all of them: %.2f" % statistics.fmean(found))
    assert len(found) == 4 and 1.35 < statistics.fmean(found) < 1.45
    w, h, points = draw.read_vtf(game.read("materials/particle/particle_smokegrenade.vtf"))
    solid = statistics.fmean(p[3] / 255 for p in points)

    def cover(count, start, first, last, t):
        """share of the ground under the ring that the puffs hide, t seconds after the blow; first and last size in R"""
        size, ring = first + (last - first) * t / 2.5, 0.25 + 0.75 * min(1, t)
        return 1 - (1 - solid * start / 255 * (1 - t / 2.5)) ** (count * size / (2 * math.pi * ring))

    for count, start in (16, 64), (16, 128), (32, 128), (16, 192):
        print("  %d puffs of %d: cover of the ring after 0.4, 1.0 and 1.7 s: %s" % (count, start, ["%.0f%%" % (100 * cover(count, start, 1 / 4, 3 / 8, t)) for t in (0.4, 1.0, 1.7)]))

    def puff(x, y):  # -1 to 1 from edge to edge of the picture
        return points[int((y + 1) / 2 * h) * w + int((x + 1) / 2 * w)][3] / 255 if max(abs(x), abs(y)) < 1 else 0

    def row(size, ring, alpha):
        """what the ring hides, seen from the side at the height of its middle, along 16 of its 32 puffs; all lengths in R"""
        turns, out = random.Random(1), []
        turn = [turns.uniform(0, 2 * math.pi) for _ in range(32)]
        for k in range(320):
            clear = 1
            for i, a in enumerate(turn):
                x = (8 + k / 20 - i) * 2 * math.pi * ring / 32 / (size / 2)
                clear *= 1 - alpha * puff(x * math.cos(a), x * math.sin(a))
            out.append(1 - clear)
        return sorted(out)

    for name, foot in ("002", 128), ("001a", 256):
        parts = [t for t, *_ in draw.faces("models/props_combine/combinethumper%s.mdl" % name, "idle/0", "")]
        hammer = {"002": (11, -16), "001a": (0, 0)}[name]
        wide = [max(abs(p[k] - hammer[k]) for t in parts for p in t if p[2] < 8) for k in (0, 1)]
        top = 1  # the height where the foot ends: over it nothing reaches out so far
        while any(min(p[2] for p in t) <= top <= max(p[2] for p in t) and min(p[1] for p in t) - hammer[1] < -0.75 * wide[1] for t in parts):
            top += 1
        print("  combinethumper%s: its foot reaches %.0f and %.0f from the hammer, R/4 is %d; the foot is %.0f high" % (name, *wide, foot / 4, top))
        assert abs(wide[0] - foot / 4) < 1
    for first, last in (1 / 4, 1 / 4), (1 / 8, 3 / 8), (1 / 4, 3 / 8), (1 / 4, 1 / 2):
        shown = []
        for t in (0, 0.4, 1.0, 1.7):
            size, ring, up, alpha = first + (last - first) * t / 2.5, 0.25 + 0.75 * min(1, t), t / 2.5 / 8, 128 / 255 * (1 - t / 2.5)
            hidden = row(size, ring, alpha)
            shown.append("%.1f s: %.0f%% on the ground, thin places %.2f of the middle, top %.0f and %.0f" % (
                t, 100 * cover(32, 128, first, last, t), hidden[32] / statistics.fmean(hidden), *(r * (up + size / 2) for r in (128, 256))))
        print("  32 puffs from %.3f R to %.3f R: %s" % (first, last, "; ".join(shown)))


def canisters(game, maps):
    """The shells with headcrabs: where they lie or come down, how many they bring, and the headcrabs that the map has put next to them: enemies.md, 5.1"""
    count = Counter()
    for name, (_, entities) in maps.items():
        crabs = [e for e in entities if e.kind.startswith("npc_headcrab")]
        for i, e in enumerate(entities):
            if e.kind != "env_headcrabcanister":
                continue
            lies = bool(e.flags & 4096)
            near = sorted(math.dist(e.point(), c.point()) for c in crabs)[:2]
            count["lies" if lies else "flies"] += 1
            count["lies, brings some and nobody asks for them"] += lies and int(e.keys["headcrabcount"]) > 0 and not any(o[2].lower() == "spawnheadcrabs" for x in entities for o in x.out if o[1].lower() == e.name)
            print("  %s #%d %s, bits %d: %s of kind %s, %s s at %s; harm %s within %s; smoke %s; headcrabs of the map at %s" % (
                name, i, "lies" if lies else "flies", e.flags, *(e.keys.get(k, "0") for k in ("headcrabcount", "headcrabtype", "flighttime", "flightspeed", "damage", "damageradius", "smokelifetime")), ["%.0f" % d for d in near]))
    print(" ", dict(count))
    for path in "models/headcrabclassic.mdl", "models/headcrab.mdl", "models/headcrabblack.mdl":
        s = moves.Skeleton(game, path)
        print("  %s: %s" % (path, {q["name"]: "%.2f s" % moves.seconds(moves.middle(s, q)) for q in s.sequences if "canister" in q["action"].lower()}))
    for name in "launch", "incoming", "explosion", "hiss":
        rate, samples = wave(game, "sound/npc/env_headcrabcanister/%s.wav" % name)
        print("  %s.wav: %.2f s" % (name, len(samples) / rate))
    assert count["flies"] == 17 and count["lies"] == 10


def leaves(game, maps):
    """How a headcrab gets out of its shell: where the movement ends, how fast and which way it goes there, and with what speed it falls clear of the shell: enemies.md, 5.1"""
    sys.path.append(os.path.join(HERE, "..", "map-study"))
    from bodies import from_triangles, turn
    from model import read_phy
    from waters import Columns

    hull = [from_triangles(p) for p in read_phy(game.read("models/props_combine/headcrabcannister01b.phy"))["pieces"]]
    sides = [[(*n, max(sum(a * b for a, b in zip(n, p)) for p in b.points)) for n in b.normals] for b in hull]
    turned = lambda rows, p: [sum(r[k] * p[k] for k in range(3)) for r in rows]
    kinds = {}
    for kind, path in ("0", "models/headcrabclassic.mdl"), ("1", "models/headcrab.mdl"), ("2", "models/headcrabblack.mdl"):
        s = moves.Skeleton(game, path)
        for q in s.sequences:
            if "FROM_CANISTER" in q["action"]:
                a = moves.middle(s, q)
                last, start = a["moves"][-1], a["moves"][-2][0] if len(a["moves"]) > 1 else 0
                pace = last[3] / ((last[0] - start) / a["fps"])
                kinds.setdefault(kind, []).append((q["action"].split("_")[-1], last[8:11], last[5:8], pace))
                print("  %s %s: ends %s from the point `headcrab`, goes %s at %.0f units/s" % (path[7:-4], q["name"], [round(v) for v in last[8:11]], [round(v, 1) for v in last[5:8]], pace))

    def clear(place, way, speed, rows, at, gravity):
        """does it fall 60 units without touching the shell, apart from the first tenth of a second"""
        for k in range(100):
            t = k / 100
            p = [place[0] + way[0] * speed * t, place[1] + way[1] * speed * t, place[2] - gravity * t * t / 2]
            if gravity * t * t / 2 > 60:
                return True
            local = [sum(rows[j][i] * (p[j] - at[j]) for j in range(3)) for i in range(3)]
            if t > 0.1 and any(all(sum(n[i] * local[i] for i in range(3)) < n[3] + 10 for n in b) for b in sides):
                return False

    need, heights = [], []
    for name, (_, entities) in maps.items():
        shells = [(i, e) for i, e in enumerate(entities) if e.kind == "env_headcrabcanister" and int(e.keys.get("headcrabcount", 0)) > 0 and not e.flags & 4096]
        c = Columns(game, name) if shells else None
        for i, e in shells:
            at, rows, told = e.point(), turn([float(v) for v in e.keys["angles"].split()]), []
            for side, end, way, _ in kinds[e.keys.get("headcrabtype", "0")]:
                place = [a + b for a, b in zip(at, turned(rows, (15.84 + end[0], end[1], end[2] - 0.76)))]
                x, y, _ = turned(rows, way)
                flat = x / math.hypot(x, y), y / math.hypot(x, y)
                least = next((v for v in range(0, 400, 10) if all(clear(place, flat, v, rows, at, g) for g in (600, 700))), None)
                lands = [place[k] + flat[k] * 100 * 0.5 for k in (0, 1)]
                floor = max((s[0] for s in c.spaces((int(lands[0] // 16), int(lands[1] // 16))) if s[0] <= place[2] + 8), default=None)
                need.append(least)
                assert not name.startswith("d1_") or least is not None and least < 100
                told.append("%s %s, clear from %s units/s, %s down" % (side.lower(), "(%.1f %.1f)" % flat, least, "no floor" if floor is None else round(place[2] - floor)))
                heights.append(None if floor is None else place[2] - floor)
            print("  %s #%d: %s" % (name, i, "; ".join(told)))
    print("  speeds that suffice:", sorted(need, key=lambda v: v if v is not None else 999))


def rocket(game, maps):
    """The only launcher without points for its rocket, d3_c17_06b #552: when it is there, what lies behind its targets, where the running citizen is by then: enemies.md, 5.2"""
    m, entities = maps["d3_c17_06b"]
    named = {e.name: e for e in entities if e.name}
    start = named["launcher_1_rocket_1"].point()
    assert [(n, i) for n, (_, es) in maps.items() for i, e in enumerate(es) if e.kind == "npc_launcher" and not e.keys.get("pathcornername")] == [("d3_c17_06b", 552)]
    eyes = named["launcher_1_barrel_1_enemyfinder"].point()
    for name in "plank_1_bullseye_1", "plank_1_bullseye_2":
        aims = sorted((e.point() for e in entities if e.name == name), key=lambda p: math.dist(p, eyes))
        print("  %s: %s from the eyes of the finder" % (name, ["%.0f" % math.dist(p, eyes) for p in aims]))
        aim = aims[0]
        way = math.dist(start, aim)
        at = lambda t: [a + (b - a) * t / way for a, b in zip(start, aim)]
        wall = next((t for t in range(10, round(way) + 3000) if m.leaf(at(t))[1]), None)
        print("  %s: %.0f away, %.2f s at 2000 and %.2f s at 800; the first wall on this line: %s" % (name, way, way / 2000, way / 800, "none" if wall is None else "%.0f behind it" % (wall - way)))
    run, stops = named["citizen_2_plankroof_goal_1"].point()[1], named["citizen_2_plankroof_goal_2"].point()[1]
    for speed in 2000, 800:
        print("  at %d the second one is there when the citizen, 210 a second, is at y %.0f; his point is at y %.0f" % (speed, run + 210 * (1 + way / speed), stops))
    assert abs(run + 210 * (1 + way / 2000) - stops) < 10


def shelter(game, maps):
    """How far a friend has to run out of the sight of a turret on the floor of d3_c17_10a: enemies.md, 15.4"""
    sys.path.append(os.path.join(HERE, "..", "vehicle-study"))
    from helicopters import Open, in_sight

    floors, entities = Open(game, "d3_c17_10a"), maps["d3_c17_10a"][1]
    nodes = [e.point() for e in entities if e.kind in ("info_node", "info_node_hint")]
    for i, e in enumerate(entities):
        if e.kind == "npc_turret_floor":
            x, y, z = e.point()
            front = float(e.keys["angles"].split()[1])
            near = [p for p in nodes if math.dist(p, (x, y, z)) < 1800 and abs(p[2] - z) < 200]
            aside = lambda p: abs((math.degrees(math.atan2(p[1] - y, p[0] - x)) - front + 180) % 360 - 180)
            seen = [p for p in near if math.dist(p, (x, y, z)) < 1400 and aside(p) <= 60 and in_sight(floors, (x, y, z + 58), (*p[:2], p[2] + 50))]
            runs = sorted(min(math.dist(p, q) for q in near if q not in seen) for p in seen)
            print("  #%d sees %d of %d nodes; from there to the nearest one it does not see: middle %.0f, at most %.0f: %.1f s for Barney at 210" % (i, len(seen), len(near), statistics.median(runs), runs[-1], runs[-1] / 210))
            assert runs[-1] < 400


PARTS = [sounds, blasts, shots, burning, push, bursts, covers, headcrab, pushed, swats, hits, heaps, dark, claws, rush, fight, police, canals, antlion, aim, torch, bolt, scrape, places, chopper, strider, points, raised, guns, dust, canisters, leaves, rocket, shelter]

if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    one = Game(sys.argv[1])
    all_maps = load(one)
    for part in PARTS:
        if len(sys.argv) == 2 or part.__name__ in sys.argv[2:]:
            print("==", part.__name__)
            part(one, all_maps)
