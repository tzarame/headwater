"""Where friends of the player hide, how long they live with that rule and without it, and whether they still get to a door: docs/behaviour/enemies.md, 15.4. Holds no game data.

python3 -P tools/combat-study/cover.py "<folder that holds hl2>" [map ...] [groups] [chase]      a minute and a half for all, each part alone 5 to 40 seconds; `chase` is about soldiers, section 3.5

Places are nodes of the stored graph, foes stand at the places where the map puts soldiers and policemen or sends them. Two foes fire at a time and hit by enemies.md, 14.3.
Who has not seen his man for 3 s goes to the nearest place from which he sees him. The player kills one foe in 10 s and draws no fire while he stands.
shortcut: things that move are not in the way of a look, so there is more cover in the game; put them in if a number here gets close.
"""
import collections
import functools
import heapq
import math
import os
import random
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from foes import Game, Open, graphs, in_sight, load, on_player  # noqa: E402

MAPS = {      # from where to where the player leads them
    "d3_c17_05": [(1176, -6844, 137), (2700, -3560, 130)],
    "d3_c17_06a": [(3552, -6736, -127), (2490, 2800, -264)],
    "d3_c17_10a": [(-4083, 6789, 12), (-2632, 6476, 540), (-1641, 8294, 170), (-1376, 6272, 10), (246, 4600, 245)],
    "d3_c17_10b": [(2696, -1944, 257), (2640, -824, 257), (3092, -508, 505), (2692, -1076, 505), (2684, 52, 505), (2528, 872, 289)],
}
GROUPS = {"d2_prison_08": "teleport_platform_defense", "d3_c17_06b": "cithint"}      # friends with hintlimiting 1 who have foes with guns: enemies.md, 3.6
RUN, FOE = 210, 184
SECOND = 4.5 * 3 / (4.5 * 0.13 + 1.5)      # harm in a second if every bullet of the middle burst hits
BARNEY, ALYX, CITIZEN = (35, 5), (100, 20), (40, math.inf)      # health, and the most that they lose in a second: 22.1, 16.3, 15.1


class Field:
    def __init__(self, game, name, entities):
        _, _, nodes, links, numbers = graphs.read_graph(game.read("maps/graphs/%s.ain" % name))
        self.feet = [(*n["place"][:2], n["place"][2] + n["feet"][0]) for n in nodes]
        self.next = collections.defaultdict(list)
        for a, b, how in links:
            if how[0] & 3:      # walks or jumps
                for x, y in ((a, b), (b, a)):
                    self.next[x].append((y, math.dist(self.feet[a], self.feet[b])))
        kinds = {int(e.keys["nodeid"]): e.keys.get("hinttype") for e in entities if e.kind == "info_node_hint" and "nodeid" in e.keys}
        self.points = {k for k, n in enumerate(numbers) if kinds.get(n) in ("100", "101")}
        self.floors = Open(game, name)
        self.sees = functools.lru_cache(None)(self.sees)
        self.far = functools.lru_cache(None)(self.far)
        self.hit = functools.lru_cache(None)(lambda way: on_player(max(way, 30), 5, 60))
        places = [e.point() for e in entities if e.kind in ("npc_combine_s", "npc_metropolice", "assault_assaultpoint") and "origin" in e.keys]
        self.only = None      # nodes that hintlimiting leaves
        self.foes = sorted({k for p in places for k in [self.near(p)] if math.dist(self.feet[k], p) < 100})

    def near(self, p):
        return min(self.next, key=lambda k: math.dist(self.feet[k], p))

    def sees(self, a, b, head):
        """does a standing man at a see so high over the feet at b"""
        (x, y, z), (u, v, w) = self.feet[a], self.feet[b]
        return in_sight(self.floors, (x, y, z + 64), (u, v, w + head))

    def far(self, a, most=2000):
        """how long the way is to every node, the nearest first"""
        done, todo = {}, [(0, a)]
        while todo:
            d, k = heapq.heappop(todo)
            if k not in done and d <= most:
                done[k] = d
                for b, way in self.next[k]:
                    heapq.heappush(todo, (d + way, b))
        return done

    def harm(self, a, b):
        return SECOND * self.hit(math.dist(self.feet[a], self.feet[b]) // 25 * 25)

    def refuge(self, me, player, foes, health, harm, reach, escape=False):
        """(way, node) that no foe sees who crouches there, near him and near the player, and that he reaches alive; `escape`: else one that fewer see than here"""
        fewest, best = sum(self.sees(f, me, 47) for f in foes), None
        for k, way in self.far(me).items():
            if way > reach or way / RUN * harm >= health:
                break
            if self.far(player).get(k, math.inf) <= reach and (self.only is None or k in self.only):
                eyes = sum(self.sees(f, k, 36) for f in foes)
                if not eyes:
                    return way, k
                if escape and eyes < fewest:
                    fewest, best = eyes, (way, k)
        return best


def fight(field, home, foes, rng, who, share, reach=600, escape=False, out=1, helps=10, most=90):
    """(does he live until the last foe is dead or the time is over, seconds, the share of them in which he fires): he stands at home, the player too"""
    whole, cap = who
    me, health, hurt, kill = home, whole, -9, helps * rng.uniform(0.5, 1.5) if helps else math.inf
    men = [dict(at=f, lost=0, comes=None) for f in foes]
    hides, comes, t, fired, lost = False, None, 0, 0, 0
    while t < most and men:
        t += 0.1
        if t >= kill:
            men.remove(min(men, key=lambda f: math.dist(field.feet[f["at"]], field.feet[home])))
            kill += helps
        lost = 0 if int(t) != int(t - 0.1) else lost
        low = 36 if hides and not comes else 47
        eyes = sorted((f for f in men if not f["comes"] and field.sees(f["at"], me, low)), key=lambda f: math.dist(field.feet[f["at"]], field.feet[me]))
        harm = min(sum(field.harm(f["at"], me) for f in eyes[:2]), (cap - lost) * 10)
        health, lost, hurt = health - harm / 10, lost + harm / 10, t if harm else hurt
        if health <= 0:
            return False, t, fired / t
        if t - hurt > 5:
            health = min(whole, health + 0.5)
        for f in men:
            f["lost"] = 0 if f in eyes else f["lost"] + 0.1
            if f["comes"]:
                if t >= f["comes"][0]:
                    f.update(at=f["comes"][1], comes=None, lost=0)
            elif f["lost"] > 3:
                there = next(((way, k) for k, way in field.far(f["at"]).items() if way < 800 and math.dist(field.feet[k], field.feet[me]) > 200 and field.sees(k, me, 36)), None)
                f.update(lost=0, comes=there and (t + there[0] / FOE, there[1]))
        if comes:
            if t >= comes[0]:
                me, hides, comes = comes[1], comes[2], None
        elif hides and not eyes:
            if health >= out * whole:
                comes = t + field.far(me).get(home, 0) / RUN, home, False
        elif eyes and (hides or health < share * whole):
            away = field.refuge(me, home, [f["at"] for f in men if not f["comes"]], health, harm, reach, escape)
            hides = False
            if away and away[1] != me:
                comes = t + away[0] / RUN, away[1], True
        if eyes and not hides and not comes:
            fired += 0.1
    return True, t, fired / t


def road(field, places, rng, share, reach=600):
    """(seconds after the player that he is at the end of the way, or None if he died, longest way between them): the player runs, but stands while a foe sees him and
    kills one in 10 s; twelve of the foes' places are taken; whoever sees the friend fires at him, though he walks behind the player and most would choose the nearer one. None if the graph has no way"""
    line = [field.near(places[0])]
    for b in map(field.near, places[1:]):
        home = field.far(b, 20000)
        if line[-1] not in home:
            return None
        while line[-1] != b:
            line.append(min(field.next[line[-1]], key=lambda n: n[1] + home.get(n[0], math.inf))[0])
    gaps = [math.dist(field.feet[x], field.feet[y]) / FOE for x, y in zip(line, line[1:])]
    (whole, cap), me, t, hurt, step, goal, kill = BARNEY, line[0], 0, -9, None, None, 5
    health, foes, on, rest, end, most = whole, set(rng.sample(field.foes, min(12, len(field.foes)))), 0, 0, None, 0
    apart = lambda f, k: math.dist(field.feet[f], field.feet[k])
    while t < 900:
        t += 0.1
        player = line[on]
        seen = sorted((f for f in foes if apart(f, player) < 1000 and field.sees(f, player, 47)), key=lambda f: apart(f, player))
        kill = kill if seen else max(kill, t + 5)
        if t >= kill:
            foes.discard(seen[0])
            kill = t + 10 * rng.uniform(0.5, 1.5)
        rest += 0.1 * (not seen)
        if on < len(gaps) and rest >= gaps[on]:
            on, rest = on + 1, 0
        end = t if end is None and on == len(gaps) else end
        eyes = [f for f in foes if apart(f, me) < 1000 and field.sees(f, me, 36 if goal == me else 47)]
        harm = min(cap, sum(sorted((field.harm(f, me) for f in eyes), reverse=True)[:2]))
        health, hurt = health - harm / 10, t if harm else hurt
        if health <= 0:
            return False, t, most
        if t - hurt > 5:
            health = min(whole, health + 0.5)
        left = field.far(player, 20000).get(me, math.inf)
        most = max(most, left)
        if end and left < 150:
            return True, t - end, most
        if step:
            if t < step[0]:
                continue
            me, step = step[1], None
        if goal is not None and (health >= whole or left > reach or eyes and goal == me):
            goal = None
        if goal is None and harm and health < share * whole and left <= reach:
            away = field.refuge(me, player, eyes, health, harm, reach)
            goal = away and away[1]
        there = field.far(player if goal is None else goal, 20000)
        if there.get(me, 0) > (100 if goal is None else 0):
            n = min(field.next[me], key=lambda n: n[1] + there.get(n[0], math.inf))
            step = t + n[1] / RUN, n[0]
    return False, t, most


def groups(game, maps):
    """who may not leave the points of his group: is there cover among the nodes nearer than 128 to them"""
    for name, group in GROUPS.items():
        entities, rng = maps[name][1], random.Random(1)
        field, who = Field(game, name, entities), ALYX if name == "d2_prison_08" else CITIZEN
        points = [e.point() for e in entities if e.kind in ("info_node_hint", "info_hint") and e.keys.get("group", "").lower() == group]
        mine = {k for k in field.next if any(math.dist(field.feet[k], p) < 128 for p in points)}
        eyes = {k: sorted((f for f in field.foes if 60 < math.dist(field.feet[f], field.feet[k]) < 1500 and field.sees(f, k, 47)), key=lambda f: math.dist(field.feet[f], field.feet[k]))[:4] for k in sorted(mine)}
        starts = [(k, men) for k, men in eyes.items() if len(men) > 1]
        print("== %s, %s: %d points, %d nodes near them, %d in sight of two foes or more" % (name, group, len(points), len(mine), len(starts)))
        for title, share, only in ("no rule", 0, None), ("hides inside the group", 0.5, mine), ("hides anywhere", 0.5, None):
            field.only = only
            ends = [fight(field, k, men, rng, who, share) for _ in range(4) for k, men in starts]
            none = sum(not field.refuge(k, k, men, math.inf, 0, 600) for k, men in starts)
            print("  %-24s lives in %3.0f%% of %d; from %d places no cover" % (title, 100 * sum(e[0] for e in ends) / len(ends), len(ends), none))
            assert only is None or name != "d2_prison_08" or not none


def chase(game, maps):
    """a soldier runs to a foe, sees him, but his gun is shut: how much farther does he run until it opens (points with allowdiversion 1)"""
    shut, never, runs = [], collections.Counter(), 300
    for name in "d1_canals_11", "d2_coast_09", "d2_prison_06", "d2_prison_07", "d2_prison_08", "d3_citadel_03", "d3_citadel_04":
        entities, rng = maps[name][1], random.Random(1)
        field = Field(game, name, entities)
        points = [e.point() for e in entities if e.kind == "assault_assaultpoint" and e.keys.get("allowdiversion") == "1"]
        near = [k for k in field.next if any(math.dist(field.feet[k], p) < 1200 for p in points)]
        look = lambda a, b, high, low: in_sight(field.floors, (a[0], a[1], a[2] + high), (b[0], b[1], b[2] + low))
        for _ in range(runs):
            a, b = rng.sample(near, 2)
            left, there = field.far(b), field.feet[b]
            if not 300 < left.get(a, 0) < 2000:
                continue
            line = [a]
            while line[-1] != b:
                line.append(min(field.next[line[-1]], key=lambda n: n[1] + left.get(n[0], math.inf))[0])
            walked, since, close = 0, None, False
            for x, y in zip(line, line[1:]):
                x, y = field.feet[x], field.feet[y]
                steps = max(1, int(math.dist(x, y) // 24))
                for j in range(steps):
                    me = [u + (v - u) * j / steps for u, v in zip(x, y)]
                    way = walked + math.dist(x, y) * j / steps
                    if math.dist(me, there) < 1500 and (since is not None or look(me, there, 60, 64)):
                        if look(me, there, 47, 47):      # the hand of a soldier who aims, the chest of the player
                            break
                        since = way if since is None else since
                        never["100 from him"] += not close and math.dist(me, there) < 100
                        close = math.dist(me, there) < 100
                else:
                    walked += math.dist(x, y)
                    continue
                if since is not None:
                    shut.append(way - since)
                break
            else:
                never["at his side"] += since is not None
    print("== chase: he sees and cannot fire in %d runs; the gun opens after %.0f more in half of them, %.0f in nine of ten, at most %.0f; still shut %s" % (len(shut) + never["at his side"], *(sorted(shut)[int(q * (len(shut) - 1))] for q in (0.5, 0.9, 1)), dict(never)))
    assert never["at his side"] < 0.02 * len(shut)


def main(root, *names):
    game = Game(root)
    maps = load(game)
    total = collections.Counter()
    if not names or "groups" in names:
        groups(game, maps)
    if not names or "chase" in names:
        chase(game, maps)
    for name in [n for n in names if n in maps] or (() if names else MAPS):
        field, rng = Field(game, name, maps[name][1]), random.Random(1)
        starts = []
        for k in rng.sample(sorted(field.next), len(field.next)):
            eyes = sorted((f for f in field.foes if 150 < math.dist(field.feet[f], field.feet[k]) < 1000 and field.sees(f, k, 47)), key=lambda f: math.dist(field.feet[f], field.feet[k]))[:4]
            if len(eyes) > 1 and len(starts) < 150:
                starts.append((k, eyes))
        ways = sorted((field.refuge(k, k, eyes, math.inf, 0, 2000) or (9999,))[0] for k, eyes in starts)
        near = [min((way for p, way in field.far(k).items() if p in field.points), default=9999) for k, _ in starts]
        pick = lambda v, s: v[int(s * (len(v) - 1))]
        print("== %s: %d places in sight of two foes or more; to a node that none of them sees: quarter %.0f, half %.0f, three quarters %.0f; none within 600: %.0f%%; no point 100 or 101 within 600: %.0f%%" % (
            name, len(starts), *(pick(ways, s) for s in (0.25, 0.5, 0.75)), 100 * sum(w > 600 for w in ways) / len(ways), 100 * sum(w > 600 for w in near) / len(near)))
        for title, who, more in [("Barney, no rule", BARNEY, dict(share=0))] + [("Barney, hides under %.2f" % s, BARNEY, dict(share=s)) for s in (0.25, 0.5, 0.75)] + \
                [("  under 0.5, not farther than %d" % r, BARNEY, dict(share=0.5, reach=r)) for r in (200, 400, 800)] + [("  under 0.5, else to fewer eyes", BARNEY, dict(share=0.5, escape=True)), ("  under 0.5, comes out at 0.8", BARNEY, dict(share=0.5, out=0.8))] + \
                [("  the player does nothing, no rule", BARNEY, dict(share=0, helps=0)), ("  the player does nothing, 0.5", BARNEY, dict(share=0.5, helps=0))] + \
                [(n + w, who, dict(share=s)) for n, who in (("Alyx", ALYX), ("Citizen", CITIZEN)) for w, s in ((", no rule", 0), (", hides under 0.5", 0.5))]:
            ends = [fight(field, k, eyes, rng, who, **more) for k, eyes in starts]
            dead = [t for lives, t, _ in ends if not lives]
            total[title] += sum(lives for lives, *_ in ends) / len(ends)
            print("  %-36s lives in %3.0f%%, dies in the middle after %s s, fires %2.0f%% of the time" % (title, 100 * sum(e[0] for e in ends) / len(ends), "%.0f" % statistics.median(dead) if dead else "-", 100 * statistics.fmean(e[2] for e in ends)))
        for title, share in ("no rule", 0), ("hides under 0.5", 0.5), ("hides under 0.75", 0.75):
            ends = [e for e in (road(field, MAPS[name], rng, share) for _ in range(30)) if e]
            late = [e[1] for e in ends if e[0]] or [math.nan]
            print("  the whole way of the player, %s: %s" % (title, "%d of %d live, at the door %.0f s after the player, at most %.0f; farthest from him %.0f" % (sum(e[0] for e in ends), len(ends), statistics.median(late), max(late), max(e[2] for e in ends)) if ends else "the graph is cut"))
    if not names:
        assert total["Barney, hides under 0.50"] > 2 * total["Barney, no rule"]


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(*sys.argv[1:])
