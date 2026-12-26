"""Reads every scene to the last byte and tells what people do in it, second by second. docs/behaviour/acting.md, sections 1-3.
Holds no game data.

python3 -P tools/acting-study/scenes.py "<folder that contains hl2>"                    counts over all scenes and maps
python3 -P tools/acting-study/scenes.py "<folder that contains hl2>" <map or part of a scene name>    listing
"""
import collections
import lzma
import os
import re
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", "model-study"), os.path.join(HERE, "..", "map-study")]
from check_maps import Game, Scenes, load  # noqa: E402

Counter = collections.Counter
KINDS = {1: "pause", 3: "look", 4: "move", 5: "speak", 6: "gesture", 7: "sequence", 8: "face", 9: "signal", 10: "expression", 12: "loop",
         14: "end", 15: "response", 16: "ai"}
WAIT = 1  # the flag of an event that a pause waits for


class Reader:
    def __init__(self, data, text):
        self.data, self.at, self.text = data, 5, text

    def take(self, form):
        found = struct.unpack_from("<" + form, self.data, self.at)
        self.at += struct.calcsize("<" + form)
        return found if len(found) > 1 else found[0]

    def name(self):
        return self.text[self.take("H")]

    def many(self, form, make):
        return [make() for _ in range(self.take(form))]

    def ramp(self):
        return self.many("B", lambda: self.take("fB"))

    def samples(self):
        return self.many("H", lambda: self.take("fBH"))

    def curve(self):
        out = dict(name=self.name(), flags=self.take("B"), low=self.take("f"), high=self.take("f"), values=self.samples())
        out["balance"] = self.samples() if out["flags"] & 2 else []
        return out

    def event(self):
        kind = KINDS[self.take("B")]
        e = dict(kind=kind, name=self.name(), start=self.take("f"), end=self.take("f"), what=[self.name() for _ in range(3)], ramp=self.ramp(),
                 flags=self.take("B"), distance=self.take("f"))
        e["words"], e["marks"] = (self.many("B", lambda: (self.name(), self.take("B"))) for _ in range(2))
        e["placed"], e["own"] = (self.many("B", lambda: (self.name(), self.take("H") / 4096)) for _ in range(2))
        if kind == "gesture":
            e["length"] = self.take("f")
        e["word"] = (self.name(), self.name()) if self.take("B") else None
        e["curves"] = self.many("B", self.curve)
        if kind == "loop":
            e["times"] = self.take("b")
        if kind == "speak":
            e["caption"] = self.take("B"), self.name(), self.take("B")
        return e

    def events(self):
        return self.many("B", self.event)

    def scene(self):
        assert self.data[:5] == b"bvcd\4"
        out = dict(crc=self.take("I"), events=self.events())
        channel = lambda: dict(name=self.name(), events=self.events(), active=self.take("B"))
        out["actors"] = self.many("B", lambda: dict(name=self.name(), channels=self.many("B", channel), active=self.take("B")))
        out["ramp"], out["last"] = self.ramp(), self.take("B")
        assert self.at == len(self.data), "bytes are left"
        return out


def key(path):
    return zlib.crc32(path.lower().replace("/", "\\").encode("latin1"))


def read_all(game):
    """number of the path -> scene"""
    image, out = Scenes(game), {}
    for number, (offset, length, _) in image.index.items():
        body = image.data[offset : offset + length]
        if body[:4] == b"LZMA":
            body = lzma.decompress(body[12:17] + struct.pack("<Q", struct.unpack_from("<I", body, 4)[0]) + body[17:], lzma.FORMAT_ALONE)
        out[number] = Reader(body, image.text).scene()
    return out


def acts(scene):
    """(actor, event) of a scene"""
    return [(a, e) for a in scene["actors"] for c in a["channels"] for e in c["events"]]


def whom(name, entity, names):
    """The things a name of a scene means on a map"""
    name = name.lower()
    if re.fullmatch(r"!target[1-8]", name):
        name = entity.keys.get(name[1:], "").lower()
    return names.get(name, [])


def listing(scene):
    lines = [("", e) for e in scene["events"]] + [(a["name"], e) for a, e in acts(scene)]
    for actor, e in sorted(lines, key=lambda x: x[1]["start"]):
        what = " ".join(w for w in e["what"] if w) or e["name"]
        if e["kind"] == "gesture" and what.lower() in ("null", ""):
            continue
        more = "  ".join("%s %.2f=%.2f" % (n, t, own) for (n, t), (_, own) in zip(e["placed"], e["own"]))
        print("  %6.2f %6s  %-10s %-12s %s%s%s" % (e["start"], "" if e["end"] == -1 else "%.2f" % e["end"], e["kind"], actor, what,
                                                "  [the pause waits for it]" if e["flags"] & WAIT else "", "  " + more if more else ""))


def switched_off(scenes, maps):
    """What hangs on the actors and rows that are switched off; which way the graphs of the head stand; the actor !self"""
    at = collections.defaultdict(list)
    for name, (_, entities) in maps.items():
        for e in entities:
            if e.kind == "logic_choreographed_scene":
                at[key(e.keys.get("scenefile", ""))].append(e)
    count, pauses, graphs, selves = Counter(), Counter(), Counter(), Counter()
    for number, s in scenes.items():
        parts = [(a["active"] and c["active"], a["active"], e) for a in s["actors"] for c in a["channels"] for e in c["events"]]
        count.update({"actors off": sum(not a["active"] for a in s["actors"]), "rows off": sum(not c["active"] for a in s["actors"] for c in a["channels"])})
        for _, actor, e in parts:
            if not actor and e["kind"] == "signal":
                heard = [any(o[0].lower() == "ontrigger" + e["what"][0] for o in x.out) for x in at[number]]
                count.update({"signals of actors off": len(heard), "of them a map listens to": sum(heard)})
            graphs.update((c["name"], "top is less than bottom" if c["high"] < c["low"] else "top is more") for c in e["curves"] if c["name"].startswith(("head_", "eyes_", "gesture_")))
        for p in s["events"]:
            if p["kind"] == "pause":
                on = {bool(active) for active, _, e in parts if e["flags"] & WAIT and e["start"] - 0.001 <= p["start"] <= e["end"] + 0.001}
                pauses[{(): "nothing", (False,): "only something switched off", (True,): "only something active"}.get(tuple(on), "both")] += 1
        if any(a["name"].lower() == "!self" for a in s["actors"]):
            selves["%d actor, on a map: %s, kinds: %s" % (len(s["actors"]), number in at, " ".join(sorted({e["kind"] for *_, e in parts})))] += 1
    print("switched off:", dict(count), "pauses wait for:", dict(pauses))
    print("graphs:", dict(sorted(graphs.items())))
    print("scenes of !self:", dict(selves))


def main(root, wanted=""):
    game = Game(root)
    scenes, maps = read_all(game), load(game)
    if wanted:
        paths = [(e.name, e.keys["scenefile"]) for e in maps[wanted][1] if e.kind == "logic_choreographed_scene"] if wanted in maps else sorted(
            {("", e.keys["scenefile"].lower()) for _, es in maps.values() for e in es if e.kind == "logic_choreographed_scene" and wanted.lower() in e.keys["scenefile"].lower()})
        for name, path in paths:
            print(name, path)
            listing(scenes.get(key(path), dict(events=[], actors=[])))
        return
    count = Counter(e["kind"] for s in scenes.values() for e in s["events"] + [e for _, e in acts(s)])
    print("scenes %d, events %d: %s" % (len(scenes), sum(count.values()), dict(count.most_common())))
    waits = Counter()
    for s in scenes.values():
        for p in s["events"]:
            if p["kind"] == "pause":
                under = {e["kind"] for _, e in acts(s) if e["flags"] & WAIT and e["start"] - 0.001 <= p["start"] <= e["end"] + 0.001}
                waits[p["what"][0], " ".join(sorted(under)) or "nothing to wait for"] += 1
    print("pauses:", dict(waits))
    switched_off(scenes, maps)
    found, on_maps = collections.defaultdict(Counter), set()
    for _, es in maps.values():
        names = collections.defaultdict(list)
        for e in es:
            if e.name:
                names[e.name].append(e)
        for e in es:
            s = scenes.get(key(e.keys["scenefile"])) if e.kind == "logic_choreographed_scene" else None
            if not s:
                continue
            on_maps.add(s["crc"])
            for a in s["actors"]:
                found["actors"]["found" if whom(a["name"], e, names) else a["name"] if a["name"][0] == "!" and a["name"].lower() != "!target1" else "not found"] += 1
            for _, x in acts(s):
                if x["kind"] in ("look", "face", "move"):
                    t = x["what"][0].lower()
                    found[x["kind"]]["found" if whom(t, e, names) else t if t in ("!player", "!self", "null") else "not found"] += 1
    print("scenes on maps", len(on_maps), *("%s: %s" % (k, dict(v.most_common())) for k, v in found.items()), sep="\n  ")
    after = Counter(any(e["end"] > p["start"] + 0.05 for _, e in acts(s)) for s in scenes.values() for p in s["events"] if p["kind"] == "end")
    print("something goes on after the end mark:", dict(after))


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    main(*sys.argv[1:])
