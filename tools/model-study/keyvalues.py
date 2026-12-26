"""How the text files of the games use KeyValues: counts for docs/formats/game-content.md, section 1. Holds no game data.

python3 -P tools/model-study/keyvalues.py "<folder that contains hl2>" [-v]      a few seconds; -v names files for rare things
python3 -P tools/model-study/keyvalues.py "<folder that contains hl2>" sounds    names that stand twice in the sound scripts of the episodes: sound.md, 6.1
"""
import collections
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gamefiles import Game, clean  # noqa: E402

FOLDERS = ["hl2", "platform", "episodic", "ep2", "lostcoast"]
KINDS = ("txt", "res", "vmt", "vdf", "gam", "vbf")
# A word stops at a space, a quote or a brace.
TOKEN = {escapes: re.compile(r'(?P<space>[\s\0]+)|(?P<comment>//[^\n]*)|(?P<brace>[{}])|"(?P<quoted>%s)"|(?P<open>")|(?P<word>[^\s\0"{}]+)' % (r'(?:\\.|[^"\\])*' if escapes else '[^"]*'), re.S)
         for escapes in (False, True)}
CONDITION = re.compile(r"\[\s*!?\s*\$[^\]]*\]$")


class Folder(Game):
    """All archives and loose files of one folder"""

    def __init__(self, path):
        self.hl2, self.parts, self.index = path, {}, {}
        for n in sorted(os.listdir(path)):
            if n.endswith("_dir.vpk"):
                self._archive(n[:-8])
        for folder, _, names in os.walk(path):
            for n in names:
                full = os.path.join(folder, n)
                self.index.setdefault(os.path.relpath(full, path).lower(), full)


def decode(d):
    """(text, kind of the bytes)"""
    if d[:2] == b"\xff\xfe":
        return d[2:].decode("utf-16-le", "replace"), "UTF-16 with a mark"
    if d[:3] == b"\xef\xbb\xbf":
        return d[3:].decode("utf-8", "replace"), "UTF-8 with a mark"
    if all(c < 128 for c in d):
        return d.decode("ascii"), "ASCII"
    try:
        return d.decode("utf-8"), "UTF-8 without a mark"
    except UnicodeDecodeError:
        return d.decode("latin1"), "neither ASCII nor UTF-8"


def read(text, escapes=False):
    """(tree, counts of what was met, mistake or None). The tree is a list of [name, value or list, is the name quoted, condition]."""
    c, pairs, stack, name, before, line = collections.Counter(), [], [], None, None, 1
    here, mistake, last_line, ended, wait = pairs, None, 0, None, ""
    for t in TOKEN[escapes].finditer(text):
        kind, value, start = t.lastgroup, t[t.lastgroup], line
        line += t[0].count("\n")
        if kind == "space":
            before = kind
            continue
        if kind == "comment":
            c["// after a space or at the start" if before in (None, "space") else "// right after a word, quote or brace"] += 1
            if value.count('"') % 2:
                c["// comment with an odd number of quotes"] += 1
            if re.search(r"[{}]", value):
                c["// comment with a brace"] += 1
            before = kind
            continue
        if before not in (None, "space", "comment") and kind != "comment":
            c["no space between %s and %s" % tuple({"quoted": "quoted", "word": "a bare word", "brace": "a brace"}.get(k, k) for k in (before, kind))] += 1
        before = kind
        if kind == "open":
            mistake = mistake or "a quote is not closed"
            break
        if kind == "brace" and value == "{":
            if name is None:
                mistake = mistake or "{ without a name"
                name = ("", start, True)
            c["{ on the line of the name" if start == name[1] else "{ on a later line"] += 1
            here.append([name[0], [], name[2], wait])
            wait = ""
            stack.append(here)
            here, name, ended = here[-1][1], None, None
        elif kind == "brace":
            if name is not None:
                mistake, name = mistake or "a name without a value before }", None
            if not stack:
                mistake = mistake or "} too many"
                continue
            here, ended = stack.pop(), None
            if not here[-1][1]:
                c["empty block"] += 1
        else:
            if kind == "word" and CONDITION.match(value):
                follows = re.match(r"(?:\s|//[^\n]*)*\{", text[t.end() :])
                where = "after a value" if name is None and ended == start else "between a name and {" if name and follows else "between a name and a value" if name else "alone"
                c["condition %s: %s" % (where, value)] += 1
                if name is None and here:
                    here[-1][3] = value
                else:
                    wait = value
                continue
            if kind == "word":
                c["bare word with //"] += "//" in value
                c["bare word that starts with /"] += value[0] == "/"
                c["bare word with a backslash"] += "\\" in value
                c["bare word that starts with #"] += value[0] == "#"
            else:
                c["quoted: line break inside"] += "\n" in value
                c["quoted: empty"] += not value
                c["quoted: // inside"] += "//" in value
                c["quoted: { or } inside"] += bool(re.search("[{}]", value))
                for mark in re.findall(r"\\(.?)", value, re.S):
                    c["quoted: in a %s backslash and " % ("name" if name is None else "value") + ({"n": "n", "t": "t", "\\": "backslash", '"': "quote", "": "the end of the word"}.get(mark, "another sign"))] += 1
            if name is None:
                name = value, start, kind == "quoted"
                if start == last_line and ended == start:
                    c["second pair on a line"] += 1
            else:
                c["pair: %s name, %s value" % ("quoted" if name[2] else "bare", "quoted" if kind == "quoted" else "bare")] += 1
                c["pair: value on another line than its name"] += start != name[1]
                here.append([name[0], value, name[2], ""])
                name, last_line, ended = None, line, line
    if name is not None:
        mistake = mistake or "a name without a value at the end"
    if stack:
        mistake = mistake or "} is missing at the end"
    return pairs, c, mistake


def blocks(tree, depth=1):
    for name, value, *_ in tree:
        if isinstance(value, list):
            yield name, value, depth
            yield from blocks(value, depth + 1)


def glued(c):
    """Words that touch without a space: a sign that a quote was taken for the wrong one"""
    return sum(n for name, n in c.items() if name.startswith("no space between") and "brace" not in name)


def kind_of(path, d):
    """What sort of text it is"""
    if path.endswith(".txt"):
        return "words for the player, UTF-16 .txt" if d[:2] == b"\xff\xfe" else "other .txt"
    return "." + path.rsplit(".", 1)[-1]


def sounds(root):
    """Of two entries with one name: which file comes first in the manifest, and in what they differ"""
    folders = {f: Folder(os.path.join(root, f)) for f in ("hl2", "episodic", "ep2")}
    for game, order in ("hl2", ["hl2"]), ("episodic", ["episodic", "hl2"]), ("ep2", ["ep2", "episodic", "hl2"]):
        find = lambda path: next(((f, d) for f in order if (d := folders[f].read(path))), (None, b""))
        found = collections.defaultdict(list)
        for number, path in enumerate(p for _, inside, *_ in read(decode(find("scripts/game_sounds_manifest.txt")[1])[0])[0] if isinstance(inside, list) for _, p, *_ in inside):
            folder, d = find(clean(path))
            for name, inside, *_ in read(decode(d)[0])[0]:
                if isinstance(inside, list):
                    found[name.lower()].append((number, folder, path, {k.lower(): v for k, v, *_ in inside if isinstance(v, str)}))
        twice = {n: v for n, v in found.items() if len(v) > 1}
        print("%s: %d names, %d of them twice" % (game, len(found), len(twice)))
        for name, entries in sorted(twice.items()):
            print("  %-32s %s" % (name, " | ".join("%d %s %s: %s" % (i, f, p.split("/")[-1], " ".join("%s %s" % (k, keys.get(k)) for k in ("volume", "pitch", "soundlevel"))) for i, f, p, keys in entries)))


def main(root, wordy):
    total, files, examples, seen = collections.Counter(), collections.Counter(), collections.defaultdict(list), set()
    readings, include, twins, paths = (collections.Counter() for _ in range(4))
    for folder in FOLDERS:
        if not os.path.isdir(os.path.join(root, folder)):
            continue
        game = Folder(os.path.join(root, folder))
        for path in sorted(game.index):
            if path.rsplit(".", 1)[-1] not in KINDS:
                continue
            d = game.read(path)
            if d in seen or not d:
                continue
            seen.add(d)
            text, bytes_ = decode(d)
            kind = kind_of(path, d)
            plain, escaped = read(text), read(text, True)
            better = [(bool(r[2]), glued(r[1])) for r in (plain, escaped)]
            tree, c, mistake = escaped if better[1] < better[0] else plain
            top = [v for v in tree if isinstance(v[1], list)]
            for word in re.findall(r'(?im)^\s*"?(#\s*(?:include|base))\b', text):
                include[word.lower(), kind] += 1
            # Lists of words and tables are texts too: a KeyValues file has a block and hardly a stray word on the top.
            if not top or len(tree) - len(top) > 3 or mistake and kind == "other .txt":
                files["not KeyValues: " + kind] += 1
                examples["not KeyValues: " + (mistake or "words on the top")].append(folder + "/" + path)
                continue
            files["KeyValues: " + kind] += 1
            use = "\\\"" in text
            readings[kind, "no \\\" in the file" if not use else "\\\" must be an escape" if better[1] < better[0] else "\\\" must end the word" if better[0] < better[1] else "either way"] += 1
            if use:
                examples["%s: %s" % (kind, "escape" if better[1] < better[0] else "end of the word" if better[0] < better[1] else "either")].append(folder + "/" + path)
            c["bytes: " + bytes_] += 1
            c["NUL in the text"] += "\0" in text.rstrip("\0")
            c["mistake: %s" % mistake] += bool(mistake)
            c["several blocks on the top"] += len(top) > 1
            c["pairs on the top beside blocks: " + ", ".join(sorted({v[0].lower() for v in tree if not isinstance(v[1], list)}))] += len(tree) > len(top)
            for name, inside, depth in blocks(tree):
                names = [(v[0].lower(), isinstance(v[1], list)) for v in inside]
                c["block with a repeated name"] += len(set(names)) < len(names)
                c["block with a repeated name in another case"] += len({v[0] for v in inside}) > len({v[0].lower() for v in inside})
                c["name is both a pair and a block"] += len({n for n, _ in names}) < len(set(names))
                total["depth"] = max(total["depth"], depth)
                if kind.startswith("words"):
                    continue
                same = collections.defaultdict(list)
                for v in inside:
                    same[v[0].lower()].append(v[3] or "none")
                    if kind == ".vmt" and isinstance(v[1], str) and "\\" in v[1]:
                        found = any("materials/" + clean(v[1]) + end in game.index for end in ("", ".vtf", ".vmt"))
                        paths["with \\n or \\t" if re.search(r"\\[nt]", v[1]) else "without them", "found as written" if found else "not found"] += 1
                for conditions in same.values():
                    if any(x != "none" for x in conditions):
                        twins[" ".join(conditions)] += 1
            c = +c
            for name in c:
                key = name + (" (words for the player)" if name.startswith("quoted: ") and kind.startswith("words") else "")
                total[key] += c[name]
                files["files with " + key] += 1
                examples[key].append(folder + "/" + path)
    for name, count in sorted(files.items()):
        if not name.startswith("files with "):
            print("%-90s %7d" % (name, count))
    for (kind, how), count in sorted(readings.items()):
        print("%-90s %7d" % ("%s: %s" % (kind, how), count))
    print("lines with #include or #base:", dict(include))
    print("paths with \\ in materials:", dict(paths))
    print("conditions of one name in one block, in order:", ", ".join("%s: %d" % x for x in twins.most_common()))
    print("%-90s %7s %7s" % ("", "times", "files"))
    for name, count in sorted(total.items()):
        print("%-90s %7d %7d" % (name[:90], count, files["files with " + name]))
    if wordy:
        for name, where in sorted(examples.items()):
            if len(where) <= 14 or name.startswith("not"):
                print(name[:90], where[:200])


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    sounds(sys.argv[1]) if "sounds" in sys.argv else main(sys.argv[1], "-v" in sys.argv)
