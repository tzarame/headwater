"""What a door, a lift or a wall of a map waits for: the chain of signals back to a place where the player walks, with the times of scenes and
movements. See docs/behaviour/way-eli-town.md. Holds no game data.

python3 -P tools/map-study/causes.py "<folder that holds hl2>" d1_eli_01                    every door, lift and wall that a signal moves
python3 -P tools/map-study/causes.py "<folder that holds hl2>" d1_eli_01 inner_door ele_door_r [more names]      2 to 4 seconds

A line is one step back: + delay of the connection, @ time in the scene, box of the trigger. Of several causes the first ones are shown.
"""
import contextlib
import io
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("acting-study", "combat-study", "model-study")]
import moves  # noqa: E402
import scenes  # noqa: E402
from check_maps import Entity, Game  # noqa: E402
from gamefiles import Map as Bsp  # noqa: E402

OPENS = "open unlock enable disable kill startforward startbackward resume break press setposition enablemotion toggle turnoff turnon changelevel trigger start beginsequence spawn forcespawn add test compare setvalue setvaluetest setvaluecompare fireuser1 use".split()
WAYS = ("func_door", "func_door_rotating", "prop_door_rotating", "func_tracktrain", "func_movelinear", "func_brush", "trigger_changelevel")
SHUTS = {"func_door": ("open",), "func_door_rotating": ("open",), "prop_door_rotating": ("open", "unlock"), "func_tracktrain": ("startforward", "resume"), "func_movelinear": ("open", "setposition"),
         "func_brush": ("disable", "kill"), "trigger_changelevel": ("changelevel", "enable")}
WAKES = {"logic_relay": ("trigger",), "math_counter": ("add", "setvalue"), "logic_compare": ("compare", "setvaluecompare"), "logic_branch": ("test", "setvaluetest"), "logic_choreographed_scene": ("start", "resume"),
         "scripted_sequence": ("beginsequence",), "logic_timer": ("enable", "firetimer"), "logic_case": ("invalue", "pickrandom", "pickrandomshuffle"), "point_template": ("forcespawn",), "npc_template_maker": ("spawn", "enable")}


class Map:
    def __init__(self, game, every, name):
        self.game, (self.m, self.entities) = game, load_one(game, name)
        self.scenes = every
        self.lengths = {}

    def box(self, e):
        model = e.keys.get("model", "")
        if model[:1] != "*":
            return "(%s)" % ", ".join("%d" % float(v) for v in e.keys.get("origin", "0 0 0").split())
        b = struct.unpack_from("<6f", self.m.data, self.m.lumps[14][0] + 48 * int(model[1:]))
        o = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
        return "(%s)" % ", ".join("%d..%d" % (b[i] + o[i], b[i + 3] + o[i]) for i in range(3))

    def told(self, name, inputs):
        for i, e in enumerate(self.entities):
            for o in e.out:
                to = o[1].lower()
                if name and (to == name or to.endswith("*") and name.startswith(to[:-1])) and o[2].lower() in inputs:
                    yield i, e, o

    def moment(self, e, output):
        """seconds from the start of a scene or a movement to one of its signals, or None"""
        output = output.lower()
        if e.kind == "logic_choreographed_scene":
            s = self.scenes.get(scenes.key(e.keys.get("scenefile", "")))
            if not s:
                return None
            every = s["events"] + [x for _, x in scenes.acts(s)]
            found = [x["start"] for x in every if output.startswith("ontrigger") and x["kind"] == "signal" and "ontrigger" + x["what"][0] == output or output == "oncompletion" and x["kind"] == "end"]
            if not found and output == "oncompletion":
                found = [max(max(x["start"], x["end"]) for x in every)] if every else []
            return min(found, default=0 if output == "onstart" else None)
        if e.kind == "scripted_sequence" and output == "onendsequence":
            return self.length(e)
        return None

    def length(self, e):
        who = next((x for x in self.entities if x.name and x.name == e.keys.get("m_iszentity", "").lower()), None)
        path, wanted = (who.keys.get("model", "") if who else ""), e.keys.get("m_iszplay", "").lower()
        path = path or {"npc_alyx": "models/alyx.mdl", "npc_eli": "models/eli.mdl", "npc_dog": "models/dog.mdl", "npc_mossman": "models/mossman.mdl", "npc_monk": "models/monk.mdl"}.get(who.kind if who else "", "")
        if not path or not self.game.read(path):
            return None
        if path not in self.lengths:
            self.lengths[path] = {}
            for s, q in moves.everything(self.game, path):
                a = moves.middle(s, q)
                if a:
                    self.lengths[path].setdefault(q["name"].lower(), moves.seconds(a))
        return self.lengths[path].get(wanted)

    def back(self, e, inputs, depth, seen, most):
        shown = 0
        for i, x, o in self.told(e.name, inputs):
            if shown == 3:
                print("    " * depth + "  and more")
                break
            shown += 1
            at = self.moment(x, o[0])
            kind = x.kind.replace("logic_choreographed_scene", "scene")
            print("%s<- %s %s: #%d %s %s %s%s%s%s" % ("    " * depth, o[2], o[3], i, kind, x.name, o[0], "" if at is None else " @%.1f" % at, "" if float(o[4] or 0) == 0 else " +%g" % float(o[4]),
                                                     " %s bits %d%s" % (self.box(x), x.flags, ", off at the start" if x.keys.get("startdisabled") == "1" else "") if x.kind.startswith(("trigger", "func_button", "momentary")) else ""))
            if i in seen or depth >= most:
                continue
            seen.add(i)
            if x.kind in WAKES:
                self.back(x, WAKES[x.kind], depth + 1, seen, most)
            elif x.kind.startswith(("trigger", "ai_script", "logic_look")) and x.keys.get("startdisabled") == "1":
                self.back(x, ("enable",), depth + 1, seen, most)
            elif x.kind.startswith(("func_button", "prop_door")) and x.flags & 2048:
                self.back(x, ("unlock",), depth + 1, seen, most)
            elif x.kind == "path_track":
                for train in (t for t in self.entities if t.kind == "func_tracktrain"):
                    self.back(train, SHUTS["func_tracktrain"], depth + 1, seen, most)
            elif x.kind.startswith("func_door"):
                self.back(x, ("open", "close", "toggle"), depth + 1, seen, most)

    def tell(self, names, most):
        for i, e in enumerate(self.entities):
            inputs = SHUTS.get(e.kind, tuple(OPENS))
            if e.name in names or not names and e.kind in WAYS and any(True for _ in self.told(e.name, inputs)):
                extra = " ".join("%s %s" % (k, e.keys[k]) for k in ("speed", "movedistance", "distance", "wait", "startdisabled") if k in e.keys)
                print("#%d %s %s %s bits %d %s" % (i, e.kind, e.name, self.box(e), e.flags, extra))
                self.back(e, inputs, 1, {i}, most)


def load_one(game, name):
    m = Bsp(game, "maps/%s.bsp" % name)
    text = m.data[m.lumps[0][0] : sum(m.lumps[0][:2])].decode("latin1")
    return m, [Entity(t) for t in re.findall(r"\{(.*?)\n\}", text, re.S)]


def check():
    """a door that a relay opens, the relay waits for a trigger that is off until a scene starts; a door named by a star"""
    texts = ('"classname" "trigger_once"\n"targetname" "a"\n"origin" "1 2 3"\n"StartDisabled" "1"\n"OnTrigger" "b,Trigger,,2,-1"', '"classname" "logic_relay"\n"targetname" "b"\n"OnTrigger" "door*,Open,,0,-1"',
             '"classname" "func_door"\n"targetname" "door_1"', '"classname" "logic_choreographed_scene"\n"targetname" "s"\n"OnStart" "a,Enable,,0.5,-1"')
    m = Map.__new__(Map)
    m.game, m.scenes, m.lengths, m.entities = None, {}, {}, [Entity(t) for t in texts]
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        m.tell(set(), 4)
    lines = out.getvalue().split("\n")
    assert lines[0].startswith("#2 func_door door_1") and "<- Open : #1" in lines[1] and "#0 trigger_once a OnTrigger +2 (1, 2, 3)" in lines[2] and "<- Enable : #3" in lines[3] and len(lines) == 5, lines


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    check()
    g = Game(sys.argv[1])
    Map(g, scenes.read_all(g), sys.argv[2]).tell({n.lower() for n in sys.argv[3:]}, 9 if len(sys.argv) > 3 else 4)
