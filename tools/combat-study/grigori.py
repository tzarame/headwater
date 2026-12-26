"""Does Father Grigori live through the graveyard of d1_town_02a while the player only stays near him: docs/behaviour/way-ravenholm.md, 3.4. Holds no game data.

python3 -P tools/combat-study/grigori.py "<folder that holds hl2>" way                    how he comes from d1_town_02 and what the graph of d1_town_02a needs, 3.2
python3 -P tools/combat-study/grigori.py "<folder that holds hl2>" [name=number ...]      20 seconds for 200 runs
names: runs, seed, health, turn (enemies take him when he is so many times nearer than the player), head (he aims at the head of enemies nearer than this, else at the chest),
       margin (seconds: he goes back when a plain zombie would strike sooner than so long after his next bullet; -9 never), pace (how fast he goes back), spread (degrees), heal (health a second after 5 s without a wound), near (how far the player stands), more (seconds added between shots)
A flat model: walls do not stop anybody, a blow lands if he is still within 60, enemies go straight. The player does not shoot and nobody can kill him.
"""
import math
import os
import random
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", n) for n in ("acting-study", "sound-study", "map-study", "model-study")] + [HERE]
import moves  # noqa: E402
import ways  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from questions import cluster, sight  # noqa: E402

STEP = 0.1
REACH, WALK = 50, 45      # a plain zombie strikes from so far and walks so fast: enemies.md, 1.2 and 6
RULE = {"runs": 200, "seed": 1, "health": 100, "turn": 2, "head": 300, "margin": 2, "pace": 210, "spread": 2, "heal": 0, "near": 100, "more": 0}
# seconds, his place, makers of fast zombies with the second they start, group of plain zombies, how many of them live at once, health filled up and the tanks burn
COURSE = [(25, "monk_lead_a", {"graveyard_fz_1_maker": 0, "graveyard_fz_2_maker": 3}, None, 0, False),
          (25, "monk_lead_b", {"graveyard_fz_3_maker": 0, "graveyard_fz_4_maker": 0, "graveyard_fz_5_maker": 0.5}, None, 0, False),
          (20, "monk_assault_0_ap1", {}, "1", 6, False), (12, "monk_lead_2", {}, None, 0, False), (15, "monk_assault_1_ap1", {}, "2", 6, False),
          (8, "monk_assault_2_ap1", {}, None, 0, False), (47, "monk_assault_2_ap1", {}, "3", 6, True), (15, "monk_assault_3_ap1", {}, "4", 4, False),
          (28, "monk_assault_4_ap1", {}, None, 0, False)]


class Yard:
    def __init__(self, game):
        self.map = {}
        for e in load(game)["d1_town_02a"][1]:
            if e.name and "origin" in e.keys:
                self.map.setdefault(e.name.lower(), []).append((e.point()[:2], int(e.keys.get("maxnpccount", 1))))
        _, _, nodes, links, _ = ways.read_graph(game.read("maps/graphs/d1_town_02a.ain"))
        self.nodes, self.next = [n["place"][:2] for n in nodes], {}
        for a, b, how in links:
            if how[0] & 1:
                self.next.setdefault(a, []).append(b)
                self.next.setdefault(b, []).append(a)
        length = {}
        for s, q in moves.everything(game, "models/monk.mdl"):
            if moves.middle(s, q):      # his own movements come first; those that he shares with all people have the same names and other lengths
                length.setdefault(q["name"].lower(), moves.seconds(moves.middle(s, q)))
        self.shot, self.reload = length["shoot_gun"], length["reload_smg1"]
        self.leaves = next(at * self.shot for s, q in moves.everything(game, "models/monk.mdl") if q["name"].lower() == "shoot_gun" for at, event, _ in moves.events(s.d, q) if event == "50")
        skill = dict(re.findall(r'(?m)^\s*(sk_\w+)\s+"?([\d.]+)', game.read("cfg/skill.cfg").decode("latin1")))
        self.bullet, self.life, self.one, self.both = (float(skill[k]) for k in ("sk_npc_dmg_357", "sk_zombie_health", "sk_zombie_dmg_one_slash", "sk_zombie_dmg_both_slash"))


class Zombie:
    def __init__(self, place, fast, life):
        self.place, self.fast, self.life, self.free, self.blow = list(place), fast, life, 0, None


def go(place, to, far):
    d = math.dist(place, to)
    for k in 0, 1:
        place[k] += (to[k] - place[k]) * min(1, far / d) if d else 0


def once(yard, rng, health, turn, head, margin, pace, spread, heal, near, more):
    me, life, shells, now, hurt = list(yard.map[COURSE[0][1]][0][0]), health, 2, 0, -9
    stands = ready = bang = 0
    foes, low, killed = [], health, 0
    for seconds, place, makers, group, most, full in COURSE:
        place, life = yard.map[place][0][0], health if full else life
        start, spawn = now, now
        coming = sorted((now + at + 2 * n, yard.map[m][0][0]) for m, at in makers.items() for n in range(yard.map[m][0][1]))
        while now < start + seconds:
            now += STEP
            side = 2.2 * math.sin(now / 9)      # the player walks half around him
            player = me[0] + near * math.cos(side), me[1] + near * math.sin(side)
            while coming and now >= coming[0][0]:
                foes.append(Zombie(coming.pop(0)[1], True, yard.life))
            if group and now >= spawn and sum(not f.fast for f in foes) < most:
                foes.append(Zombie(rng.choice(yard.map["zombie_dest_group_" + group])[0], False, yard.life))
                spawn = now + 1
            foe = min(foes, key=lambda f: math.dist(f.place, me), default=None)
            close = math.dist(foe.place, me) if foe else math.inf
            spare = math.inf if not foe or foe.fast else (close - REACH) / WALK - max(0, ready - now) - yard.leaves      # a plain zombie strikes so many seconds after his next bullet
            if now >= stands:
                if spare < margin:
                    at = min(yard.next, key=lambda n: math.dist(yard.nodes[n], me))
                    go(me, yard.nodes[max([at] + yard.next[at], key=lambda n: min(math.dist(yard.nodes[n], f.place) for f in foes) - math.dist(yard.nodes[n], me) / 5)], pace * STEP)
                elif foe and now >= ready:
                    stands, bang = now + yard.shot, now + yard.leaves
                elif not foe or spare > margin + 1:      # a second more, or he would turn around at every step
                    go(me, place, 210 * STEP)
            if bang and now >= bang:
                bang, shells = 0, shells - 1
                ready = stands + more + (0 if shells else yard.reload)
                shells = shells or 2
                if foe:
                    off, a = math.tan(math.radians(spread)) * close * math.sqrt(rng.random()), rng.uniform(0, math.tau)
                    x, y = off * math.cos(a), off * math.sin(a) + (60 if close < head else 40)      # the middle of the head and the chest over the feet; half of the head is 6
                    foe.life -= yard.bullet * (3 if math.hypot(x, y - 60) <= 6 else abs(x) <= 9 and 0 <= y <= 54)
            for f in foes:
                if full and 4 < now - start and any(math.dist(f.place, p) < 30 for p, _ in yard.map["propanetanks_1_fire"] + yard.map["propanetanks_1_fire_a"]):
                    f.life -= 3 * STEP
                mine = math.dist(f.place, me) * turn <= math.dist(f.place, player)
                prey = me if mine else player
                if f.blow is not None:
                    if now >= f.free:
                        if mine and math.dist(f.place, me) <= 60:
                            life, hurt = life - f.blow, now
                            low = min(low, life)
                        f.free, f.blow = now + (0.24 if f.fast else 0.95), None
                elif now >= f.free and math.dist(f.place, prey) <= REACH:
                    f.free, f.blow = now + (0.23 if f.fast else 0.83), 6 if f.fast else yard.both if rng.random() < 1 / 3 else yard.one
                elif now >= f.free:
                    go(f.place, prey, (217 if f.fast else WALK) * STEP)
            killed += sum(f.life <= 0 for f in foes)
            foes = [f for f in foes if f.life > 0]
            if life <= 0:
                return now, 0, killed, len(foes)
            if now - hurt > 5:
                life = min(health, life + heal * STEP)
    return None, low, killed, len(foes)


def way(game):
    maps = load(game)
    entities = {n: maps[n][1] for n in ("d1_town_02", "d1_town_02a")}
    mark = {n: next(e.point() for e in es if e.kind == "info_landmark" and e.name == "d1_town_02_02a") for n, es in entities.items()}
    goal = next(e.point() for e in entities["d1_town_02"] if e.name == "monk_lead")
    m = maps["d1_town_02"][0]
    print("landmark", mark, "| his last goal", goal, "%.0f from it," % math.dist(goal, mark["d1_town_02"]), "seen" if cluster(m, goal) in sight(m, mark["d1_town_02"]) else "hidden")
    assert cluster(maps["d1_town_02a"][0], goal) >= 0      # no shift between the maps, so his place is inside the new one
    print("volumes for him:", [e.name for e in entities["d1_town_02"] if e.kind == "trigger_transition" and e.name == "d1_town_02_02a"])
    _, _, nodes, links, numbers = ways.read_graph(game.read("maps/graphs/d1_town_02a.ain"))
    part = list(range(len(nodes)))
    for a, b, how in links:
        if how[0] & 1 and part[a] != part[b]:
            part = [part[a] if p == part[b] else p for p in part]
    for p in sorted(set(part), key=part.count, reverse=True)[:4]:
        print("part of %d nodes:" % part.count(p), ", ".join("%s %.0f to %.0f" % (axis, min(v), max(v)) for axis, v in zip("xyz", zip(*(n["place"] for n, q in zip(nodes, part) if q == p)))))
    jumps = sorted((math.dist(nodes[a]["place"], nodes[b]["place"]), numbers[a], numbers[b], part[a], part[b]) for a, b, how in links if how[0] & 3 == 2 and part[a] != part[b] and min(part.count(part[a]), part.count(part[b])) > 20)
    places = dict(zip(numbers, (n["place"] for n in nodes)))
    for pair in {frozenset(j[3:]) for j in jumps}:
        length, a, b, *_ = next(j for j in jumps if set(j[3:]) == pair)
        print("shortest jump: nodes %d and %d, %.0f long, %.0f down;" % (a, b, length, abs(places[a][2] - places[b][2])), "to the scripts:", {e.name: round(min(math.dist(e.point(), places[k]) for k in (a, b))) for e in entities["d1_town_02a"] if e.kind == "scripted_sequence" and e.name.startswith("grigori_jump")})


def main(root, *changes):
    if changes == ("way",):
        return way(Game(root))
    rule = {**RULE, **{k: float(v) for k, v in (c.split("=") for c in changes)}}
    assert set(rule) == set(RULE), "no such name: %s" % sorted(set(rule) - set(RULE))
    runs, seed = (int(rule.pop(k)) for k in ("runs", "seed"))
    yard, rng = Yard(Game(root)), random.Random(seed)
    assert yard.life == 50 and (round(yard.shot, 2), round(yard.reload, 2), round(yard.leaves, 2)) == (1.63, 3.93, 0.73) and len(yard.next) > 150
    loaded = REACH + WALK * (yard.leaves + rule["margin"])
    print("he goes back from a plain zombie nearer than %.0f, when he begins to reload nearer than %.0f" % (loaded, loaded + WALK * yard.reload))
    ends = [once(yard, rng, **rule) for _ in range(runs)]
    dead = sorted(round(t) for t, *_ in ends if t)
    print(" ".join(changes) or "the rule of 3.4", "| lives through in %d of %d, least health in the middle run %d, kills %.0f and leaves %.1f, dies at second %s" % (
        len(ends) - len(dead), len(ends), sorted(e[1] for e in ends)[len(ends) // 2], *(sum(e[k] for e in ends if not e[0]) / max(1, len(ends) - len(dead)) for k in (2, 3)), dead[:: max(1, len(dead) // 6)]))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(*sys.argv[1:])
