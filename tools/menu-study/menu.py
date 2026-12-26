"""What the files of a game say about its menu, chapters, keys and saves: repeats the numbers of docs/behaviour/menu-saves.md. Holds no game data.

python3 -P tools/menu-study/menu.py "<folder that holds hl2>" [game=hl2] [menu] [chapters] [pictures] [keys] [saves] [units] [widths]      4 seconds

game: the folder of another game next to hl2, such as game=episodic. Only its own files are read then, and none of its programs or saves.
"""
import collections
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", n) for n in ("model-study", "map-study")]
from check_maps import Entity  # noqa: E402
from draw import read_vtf  # noqa: E402
from gamefiles import Game  # noqa: E402

FONT = os.path.join(HERE, "../../assets/fonts/PTSansCaption-Bold.ttf")
# the way of the campaign where the names of the maps do not give it: d1_town_02 is entered again after 03
AFTER = {"d1_town_03": "d1_town_02"}
PARTS = "d1_trainstation d1_canals d1_eli d1_town d2_coast d2_prison d3_c17 d3_citadel d3_breen".split()
SAVERS = ("trigger_autosave", "logic_autosave", "player_loadsaved")


def open_game(root, folder):
    """all files of hl2, or only the own ones of the game in another folder"""
    if folder == "hl2":
        return Game(root)
    game = Game.__new__(Game)
    game.hl2, game.parts, game.index = os.path.join(root, folder), {}, {}
    for name in sorted(n for n in os.listdir(game.hl2) if n.endswith("_dir.vpk") and "sound" not in n):
        game._archive(name[: -len("_dir.vpk")])
    for kind in ("cfg", "resource", "scripts", "maps", "materials"):
        for place, _, names in os.walk(os.path.join(game.hl2, kind)):
            for n in names:
                full = os.path.join(place, n)
                game.index.setdefault(os.path.relpath(full, game.hl2).lower(), full)
    return game


def load(game):
    """{map: (None, its entities)}; only the text of the entities is read: some maps of other games are cut short"""
    out = {}
    for path in game.maps():
        d = game.read(path) or b""
        if d[:4] == b"VBSP":
            at, length = struct.unpack_from("<2i", d, 8)
            out[path[5:-4]] = None, [Entity(t) for t in re.findall(r"\{(.*?)\n\}", d[at : at + length].decode("latin1"), re.S)]
    return out


def text(game, path):
    d = game.read(path) or b""
    return (d.decode("utf-16", "ignore") if d[:2] == b"\xff\xfe" else d.decode("utf-8", "replace")).replace("\r", "")


def words(game, language):
    out = {}
    for path in sorted(p for p in game.index if re.fullmatch(r"resource/\w+_%s\.txt" % language, p) and "closecaption" not in p):
        for key, value in re.findall(r'"([^"\n]+)"\s+"((?:[^"\\]|\\.)*)"', text(game, path)):
            out.setdefault(key.lower(), value.replace('\\"', '"').strip())
    return out


def title(names, chapter):
    """the name of a chapter: the word before _chapter is another one in every game"""
    return next((v for k, v in names.items() if re.fullmatch(r"\w+?_chapter%s_title" % chapter, k)), None)


def chapters(game):
    """[(name after chapter, map)] in the order of the numbers, 9a after 9"""
    out = []
    for path in game.index:
        m = re.fullmatch(r"cfg/chapter(\d+)(\w*)\.cfg", path)
        start = re.search(r"^[^/\n]*\bmap\s+([^\s;]+)", text(game, path), re.M) if m else None
        if start:
            out.append(((int(m[1]), m[2]), m[1] + m[2], start[1].lower()))
    return [(name, start) for _, name, start in sorted(out)]


def entries(game):
    """[(place, name of the text, command, other keys)] of resource/gamemenu.res"""
    out = []
    for block in re.findall(r"\{([^{}]*)\}", text(game, "resource/gamemenu.res")):
        keys = dict((k.lower(), v) for k, v in re.findall(r'"([^"]+)"\s+"([^"]*)"', block))
        out.append((int(keys.pop("ingameorder", 0)), keys.pop("label", ""), keys.pop("command", ""), sorted(keys)))
    return sorted(out)


def menu(game, maps):
    english, russian = words(game, "english"), words(game, "russian")
    for place, label, command, rest in entries(game):
        print(place, command, "|", english.get(label[1:].lower()), "|", russian.get(label[1:].lower()), "|", " ".join(rest))


def tell_chapters(game, maps):
    english, russian = words(game, "english"), words(game, "russian")
    behind = dict(re.findall(r'(\w+)\s+"(\w+)"', text(game, "scripts/chapterbackgrounds.txt")))
    for name, start in chapters(game):
        given = []
        if start in maps:
            entities = maps[start][1]
            called = {o[1].lower() for e in entities for o in e.out if o[0].lower() == "onnewgame"}
            called |= {e.keys.get("entitytemplate", "").lower() for e in entities if e.kind == "env_entity_maker" and e.name in called}
            wanted = {v.lower() for e in entities if e.kind == "point_template" and e.name in called for k, v in e.keys.items() if re.fullmatch(r"template\d+", k)}
            given = [e.kind for e in entities if e.name in wanted and e.kind.startswith(("weapon_", "item_", "prop_vehicle"))]
        print(name, start, "" if start in maps else "NO MAP", behind.get(name), "|", title(english, name), "|", title(russian, name), "|", dict(collections.Counter(given)))


def pictures(game, maps):
    for path in sorted(p for p in game.index if re.match(r"materials/(console/(\w*background|loading|startup)|vgui/chapters/).*vtf$", p)):
        d = game.read(path)
        print(path[10:-4], "%d x %d" % struct.unpack_from("<2H", d, 16), end="\n" if "vgui" not in path else "")
        if "vgui" in path:
            w, h, colours = read_vtf(d)
            lit = [(i % w, i // w) for i, c in enumerate(colours) if max(c[:3]) > 24]
            print(", not black: columns %d to %d, rows %d to %d" % (*(f(x for x, _ in lit) for f in (min, max)), *(f(y for _, y in lit) for f in (min, max))))
    for name, (_, entities) in maps.items():
        if "background" in name:
            view = next((e for e in entities if e.kind == "point_viewcontrol"), None)
            songs = [e.keys["message"] for e in entities if e.kind == "ambient_generic" and re.search("music|song", e.name + e.keys.get("message", ""), re.I) and "message" in e.keys]
            started = [s for s in songs if any(o[2].lower() == "playsound" for e in entities for o in e.out for x in entities if x.name == o[1].lower() and x.keys.get("message") == s)]
            print(name, "camera", view and view.keys["origin"], "music", songs, "started by the map", started)


def keys(game, maps):
    for key, command in re.findall(r'^bind\s+"([^"]+)"\s+"([^"]+)"', text(game, "cfg/config_default.cfg"), re.M):
        print(key, "=", command)


def saves(game, maps):
    count, asked, sets = collections.Counter(), collections.Counter(), collections.Counter()
    for name, (_, entities) in maps.items():
        own = {e.name: e.kind for e in entities if e.kind in SAVERS and e.name}
        for e in entities:
            if e.kind in SAVERS:
                count[e.kind] += 1
                sets[e.kind, tuple(sorted((k, v) for k, v in e.keys.items() if k in ("newlevelunit", "minimumhitpoints", "minhitpointstocommit", "dangeroustimer", "loadtime") and v not in ("", "0")))] += 1
            for o in e.out:
                if o[1].lower() in own and o[2].lower() in ("save", "savedangerous", "reload"):
                    asked[o[2].lower(), e.kind.split("_")[0] if o[2].lower() == "reload" else "", o[3] if o[2].lower() == "savedangerous" else ""] += 1
    print(dict(count))
    for k, v in asked.most_common() + sets.most_common():
        print(" ", v, *k)
    delays = [float(o[4]) for n, (_, es) in maps.items() if n[:3] in ("d1_", "d2_", "d3_") and not n.endswith("camera") for e in es if e.kind == "logic_auto" for o in e.out if o[0].lower() in ("onmapspawn", "onmaptransition")]
    if delays:
        print("signals of the start of a map: %d, after half a second %d are out, after one second %d, the last after %g" % (len(delays), *(sum(d <= t for d in delays) for t in (0.5, 1)), max(delays)))
    things = {n: (len(es), sum(e.kind.startswith(("prop_physics", "func_physbox")) for e in es), sum(e.kind.startswith("npc_") for e in es)) for n, (_, es) in maps.items()}
    print("most entities, loose things, npc_ on a map:", [max((v[k], n) for n, v in things.items()) for k in range(3)])


def units(game, maps):
    """groups of maps that the game remembers together: worldspawn newunit 1 clears the earlier ones"""
    if "d1_trainstation_01" not in maps:  # shortcut: the order of maps is written down for hl2 only, elsewhere the marks alone
        print("newunit 1:", *sorted(n for n, (_, es) in maps.items() if es[0].keys.get("newunit") == "1"))
        return
    order = sorted((n for n in maps if re.match(r"d\d_", n) and not n.endswith("_camera")), key=lambda n: (next(k for k, p in enumerate(PARTS) if n.startswith(p)), AFTER.get(n, n), n))
    begins = {n for n in order if maps[n][1][0].keys.get("newunit") == "1"}
    unit, number = {}, 0
    for n in order:
        number += n in begins
        unit[n] = number
    groups = collections.defaultdict(list)
    for n in order:
        groups[unit[n]].append(n)
    for n in groups.values():
        print(len(n), "%s to %s" % (n[0], n[-1]))
    for n in order:
        for e in maps[n][1]:
            to = e.keys.get("map", "").lower()
            if e.kind == "trigger_changelevel" and to in unit and unit[to] < unit[n]:
                called = e.name and any(o[1].lower() == e.name and o[2].lower() == "changelevel" for x in maps[n][1] for o in x.out)
                if not e.flags & 2 or called:
                    print("  open way back into an earlier group:", n, "->", to)


def widths(line):
    """width of a line in the font of the engine for a letter height of 1"""
    d = open(FONT, "rb").read()
    tables = {d[12 + 16 * k : 16 + 16 * k]: struct.unpack_from(">I", d, 20 + 16 * k)[0] for k in range(struct.unpack_from(">H", d, 4)[0])}
    em, longs = struct.unpack_from(">H", d, tables[b"head"] + 18)[0], struct.unpack_from(">H", d, tables[b"hhea"] + 34)[0]
    at = tables[b"cmap"]
    sub = next(at + o for p, e, o in (struct.unpack_from(">HHI", d, at + 4 + 8 * k) for k in range(struct.unpack_from(">H", d, at + 2)[0])) if (p, e) == (3, 1))
    n = struct.unpack_from(">H", d, sub + 6)[0] // 2
    ends, starts, shifts, offsets = (struct.unpack_from(">%dH" % n, d, sub + 14 + 2 * n * k + 2 * bool(k)) for k in range(4))
    total = 0
    for c in map(ord, line):
        k = next(k for k in range(n) if c <= ends[k])
        glyph = 0
        if starts[k] <= c:
            where = sub + 16 + 6 * n + 2 * k + offsets[k] + 2 * (c - starts[k])
            glyph = (c + shifts[k]) % 65536 if not offsets[k] else (struct.unpack_from(">H", d, where)[0] + shifts[k]) % 65536
        total += struct.unpack_from(">H", d, tables[b"hmtx"] + 4 * min(glyph, longs - 1))[0]
    return total / em


def tell_widths(game, maps):
    for language in ("english", "russian"):
        own = words(game, language)
        lines = [own.get(label[1:].lower()) for _, label, _, rest in entries(game) if "onlywhenvrenabled" not in rest]
        lines += [title(own, n) for n, _ in chapters(game)]
        for line in sorted(filter(None, lines), key=widths)[-3:]:
            print(language, "%.1f heights:" % widths(line), line)


def self_check():
    assert widths("") == 0 and widths("WW") == 2 * widths("W") and 0.2 < widths("i") < widths("Ж") < 1.5


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    self_check()
    folder = next((a[5:] for a in sys.argv[2:] if a.startswith("game=")), "hl2")
    g = open_game(sys.argv[1], folder)
    every, parts = load(g), {"menu": menu, "chapters": tell_chapters, "pictures": pictures, "keys": keys, "saves": saves, "units": units, "widths": tell_widths}
    for part in [a for a in sys.argv[2:] if not a.startswith("game=")] or parts:
        print("==", part)
        parts[part](g, every)
