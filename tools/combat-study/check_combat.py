"""Repeats the counts of docs/behaviour/weapons.md, enemies.md and hud.md on an installed game. Holds no game data.

python3 -P tools/combat-study/check_combat.py "<folder that holds hl2>" [weapons] [maps] [reach] [arms] [marks] [hints]
"""
import collections
import math
import os
import re
import statistics
import sys

TOOLS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))] + [os.path.join(TOOLS, n) for n in ("model-study", "map-study", "sound-study")]
import model  # noqa: E402
import moves  # noqa: E402
from anim import apply, matrices, multiply, skin  # noqa: E402
from check_maps import Entity  # noqa: E402
from check_sounds import Sounds, keys, script  # noqa: E402
from gamefiles import Game, Map  # noqa: E402
from model import U, text  # noqa: E402

Count = collections.Counter
WAY = ["d1_trainstation_06"] + ["d1_canals_" + n for n in "01 01a 02 03 05 06 07 08 09 10 11 12 13".split()]
ARMS = ("upperarm", "forearm", "clavicle", "arm", "spine")


def weapons(game):
    """Scripts of the weapons: every sound, model and sequence they need is there"""
    sounds, used = Sounds(game), Count()
    for _, path in script(game, "scripts/weapon_manifest.txt")[0][1]:
        body = keys(script(game, path)[0][1])
        used.update(list(body))
        missing = [k for k in ("viewmodel", "playermodel") if game.read(body[k]) is None]
        silent = [v for _, v in body.get("sounddata", []) if sounds.state(v) not in ("entry", "file")]
        print("%-16s clip %-4s %-10s missing models %s, silent %s" % (path[15:-4], body["clip_size"], body["primary_ammo"], missing, silent))
    print("keys:", dict(used))


def maps(game):
    """What lies on every map of the way and who is met there; what the player is given when a map starts directly is left out"""
    heights = []
    for name in WAY:
        m = Map(game, "maps/%s.bsp" % name)
        entities = [Entity(t) for t in re.findall(r"\{(.*?)\n\}", m.data[m.lumps[0][0] : sum(m.lumps[0][:2])].decode("latin1"), re.S)]
        named = {e.name: e for e in entities}
        given = {v.lower() for e in entities if e.kind == "point_template" and ("newgame" in e.name or any(o[0].lower() == "onnewgame" and o[1].lower() == e.name for a in entities if a.kind == "logic_auto" for o in a.out))
                 for k, v in e.keys.items() if k.startswith("template")}
        things, crates, met, made, hurt = Count(), Count(), Count(), Count(), Count()
        for e in entities:
            if e.kind == "item_item_crate":
                crates[e.keys["itemclass"].replace("item_", "")] += int(e.keys["itemcount"])
            elif re.match("weapon_|item_", e.kind) and e.name not in given:
                things[e.kind.replace("item_", "")] += 1
            elif e.kind == "npc_template_maker":
                t = named.get(e.keys["templatename"].lower())
                made[t.kind[4:] if t else "?"] += 1
            elif e.kind.startswith("npc_") and not e.flags & 2048:
                met[e.kind[4:]] += 1
            elif e.kind == "trigger_hurt":
                hurt["%s by %s" % (e.keys["damagetype"], e.keys["damage"])] += 1
            if e.kind == "npc_barnacle":
                x, y, z = e.point()
                heights.append(next(h for h in range(8, 4096, 4) if m.leaf((x, y, z - h))[1]))
        print("%s\n  lie      %s\n  crates   %s\n  stand    %s\n  makers   %s\n  hurt     %s" % (name, *(dict(c.most_common()) for c in (things, crates, met, made, hurt))))
    print("barnacles %d, height above the floor: median %d, from %d to %d" % (len(heights), statistics.median(heights), min(heights), max(heights)))


def held(s, name):
    """Bone and matrix of an attachment"""
    count, at = U("<2i", s.d, 240)
    for p in range(at, at + 92 * count, 92):
        if text(s.d, p + U("<i", s.d, p)[0]) == name:
            m = U("<12f", s.d, p + 12)
            return U("<i", s.d, p + 8)[0], (m[:4], m[4:8], m[8:])


def reach(game):
    """How far ahead a hand or the tip of a weapon is at its farthest and at the event of the blow; the model looks along +X"""
    def way(path, names, bone=None, attachment=None, tip=(0, 0, 0)):
        for s, q in moves.everything(game, path):
            if q["name"] not in names:
                continue
            a, number = moves.middle(s, q), {b["name"]: i for i, b in enumerate(s.bones)}
            points = []
            for f in range(a["frames"]):
                posed = matrices(s.bones, s.pose(a, f))
                if attachment:
                    i, m = held(s, attachment)
                    points.append(tuple(row[3] for row in multiply(posed[i], m)))
                else:
                    points.append(apply(posed[number[bone]], tip))
            far = max(range(len(points)), key=lambda f: points[f][0])
            at = ["%s %.2f s: %.0f" % (n, share * moves.seconds(a), points[round(share * (len(points) - 1))][0]) for share, n, _ in moves.events(s.d, q)]
            print("  %-22s %-12s farthest %.0f at %.2f s of %.2f; %s" % (path[7:-4], q["name"], points[far][0], far / a["fps"], moves.seconds(a), "; ".join(at)))

    way("models/weapons/v_crowbar.mdl", ("misscenter1", "misscenter2", "hitcenter1", "hitcenter2", "hitcenter3", "hitkill1"), attachment="0")
    way("models/weapons/v_pistol.mdl", ("idle01", "fire", "fire1", "fire2", "fire3"), attachment="muzzle")
    way("models/police.mdl", ("swing", "thrust"), "ValveBiped.Bip01_R_Hand", tip=(7.0, -3.5, -17.3))  # end of w_stunbaton in the hand
    for side in "RL":
        way("models/zombie/classic.mdl", ["attack" + c for c in "ABCDEF"], "ValveBiped.Bip01_%s_Hand" % side)
    for claw in ("leftfront", "rightfront"):
        way("models/antlion.mdl", ["attack%d" % n for n in range(1, 7)] + ["charge_end", "pounce", "pounce2"], attachment=claw)
        way("models/antlion_guard.mdl", ("shove", "charge_loop", "charge_hit", "physthrow"), attachment=claw)
        way("models/zombie/classic_torso.mdl", ("attack",), "ValveBiped.Bip01_%s_Hand" % side)


def arms(game):
    """Widest picture (4:3, degrees across) in which the cut ends of the arms stay off the screen while the weapon is at rest"""
    for name in "crowbar pistol smg1 357 shotgun rpg crossbow grenade".split():
        path = "models/weapons/v_%s.mdl" % name
        s, _ = next(moves.everything(game, path))
        mdl, vvd = model.read_mdl(s.d), model.read_vvd(game.read(path[:-3] + "vvd"))
        vtx = model.read_vtx(game.read(path[:-3] + "dx90.vtx"))
        places = [tuple(round(c, 2) for c in v[:3]) for v in vvd["vertices"]]
        edges, first = Count(), {}
        for i, p in enumerate(places):
            first.setdefault(p, i)
        for _, corners in model.triangles(mdl, vvd, vtx):
            for i in range(0, len(corners), 3):
                t = [places[j] for j in corners[i : i + 3]]
                edges.update(tuple(sorted(e)) for e in (t[:2], t[1:], t[::2]))
        ends = [first[p] for p in {p for e, n in edges.items() if n == 1 for p in e}]
        heavy = lambda i: s.bones[max(zip(vvd["weights"][i][:3], vvd["weights"][i][3:6]))[1]]["name"].lower()
        ends = [i for i in ends if any(k in heavy(i) for k in ARMS)]
        q = next(q for q in s.sequences if q["action"] == "ACT_VM_IDLE")
        a, widest = moves.middle(s, q), 180
        for f in range(0, a["frames"], 10):
            for x, y, z in skin(s.bones, matrices(s.bones, s.pose(a, f)), [vvd["vertices"][i][:3] for i in ends], [vvd["weights"][i] for i in ends]):
                if x > 1:
                    widest = min(widest, 2 * math.degrees(math.atan(max(abs(y) / x, abs(z) / x * 4 / 3))))
        print("  v_%-10s %3.0f" % (name, widest))


def marks(game):
    """Every piece of a decal sheet lies inside its sheet, and every letter of a surface has a group of marks"""
    groups = dict(script(game, "scripts/decals_subrect.txt"))
    letters = dict(groups["TranslationData"])
    pieces = 0
    for path in game.index:
        if path.startswith("materials/decals/") and path.endswith(".vmt"):
            kind, body = script(game, path)[0]
            if kind.lower() == "subrect":
                body = keys(body)
                sheet = keys(script(game, "materials/%s.vmt" % body["$material"])[0][1])
                size = U("<2H", game.read("materials/%s.vtf" % sheet["$basetexture"]), 16)
                assert all(int(a) + int(b) <= c for a, b, c in zip(body["$pos"].split(), body["$size"].split(), size)), path
                pieces += 1
    print("pieces of sheets %d, all inside; letters %s" % (pieces, {k: v for k, v in letters.items() if v}))
    assert all(v in groups for v in letters.values() if v)
    for name, group in groups.items():
        if name not in ("TranslationData", "Models"):
            missing = [p for p, _ in group if game.read("materials/%s.vmt" % p) is None]
            if missing:
                print("  %s: no file for %s" % (name, missing))


def hints(game):
    """Who is kept to a group of hint nodes, by a key, by ai_changehintgroup or by a point of an assault; ai_goal_standoff; who hangs on a rope"""
    count, ropes = collections.Counter(), []
    for path in game.maps():
        m = Map(game, path)
        if not m.data:  # one file of the game is empty
            continue
        entities = [Entity(t) for t in re.findall(r"\{(.*?)\n\}", m.data[m.lumps[0][0] : sum(m.lumps[0][:2])].decode("latin1"), re.S)]
        points = {e.keys.get("group", "").lower() for e in entities if e.kind.startswith(("info_node", "info_hint"))} - {""}
        for e in entities:
            if e.kind.startswith("npc_") and e.keys.get("hintgroup"):
                count["npc with a group", "kept to it" if e.keys.get("hintlimiting") == "1" else "not kept", "nodes there" if e.keys["hintgroup"].lower() in points else "NO NODES"] += 1
            elif e.kind.startswith("npc_") and e.keys.get("hintlimiting") == "1":
                count["npc kept, but without a group"] += 1
            elif e.kind == "ai_changehintgroup":
                count[e.kind, "to a group" if e.keys.get("newhintgroup") else "frees", "kept to it" if e.keys.get("hintlimiting") == "1" else "not kept", "search " + (e.keys.get("searchtype") or "none")] += 1
            elif e.kind == "assault_assaultpoint":
                count[e.kind, "tolerance " + e.keys.get("assaulttolerance", "none"), "with a group" if e.keys.get("assaultgroup") else "without"] += 1
            elif e.kind == "ai_goal_standoff":
                count[(e.kind, *("%s %s" % (k, e.keys.get(k, "-")) for k in ("aggressiveness", "hintgroupchangereaction", "playerbattleline", "stayatcover")))] += 1
            if e.keys.get("waitingtorappel") == "1":
                ropes.append(path[5:-4])
    for key, n in sorted(count.items(), key=str):
        print("  %4d" % n, *(key if isinstance(key, tuple) else (key,)), sep="  ")
    print("  on a rope:", dict(collections.Counter(ropes)))


def main(root, *wanted):
    game = Game(root)
    for part in (weapons, maps, reach, arms, marks, hints):
        if not wanted or part.__name__ in wanted:
            print("==", part.__name__)
            part(game)


if __name__ == "__main__":
    main(*sys.argv[1:])
