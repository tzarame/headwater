"""What stands on the coast: ways between the maps, thumpers, sand, leaps that a map helps with, places that load a save, who is there.
Repeats the numbers of docs/behaviour/way-coast.md. Holds no game data.

python3 -P tools/map-study/coast.py "<folder that holds hl2>" [ways] [sand] [leaps] [reloads] [who] [lions]      a second

`lions` is about docs/behaviour/enemies.md, 13, and also shows the prison.
"""
import collections
import math
import os
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
from check_maps import Game, load  # noqa: E402

WHO = "npc_combine_s npc_antlion npc_antlionguard npc_rollermine npc_combinegunship npc_combinedropship npc_zombie npc_fastzombie npc_poisonzombie npc_headcrab npc_headcrab_black npc_barnacle npc_manhack npc_citizen npc_vortigaunt func_tank prop_vehicle_jeep".split()


def place(m, e):
    """the box of a brush, or the point"""
    at = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
    model = e.keys.get("model", "")
    if model.startswith("*"):
        b = struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(model[1:]))
        return "(%s)" % ", ".join("%d...%d" % (b[k] + at[k], b[k + 3] + at[k]) for k in range(3))
    return "(%d, %d, %d)" % tuple(at)


def sends(entities, target, *inputs):
    """[(entity, output)] of what sends one of the inputs to a name"""
    return [(e, o) for e in entities for o in e.out if o[1].lower() == target and o[2].lower() in inputs]


def turned_off(entities, name):
    """Is `disable` the last thing that the map sends when it starts"""
    orders = [(float(o[4]), o[2].lower()) for e, o in sends(entities, name, "enable", "disable") if e.kind == "logic_auto"]
    return bool(orders) and max(orders)[1] == "disable"


def ways(m, entities):
    for i, e in enumerate(entities):
        if e.kind == "trigger_changelevel":
            print("  #%d to %s by %s, bits %d %s" % (i, e.keys["map"], e.keys["landmark"], e.flags, place(m, e)))


def sand(m, entities):
    for i, e in enumerate(entities):
        if e.kind == "prop_thumper":
            print("  #%d thumper %s %s radius %s%s" % (i, e.name, place(m, e), e.keys.get("effectradius"), ", off" if turned_off(entities, e.name) else ""))
        elif e.kind == "env_player_surface_trigger":
            print("  #%d surface %s: %s" % (i, chr(int(e.keys["gamematerial"])), ["%s %s.%s +%s" % (o[0][16:], o[1], o[2], o[4]) for o in e.out][:4]))
        elif e.kind == "npc_antlion_template_maker":
            print("  #%d antlions %s %s" % (i, e.name, {k: e.keys[k] for k in ("startdisabled", "spawnfrequency", "spawnradius", "maxnpccount", "maxlivechildren", "pool_start", "pool_max", "pool_regen_amount", "pool_regen_time") if k in e.keys}))


def leaps(m, entities):
    for i, e in enumerate(entities):
        if e.kind == "logic_compare" and "jump" in e.name:
            for _, push, what, *_ in e.out:
                for j, p in enumerate(entities):
                    if p.name == push.lower() and p.kind == "trigger_push" and what.lower() == "enable":
                        print("  #%d faster than %s: #%d pushes %s along %s, %s" % (i, e.keys["comparevalue"], j, p.keys["speed"], p.keys["pushdir"], place(m, p)))


def reloads(m, entities):
    for r in [e for e in entities if e.kind == "player_loadsaved"]:
        for e, o in sends(entities, r.name, "reload"):
            print("  %s %s %s %s +%s, filter %s, loads after %s s" % (e.kind, e.name, place(m, e), o[0], o[4], e.keys.get("filtername", "none"), r.keys.get("loadtime")))


def who(m, entities):
    count = collections.Counter(e.kind for e in entities if e.kind in WHO)
    print("  ", ", ".join("%s %d" % (k.replace("npc_", ""), count[k]) for k in WHO if count[k]))


def lions(m, entities):
    where = lambda e: [float(v) for v in e.keys["origin"].split()]
    for i, e in enumerate(entities):
        if e.kind == "npc_antlion_template_maker":
            group = e.keys.get("spawngroup", "").lower()
            far = sorted(math.dist(where(e), where(p)) for p in entities if group and p.keys.get("hinttype") == "400" and p.keys.get("group", "").lower() == group)
            print("  #%d %s bits %d, near %s, count %s, pool %s, %d points of its group%s, radius %s %s" % (
                i, e.name, e.flags, e.keys.get("spawntarget") or "nothing", e.keys.get("maxnpccount"), e.keys.get("pool_max", "0"), len(far),
                " at %d...%d" % (far[0], far[-1]) if far else "", e.keys.get("spawnradius"), [" ".join(o[:3]) + " +" + o[4] for o in e.out if o[0].lower().startswith("onall")]))
        elif e.kind == "ai_relationship" and "antlion" in e.keys.get("subject", "") + e.keys.get("target", ""):
            print("  #%d %s to %s: %s%s" % (i, e.keys["subject"], e.keys["target"], {"1": "hates", "2": "fears", "3": "likes", "4": "does not care"}[e.keys["disposition"]], "" if e.keys.get("startactive") == "1" else ", when told"))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    parts = {"ways": ways, "sand": sand, "leaps": leaps, "reloads": reloads, "who": who, "lions": lions}
    maps = {n: v for n, v in sorted(load(Game(sys.argv[1])).items()) if n.startswith(("d2_coast", "d2_prison"))}
    coast = {n: v for n, v in maps.items() if n.startswith("d2_coast") or n == "d2_prison_01"}
    assert len(coast) == 11 and "d2_coast_02" not in coast and "d2_coast_06" not in coast
    for part in sys.argv[2:] or parts:
        for name, (m, entities) in (maps if part == "lions" else coast).items():
            print("==", part, name)
            parts[part](m, entities)
