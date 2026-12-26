"""Repeats the counts of docs/behaviour/map-logic.md and map-transition.md on an installed game. Holds no game data.

python3 tools/map-study/check_maps.py <game folder> [classes] [input=StartScripting]
"""
import collections
import lzma
import os
import re
import struct
import sys
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study"))
from gamefiles import Game, Map  # noqa: E402

FIRST = ["d1_trainstation_0%d" % i for i in range(1, 7)] + ["d1_canals_" + n for n in ("01", "01a", "02", "03", "05")]
CONNECTION = re.compile(r"([^,]*),([^,]*),([^,]*),(\d*\.?\d*),(-?\d+)")


class Entity:
    def __init__(self, text):
        self.keys, self.out = {}, []
        for key, value in re.findall(r'"([^"]*)"\s+"([^"]*)"', text):
            found = CONNECTION.fullmatch(value)
            if found:
                self.out.append((key,) + found.groups())
            else:
                self.keys.setdefault(key.lower(), value)
        self.kind = self.keys.get("classname", "?")
        self.name = self.keys.get("targetname", "").lower()
        flags = self.keys.get("spawnflags", "")
        self.flags = int(flags) if re.fullmatch(r"-?\d+", flags) else 0  # a map of episodic holds "&i"

    def point(self):
        return [float(v) for v in self.keys["origin"].split()]


def load(game):
    maps = {}
    for path in game.maps():
        m = Map(game, path)
        if m.data:
            start, length = m.lumps[0][:2]
            text = m.data[start : start + length].rstrip(b"\0").decode("latin1")
            maps[path[5:-4]] = m, [Entity(b) for b in re.findall(r"\{(.*?)\n\}", text, re.S)]
    return maps


def connections(maps):
    total, times, special, lost = 0, collections.Counter(), collections.Counter(), 0
    for _, entities in maps.values():
        names = {e.name for e in entities if e.name}
        kinds = {e.kind for e in entities}
        for e in entities:
            for _, target, _, _, _, count in e.out:
                total += 1
                times[count] += 1
                target = target.lower()
                if target.startswith("!"):
                    special[target] += 1
                elif target.endswith("*"):
                    special["name*"] += 1
                    lost += not any(n.startswith(target[:-1]) for n in names)
                else:
                    lost += target not in names and target not in kinds
    print("connections %d, firings %s, special targets %s, without a receiver %d" % (total, dict(times), dict(special), lost))


def classes(maps):
    first, every, where = collections.Counter(), collections.Counter(), collections.Counter()
    for name, (_, entities) in maps.items():
        here = collections.Counter(e.kind for e in entities)
        every += here
        where.update(here.keys())
        if name in FIRST:
            first += here
    for kind, n in sorted(every.items(), key=lambda x: (-first[x[0]], -x[1])):
        print("%-32s first maps %5d, all %6d, maps %3d" % (kind, first[kind], n, where[kind]))


def receivers(maps, wanted):
    """who is sent an input: every connection counts once, by the class of the first object with that name"""
    kinds, where = collections.Counter(), set()
    for name, (_, entities) in maps.items():
        for o in (o for e in entities for o in e.out if o[2].lower() == wanted.lower()):
            target = o[1].lower()
            fits = (lambda n: n.startswith(target[:-1])) if target.endswith("*") else (lambda n: n == target)
            found = [e.kind for e in entities if e.name and fits(e.name)]
            kinds[next((k for k in found if k.startswith("npc_")), found[0] if found else "made during the game")] += 1
            where.add(name)
    print(wanted, sum(kinds.values()), "maps", len(where), dict(kinds.most_common()))


def transitions(maps):
    pairs = own = 0
    for name, (_, entities) in maps.items():
        marks = {e.name: e for e in entities if e.kind == "info_landmark"}
        for e in entities:
            if e.kind != "trigger_changelevel":
                continue
            to, mark = e.keys["map"].lower(), e.keys["landmark"].lower()
            if to == name:
                own += 1
                assert e.flags & 2, "a trigger to its own map must ignore touch"
                continue
            pairs += 1
            if to not in maps:
                print("  no map", name, to)
                continue
            there = maps[to][1]
            twin = [x for x in there if x.kind == "info_landmark" and x.name == mark]
            back = [x for x in there if x.kind == "trigger_changelevel" and x.keys["map"].lower() == name and x.keys["landmark"].lower() == mark]
            if mark not in marks or not twin:
                print("  no landmark", name, to, mark, "flags", e.flags)
                continue
            if not back:
                print("  no way back", name, to, mark)
            here = maps[name][0]
            box = struct.unpack_from("<6f", here.data, here.lumps[14][0] + 48 * int(e.keys["model"][1:]))
            shift = [b - a for a, b in zip(marks[mark].point(), twin[0].point())]
            if not e.flags & 2 and maps[to][0].version == 20 and maps[to][0].leaf([(a + b) / 2 + s for a, b, s in zip(box, box[3:], shift)])[1]:
                print("  arrives in a wall", name, to)
    print("triggers to another map %d, to its own map %d" % (pairs, own))


class Scenes:
    """scenes/scenes.image. See docs/behaviour/map-logic.md, section 6."""

    def __init__(self, game):
        self.data = d = game.read("scenes/scenes.image")
        _, _, count, strings, index = struct.unpack_from("<5I", d)
        self.text = [d[o : d.index(b"\0", o)].decode("latin1") for o in struct.unpack_from("<%dI" % strings, d, 20)]
        self.index = {struct.unpack_from("<I", d, index + 16 * i)[0]: struct.unpack_from("<3I", d, index + 16 * i + 4) for i in range(count)}
        empty = struct.pack("<H", self.text.index(""))
        self.mark = re.compile(rb"([\x09\x0e])(..)(....)\x00\x00\x80\xbf(..)" + re.escape(empty * 2) + rb"\x00\x08" + rb"\x00" * 10, re.S)

    def marks(self, path):
        """[(time, trigger number)], time of OnCompletion; None if there is no such scene"""
        entry = self.index.get(zlib.crc32(path.lower().replace("/", "\\").encode()))
        if entry is None:
            return None
        offset, length, summary = entry
        body = self.data[offset : offset + length]
        if body[:4] == b"LZMA":
            size = struct.unpack_from("<I", body, 4)[0]
            body = lzma.decompress(body[12:17] + struct.pack("<Q", size) + body[17:], lzma.FORMAT_ALONE)
        end, fired = struct.unpack_from("<I", self.data, summary)[0] / 1000, []
        for kind, _, start, value in self.mark.findall(body):
            start, value = struct.unpack("<f", start)[0], self.text[struct.unpack("<H", value)[0]]
            if kind == b"\x0e":
                end = start
            elif value.isdigit():
                fired.append((start, int(value)))
        return sorted(fired), end


def scenes(game, maps):
    data, used, missing, silent = Scenes(game), 0, 0, 0
    for _, entities in maps.values():
        for e in entities:
            if e.kind == "logic_choreographed_scene":
                found = data.marks(e.keys["scenefile"])
                if found is None:
                    missing += 1
                    continue
                wanted = {int(o[0][9:]) for o in e.out if re.fullmatch(r"OnTrigger\d+", o[0])}
                used += len(wanted)
                silent += bool(wanted - {n for _, n in found[0]})
    print("scene outputs in use %d, scenes without a mark for one of them %d, no such scene %d" % (used, silent, missing))


if __name__ == "__main__":
    g = Game(sys.argv[1])
    everything = load(g)
    print("maps", len(everything), "entities", sum(len(e) for _, e in everything.values()))
    if "classes" in sys.argv[2:]:
        classes(everything)
    for a in sys.argv[2:]:
        if a.startswith("input="):
            receivers(everything, a[6:])
    connections(everything)
    transitions(everything)
    scenes(g, everything)
