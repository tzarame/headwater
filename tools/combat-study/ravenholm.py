"""Enemies, traps and Father Grigori on d1_town_01 to d1_town_05: repeats the counts of docs/behaviour/way-ravenholm.md and enemies.md, 12. Holds no game data.

python3 -P tools/combat-study/ravenholm.py "<folder that holds hl2>" [enemies] [placed] [traps] [grigori] [reasons] [burns]      8 seconds, most of it for placed; burns, 8 more, only if it is named

placed: every enemy whose standing body (32 x 32 x 72, a headcrab 24 x 24 x 24) reaches into something fixed at the place in the map text, and where a script of the map puts it.
"""
import collections
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study", "physics-study", "sound-study", "acting-study")]
import check_sounds  # noqa: E402
import moves  # noqa: E402
from anim import matrices  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from waters import ITEMS, Columns  # noqa: E402
from ways import read_graph  # noqa: E402

ENEMIES = "npc_zombie npc_zombie_torso npc_fastzombie npc_poisonzombie npc_headcrab npc_headcrab_fast npc_headcrab_black npc_barnacle npc_combine_s npc_sniper".split()
TRAPS = {"env_firesource": ("fireradius", "firedamage"), "env_firesensor": ("fireradius", "heatlevel", "heattime"), "env_fire": ("firesize", "fireattack", "ignitionpoint", "health"),
         "trigger_hurt": ("targetname", "damage", "damagetype", "startdisabled"), "phys_motor": ("targetname", "speed", "spinup", "inertiafactor"), "phys_hinge": ("attach1", "hingefriction"),
         "point_angularvelocitysensor": ("threshold",), "phys_thruster": ("targetname", "force", "forcetime"), "trigger_playermovement": ()}


def enemies(game, maps):
    for name, (_, entities) in maps.items():
        kinds = {e.name: e.kind for e in entities if e.name}
        stand = collections.Counter(e.kind for e in entities if e.kind in ENEMIES and not e.flags & 2048)
        made, many = collections.Counter(), []
        for i, e in enumerate(entities):
            kind = e.keys.get("npctype") if e.kind == "npc_maker" else kinds.get(e.keys.get("templatename", "").lower()) if e.kind == "npc_template_maker" else None
            if kind in ENEMIES:
                made[kind] += 1
                if e.flags & 32 or int(e.keys.get("maxnpccount") or 1) > 2:
                    many.append("#%d %s bits %d all %s alive %s every %s s" % (i, kind, e.flags, *(e.keys.get(k) for k in ("maxnpccount", "maxlivechildren", "spawnfrequency"))))
        print(name, "stand", dict(stand), "makers", dict(made))
        for m in many:
            print("   ", m)


def reaches(columns, p, half=16, high=72, least=2):
    """how deep the box of a standing body reaches into fixed convex shapes, counted by the sides of the shapes"""
    deep = []
    for k in columns.under.get((int(p[0] // ITEMS), int(p[1] // ITEMS)), ()):
        planes, kind = columns.shapes[k][:2]
        d = min(d - a * p[0] - b * p[1] - c * (p[2] + high / 2) + (abs(a) + abs(b)) * half + abs(c) * high / 2 for a, b, c, d in planes)
        if kind != "water" and d > least:
            deep.append(round(d))
    return sorted(deep, reverse=True)


def placed(game, maps):
    for name in maps:
        columns = Columns(game, name)
        scripts = collections.defaultdict(list)
        for e in columns.entities:
            if e.kind == "scripted_sequence" and e.keys.get("m_fmoveto") == "4":
                scripts[e.keys.get("m_iszentity", "").lower()].append(e)
        laid = 0
        for i, e in enumerate(columns.entities):
            if e.kind not in ENEMIES:
                continue
            own = scripts.get(e.name, []) if e.name else []
            laid += bool(own)
            body = (12, 24) if "headcrab" in e.kind else (16, 72)
            deep = reaches(columns, e.point(), *body)
            if deep or any(reaches(columns, s.point(), *body) for s in own):
                print(name, "#%d %s %s bits %d%s" % (i, e.kind, e.name, e.flags, " template" if e.flags & 2048 else ""), "at its own place", deep, "at the place of its script", [reaches(columns, s.point(), *body) for s in own])
        print(name, "enemies that a script lays down at once:", laid)


def traps(game, maps):
    for name, (_, entities) in maps.items():
        count = collections.Counter((e.kind, e.flags) + tuple("%s %s" % (k, e.keys[k]) for k in TRAPS[e.kind] if e.keys.get(k)) for e in entities if e.kind in TRAPS)
        for k, v in sorted(count.items(), key=str):
            print(name, v, *k)
    blade = [e for e in maps["d1_town_03"][1] if e.name.startswith("propeller_02_")]
    for e in blade:      # what tears the blade off its hinge
        told = sorted((float(o[4] or 0), o[1].split("_")[-1], o[2]) for o in e.out if o[1].lower().endswith(("_hinge", "_motor", "_thruster")))
        if any(o[2].lower() == "break" for o in told):
            print("d1_town_03", e.name, *("+%g %s %s," % o for o in told))


def grigori(game, maps):
    for name, (_, entities) in maps.items():
        for i, e in enumerate(entities):
            if e.kind == "npc_monk":
                print(name, "#%d" % i, "bits %d" % e.flags, "damagefilter", e.keys.get("damagefilter"), "on death:", [o[1] + "." + o[2] for o in e.out if o[0].lower() == "ondeath"])
            if e.kind in ("ai_goal_lead", "ai_goal_assault") and e.keys.get("actor", "").lower() == "monk":
                print(name, "#%d %s %s" % (i, e.kind, e.name), {k: e.keys[k] for k in ("run", "leaddistance", "waitdistance", "retrievedistance", "rallypoint") if k in e.keys})
            if e.kind == "player_loadsaved":
                print(name, "#%d %s" % (i, e.kind), {k: e.keys[k] for k in ("duration", "holdtime", "loadtime")})


def burns(game, maps):
    """the fires of d1_town_01 burn before the player gets there: what switches their burns, and is there a way around the triggers that light them"""
    import onfoot
    entities = maps["d1_town_01"][1]
    for i, e in enumerate(entities):
        if e.kind == "trigger_hurt" and e.keys.get("damagetype") == "8":
            print("#%d %s, off at the start: %s;" % (i, e.name, e.keys.get("startdisabled")), ", ".join("%s %s %s +%s" % (b.name, o[0], o[2], o[4]) for b in entities for o in b.out if o[1].lower() == e.name))
    lights = [e for e in entities if e.kind == "trigger_once" and any(o[1].lower().endswith("flamejet_wheel_1") and o[2] == "Open" for o in e.out)]
    assert len(lights) == 2
    fires = (840, -456, -3694), (968, -1250, -3762)
    for closed in [None] + lights:
        c = onfoot.columns(game, "d1_town_01")
        if closed:
            low, high = ([a + b + k * 16 for a, b, k in zip(v, closed.point(), s)] for v, s in zip(corners(maps["d1_town_01"][0], closed), ((-1, -1, -3), (1, 1, 4))))
            c.add(low, high, [p for k in range(3) for p in (tuple(int(i == k) for i in range(3)) + (high[k],), tuple(-int(i == k) for i in range(3)) + (-low[k],))], "solid")
        found = [onfoot.walk(c, (2200, -1700, -3776), f) is not None for f in fires]
        print("the way to the two fires", "with %s as a wall" % [round(v) for v in low + high] if closed else "as it is", found)
        assert found == [not closed] * 2


def corners(m, e):
    v = check_sounds.struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:]))
    return v[:3], v[3:]


def seconds(game, path):
    """length of a WAV"""
    part = dict(reversed(list(check_sounds.chunks(game.read(path)))))
    kind, _, rate, _, block = check_sounds.struct.unpack_from("<HHIIH", part[b"fmt "])
    frames = len(part[b"data"]) // block
    return frames * (1 if kind == 1 else check_sounds.struct.unpack_from("<H", part[b"fmt "], 18)[0]) / rate


def reasons(game, maps):
    """what the files say for the numbers of enemies.md, 12.3 to 12.5, that are our own"""
    flat, squads = [], collections.Counter()
    for name, (_, entities) in maps.items():
        fast = [e for e in entities if e.kind == "npc_fastzombie"]
        squads.update((name, e.keys["squadname"]) for e in fast if e.keys.get("squadname"))
        if fast:
            nodes, links = read_graph(game.read("maps/graphs/%s.ain" % name))[2:4]
            flat += [math.dist(nodes[a]["place"][:2], nodes[b]["place"][:2]) for a, b, ways in links if any(w & 2 for w in ways)]
    far = sorted(flat)[len(flat) * 9 // 10]
    print("  fast zombies: squads of", sorted(squads.values()), "; %d links to leap over, 9 of 10 up to %.0f, that takes %s a second" % (len(flat), far, " and ".join("%.0f at gravity %d" % (math.sqrt(g * far), g) for g in (600, 700))))
    print("  600 a second reaches a chest 45 higher from", " and ".join("%.0f" % (600 / g * math.sqrt(600**2 - 2 * g * 45)) for g in (600, 700)))
    for path, names in ("zombie/fast", ("run", "melee", "br2_attack", "landleft", "landright", "leap_land")), ("zombie/poison", ("melee_01", "throwwarning", "throw")):
        for s, q in moves.everything(game, "models/%s.mdl" % path):
            a = moves.middle(s, q)
            if q["name"].lower() not in names or not a:
                continue
            hands = [i for i, b in enumerate(s.bones) if b["name"].lower().endswith("_hand")]
            notes = []
            for share, event, _ in moves.events(s.d, q):
                if "ATTACK_" in event and "SCREAM" not in event:
                    t = round(share * (a["frames"] - 1))
                    world, way, start = matrices(s.bones, s.pose(a, t)), 0, 0
                    for end, _, v0, v1, *_ in a["moves"]:
                        f = min(1, max(0, (t - start) / (end - start)))
                        way, start = way + v0 * f + (v1 - v0) * f * f / 2, end
                    notes.append("hand %.0f ahead and up to %.0f aside after a step of %.0f" % (max(world[i][0][3] for i in hands), max(abs(world[i][1][3]) for i in hands), way))
            print("  %s %s %.2f s, %.0f a second; %s" % (path, q["name"], moves.seconds(a), moves.travel(a) / moves.seconds(a), "; ".join(notes)))
            if q["name"].lower() == "throw":
                crab = next(i for i, b in enumerate(s.bones) if b["name"].endswith("HCB_hipsFront"))
                places = [[row[3] for row in matrices(s.bones, s.pose(a, t))[crab]] for t in range(35, 41)]  # it lets go at picture 39
                print("     the headcrab in its hand, units a second:", " ".join("%.0f" % (math.dist(p, r) * a["fps"]) for p, r in zip(places, places[1:])), "; height at the end %.0f" % places[-2][2])
    print("  500 a second, let go 20 above the chest, reaches", " and ".join("%.0f" % (500 / g * math.sqrt(500**2 + 2 * g * 20)) for g in (600, 700)))
    table = check_sounds.Sounds(game)
    for name in "NPC_FastZombie.AlertFar NPC_FastZombie.Frenzy NPC_FastZombie.Scream Zombie.Pain General.BurningFlesh".split():
        print("  %-28s %s" % (name, " ".join("%.2f" % seconds(game, check_sounds.path(w)) for w in table.entries[name.lower()]["wave list"])))
    print(" ", re.findall(r"(?m)^(HEV_DMG3|HEV_HEAL5)\b.*?\{Len ([\d.]+)", game.read("scripts/sentences.txt").decode("latin1")))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    box = type("", (), {"under": {(0, 0): [0]}, "shapes": [([(0, 0, 1, 0), (1, 0, 0, 100), (-1, 0, 0, 100), (0, 1, 0, 100), (0, -1, 0, 100), (0, 0, -1, 100)], "solid")]})
    assert reaches(box, (50, 50, -10)) == [10] and reaches(box, (50, 50, 0)) == []
    g = Game(sys.argv[1])
    everywhere = load(g)
    towns = {k: v for k, v in everywhere.items() if k.startswith("d1_town")}
    for part in sys.argv[2:] or ["enemies", "placed", "traps", "grigori", "reasons"]:
        print("==", part)
        {"enemies": enemies, "placed": placed, "traps": traps, "grigori": grigori, "reasons": reasons, "burns": burns}[part](g, everywhere if part == "reasons" else towns)
