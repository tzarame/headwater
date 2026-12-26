"""What `rank` of ai_relationship, SetRelationship and the key `relationship` is for, and whom a finder hates: docs/behaviour/enemies.md, 2.2 to 2.4. Reads HL2 and the episodes. Holds no game data.

python3 -P tools/combat-study/ranks.py "<folder that holds hl2>" [all]      3 seconds; `all` also prints who only has one hated target with a rank
"""
import collections
import math
import os
import re
import sys

sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "map-study")]
from addoutput import entities  # noqa: E402

FEELINGS = {"1": "hates", "2": "fears", "3": "likes", "4": "ignores", "d_ht": "hates", "d_fr": "fears", "d_li": "likes", "d_nu": "ignores"}


def told(e):
    """[(who, whom, feeling, rank)] that an entity can say; a rank that is not there is 0"""
    out = []
    if e.kind == "ai_relationship":
        rank = e.keys.get("rank", "0")
        out.append((e.keys.get("subject", ""), e.keys.get("target", ""), FEELINGS.get(e.keys.get("disposition")), int(rank) if re.fullmatch(r"-?\d+", rank) else 0))
    orders = [(o[1] if o[1] != "!self" else e.name, o[3]) for o in e.out if o[2].lower() == "setrelationship"] + [(e.name, e.keys.get("relationship", ""))]
    for who, text in orders:
        words = text.lower().split()
        if len(words) == 3 and words[1] in FEELINGS:
            out.append((who, words[0], FEELINGS[words[1]], int(words[2])))
    return [(who.lower(), whom.lower(), feeling, rank) for who, whom, feeling, rank in out]


def maps(root):
    for top in "hl2", "episodic", "ep2":
        folder = os.path.join(root, top, "maps")
        for file in sorted(f for f in os.listdir(folder) if f.endswith(".bsp") and "camera" not in f and "demo" not in f and not f.startswith(("background", "intro"))) if os.path.isdir(folder) else []:
            yield top, file[:-4], entities(os.path.join(folder, file))


def main(root, everything):
    kinds, below = collections.Counter(), []
    for top, name, found in maps(root):
        named = collections.defaultdict(set)
        for e in found:
            if e.kind.startswith("npc_"):
                named[e.name].add(e.kind)
        hated = collections.defaultdict(set)
        for e in found:
            for who, whom, feeling, rank in told(e):
                if feeling == "hates":
                    hated[who].add((rank, whom))
                    if rank < 0:
                        below.append("%s: %s hates %s %d" % (name, who, whom, rank))
        for who, targets in sorted(hated.items()):
            ranks = {}
            for rank, whom in sorted(targets):
                ranks[whom] = rank
            if len(set(ranks.values())) > 1:
                kind = {who} if who.startswith("npc_") else set().union(*(k for n, k in named.items() if n == who or who.endswith("*") and n.startswith(who[:-1])), set()) or {"?"}
                kinds[top, "/".join(sorted(kind))] += 1
                print("  %s: %s (%s) hates %s" % (name, who, "/".join(sorted(kind)), ", ".join("%s %d" % (w, r) for w, r in sorted(ranks.items(), key=lambda x: -x[1]))))
            elif everything and max(ranks.values()):
                print("     one rank: %s: %s hates %s" % (name, who, ranks))
    print("who hates several with different ranks:", dict(kinds))
    print("less than nothing:", below)
    finders(root)
    mortar(next(found for _, name, found in maps(root) if name == "d3_c17_10a"))


def finders(root):
    """npc_enemyfinder: whom do the maps tell it to hate, and whose squad is it in: enemies.md, 2.4"""
    kinds, alone = collections.Counter(), []
    for top, name, found in maps(root):
        for i, e in enumerate(found):
            if e.kind != "npc_enemyfinder":
                continue
            squad = e.keys.get("squadname", "").lower()
            mates = {x.kind for x in found if squad and x.kind != e.kind and x.keys.get("squadname", "").lower() == squad}
            mates |= {x.keys["npctype"] for x in found if squad and x.keys.get("npcsquadname", "").lower() == squad and "npctype" in x.keys}
            fits = lambda who: who in (e.kind, "npc_*", "npc*") or e.name and (who == e.name or who.endswith("*") and e.name.startswith(who[:-1]))
            says = ["%s %s %d" % (feeling, whom, rank) for x in found for who, whom, feeling, rank in told(x) if fits(who)]
            kinds[top, "no squad" if not squad else "nobody else in it" if not mates else "/".join(sorted(mates))] += 1
            wants = [o[0] for o in e.out if o[0].lower().startswith(("onfound", "onlost"))]
            if says or wants or not squad:
                print("  %s #%d %s, with %s: told %s; the map waits for %s" % (name, i, e.name, sorted(mates) or "nobody", sorted(set(says)), sorted(set(wants))))
            if "OnFoundEnemy" in wants:
                alone.append((name, i, bool(squad), any(s.startswith("hates") for s in says)))
    print("  in whose squad:", dict(kinds))
    assert all(not squad and hates for _, _, squad, hates in alone)      # a gun is told whom to shoot, and it has no squad


def mortar(found):
    """d3_c17_10a: the finder of the mortar is told its ranks one by one"""
    named = {e.name: e for e in found if e.name}
    eyes = named["tank_mortar_enemyfinder"].point()
    ranks = {whom: (rank, feeling) for e in found for who, whom, feeling, rank in told(e) if who == "tank_mortar_enemyfinder" and feeling == "hates"}
    for whom, (rank, _) in sorted(ranks.items(), key=lambda r: r[1]):
        print("  the finder of the mortar hates %s %d%s" % (whom, rank, ", %d from its eyes" % math.dist(named[whom].point(), eyes) if whom in named and "origin" in named[whom].keys else ""))
    assert ranks["barney"][0] < ranks["npc_citizen"][0] < ranks["!player"][0] < ranks["wallmortar_bullseye"][0]


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1], "all" in sys.argv)
