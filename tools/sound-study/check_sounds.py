"""Repeats the counts of docs/formats/sound.md and docs/behaviour/sound.md on an installed game. Holds no game data.

python3 tools/sound-study/check_sounds.py <game folder> [files scripts sentences surfaces hits scapes maps floors adpcm]      adpcm takes up to two minutes
"""
import collections
import lzma
import math
import os
import re
import statistics
import struct
import sys
import zlib

TOOLS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path[:0] = [os.path.join(TOOLS, "model-study"), os.path.join(TOOLS, "map-study")]
import gamefiles  # noqa: E402
import check_maps  # noqa: E402

gamefiles.ARCHIVES.insert(0, "hl2_sound_vo_english")
Count = collections.Counter
PREFIX = "*#@><^)}$!?"
ATTENUATION = {50: 3.9, 55: 3.0, 60: 2.0, 65: 1.5, 66: 1.25, 70: 1.0, 75: 0.8, 80: 0.7, 85: 0.6, 90: 0.5, 100: 0.4, 140: 0.2}
WORDS = {"NONE": 0, "IDLE": 60, "TALKING": 60, "STATIC": 66, "NORM": 75, "GUNFIRE": 140}
ADAPT = [230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230]


def parse(text):
    """KeyValues as [(key, value or list)]; braces that do not match raise an error"""
    root = []
    stack, key = [root], None
    for word in re.finditer(r'"([^"]*)"|//[^\n]*|([{}])|([^\s{}"]+)', text):
        quoted, brace, bare = word.groups()
        if word[0].startswith("//"):
            continue
        if brace == "{":
            stack[-1].append((key, []))
            stack.append(stack[-1][-1][1])
            key = None
        elif brace:
            stack.pop()
            assert key is None and stack
        elif key is None:
            key = quoted or bare or ""
        else:
            stack[-1].append((key, quoted or bare or ""))
            key = None
    assert len(stack) == 1 and key is None
    return root


def keys(body):
    return {k.lower(): v for k, v in reversed(body)}


def script(game, path):
    return parse(game.read(path).decode("latin1"))


def listed(game, manifest):
    return [entry for _, path in script(game, manifest)[0][1] for entry in script(game, path)]


def chunks(d):
    at = 12
    while at + 8 <= len(d):
        name, size = d[at : at + 4], struct.unpack_from("<I", d, at + 4)[0]
        assert at + 8 + size <= len(d)
        yield name, d[at + 8 : at + 8 + size]
        at += 8 + size + (size & 1)


def loop(d):
    """First sample of the loop, None for a sound that plays once"""
    if d[:4] != b"RIFF":  # MP3 has no loop mark
        return None
    found = dict(reversed(list(chunks(d))))
    if len(found.get(b"smpl", b"")) >= 60:
        return struct.unpack_from("<I", found[b"smpl"], 44)[0]
    if b"cue " in found:
        return struct.unpack_from("<I", found[b"cue "], 24)[0]
    return None


def path(wave):
    return "sound/" + wave.lstrip(PREFIX).replace("\\", "/").lower()


def waves(body):
    out = []
    for k, v in body:
        out += [w for _, w in v] if k.lower() == "rndwave" else [v] if k.lower() == "wave" else []
    return out


class Sounds:
    def __init__(self, game):
        self.game = game
        self.entries = {n.lower(): keys(b) | {"wave list": waves(b)} for n, b in listed(game, "scripts/game_sounds_manifest.txt")}

    def files(self, wave):
        p = path(wave)
        return [q for q in ([p.replace("$gender", s) for s in ("male", "female")] if "$gender" in p else [p]) if q in self.game.index]

    def state(self, name):
        """What a name from a map or a surface leads to"""
        entry = self.entries.get(name.lower())
        if entry:
            found = [bool(self.files(w)) for w in entry["wave list"]]
            return "entry" if all(found) else "entry, some files" if any(found) else "entry without files"
        if name.lower().endswith((".wav", ".mp3")):
            return "file" if self.files(name) else "file is missing"
        return "sentence" if name.startswith("!") else "unknown name"


def level(entry):
    word = entry["soundlevel"].upper().replace("SNDLVL_", "").replace("DB", "")
    return WORDS[word] if word in WORDS else int(word)


def decode_step(d):
    """MS ADPCM: median jump between blocks and median step inside; they are alike if the decoder is right"""
    part = dict(reversed(list(chunks(d))))
    head, body = part[b"fmt "], part[b"data"]
    _, ch, _, _, align, _, _, per_block, sets = struct.unpack_from("<HHIIHHHHH", head)
    table = struct.unpack_from("<%dh" % (2 * sets), head, 22)
    assert len(body) % align == 0 and per_block == (align - 7 * ch) * 2 // ch + 2
    before, jumps, steps = None, [], []
    for at in range(0, min(len(body), 60 * align), align):
        block = body[at : at + align]
        assert max(block[:ch]) < sets
        delta, new, old = ([*struct.unpack_from("<%dh" % ch, block, k * ch)] for k in (1, 3, 5))
        if before:
            jumps += [abs(2 * before[1][c] - before[0][c] - old[c]) for c in range(ch)]
            steps += [abs(new[c] - old[c]) for c in range(ch)]
        for i, nibble in enumerate(n for byte in block[7 * ch :] for n in (byte >> 4, byte & 15)):
            c = i % ch
            k = 2 * block[c]
            value = (new[c] * table[k] + old[c] * table[k + 1]) // 256 + delta[c] * (nibble - 16 * (nibble > 7))
            delta[c] = max(16, delta[c] * ADAPT[nibble] // 256)
            old[c], new[c] = new[c], max(-32768, min(32767, value))
        before = old, new
    return statistics.median(jumps), statistics.median(steps)


def joints(game):
    """MS ADPCM: (pair of factors, step, second sample, first sample, codes, first two samples of the next block) of every block and channel"""
    out = []
    for path in sorted(p for p in game.index if p.endswith(".wav")):
        part = dict(reversed(list(chunks(game.read(path)))))
        head, body = part[b"fmt "], part[b"data"]
        if struct.unpack_from("<H", head)[0] != 2:
            continue
        ch, align, sets = struct.unpack_from("<H", head, 2)[0], *struct.unpack_from("<H6xH", head, 12)
        pairs = [struct.unpack_from("<2h", head, 22 + 4 * k) for k in range(sets)]
        before = None
        for at in range(0, len(body) - align + 1, align):
            block = body[at : at + align]
            step, new, old = (struct.unpack_from("<%dh" % ch, block, k * ch) for k in (1, 3, 5))
            codes = [n for byte in block[7 * ch :] for n in (byte >> 4, byte & 15)]
            if before:
                out += [(*before[c], old[c], new[c]) for c in range(ch)]
            before = [(pairs[block[c]], step[c], new[c], old[c], codes[c::ch]) for c in range(ch)]
    return out


def misfit(table, least, joint):
    """how far the decoded end of a block is from the exact begin of the next one, against the pace of the sound there"""
    (first, second), step, new, old, codes, then, after = joint
    for code in codes:
        new, old = max(-32768, min(32767, (new * first + old * second >> 8) + step * (code - 16 if code > 7 else code))), new
        step = max(least, step * table[code] >> 8)
    return math.log1p(abs(2 * new - old - then) / (16 + abs(after - then)))


def adpcm(game, _):
    """The table of the step out of the files alone: docs/formats/sound.md, 3. Known: the rule `step = step * number / 256, not below the least`"""
    all_of_them = joints(game)
    least = min(j[1] for j in all_of_them)
    print("  %d joints; the least step in the heads of blocks is %d, %d times" % (len(all_of_them), least, sum(j[1] == least for j in all_of_them)))
    size = [min(v, 16 - v) for v in range(16)]      # the size of a code; that both signs are alike is checked at the end
    whole = lambda sizes: [sizes[0] if size[v] < 4 else sizes[min(size[v] - 3, len(sizes) - 1)] for v in range(16)]
    known = [()]
    for most in range(4, 9):      # blocks whose largest code is 4 tell the numbers of 0 to 3 and of 4, those with 5 the number of 5, and so on
        some = [j for j in all_of_them if max(size[v] for v in j[4]) == most]
        some = sorted(some, key=lambda j: (len(j[4]), -sum(size[v] == most for v in j[4])))[:30]

        def search(tries):
            """the tries that fit about as well as the best one, best first"""
            found, best = [], 9e9
            for sizes in tries:
                table, total = whole(sizes), 0.0
                for j in some:
                    total += misfit(table, least, j)
                    if total > best * 1.15 + 0.3:
                        break
                else:
                    found.append((total, sizes))
                    best = min(best, total)
            return [sizes for total, sizes in sorted(found) if total <= best * 1.15 + 0.3][:12]

        if most == 4:      # a step of 16 does not tell numbers apart that differ by less than 16: first in strides
            rough = search((a, b) for b in range(256, 1024, 16) for a in range(128, 256))
            known = search((a, b + k) for a, b in rough for k in range(16))
        else:
            known = search((*sizes, number) for sizes in known for number in range(sizes[-1], 1025))
        print("  codes up to %d, %d blocks: %s, as good: %d" % (most, len(some), known[0], len(known)))
    every = all_of_them[:: len(all_of_them) // 300]
    cost = lambda table: sum(misfit(table, least, j) for j in every) / len(every)
    known.sort(key=lambda sizes: cost(whole(sizes)))
    print("  the best of them on %d blocks of every kind: %s" % (len(every), known[0]))
    assert whole(known[0]) == ADAPT
    right = cost(ADAPT)
    worse = [min(cost([n + by * (v == code) for v, n in enumerate(ADAPT)]) for by in (-1, 1)) / right for code in range(16)]
    print("  one number changed by 1, each of 16 alone: the misfit grows %.2f to %.2f times" % (min(worse), max(worse)))
    assert min(worse) > 1


def files(game, _):
    kinds, extra, loops, wrong, odd = Count(), Count(), Count(), 0, 0
    for p in game.index:
        if p.endswith(".wav"):
            d = game.read(p)
            found = list(chunks(d))
            assert d[:4] == b"RIFF" and d[8:12] == b"WAVE" and found[0][0] == b"fmt "
            kind, ch, rate, _, align, bits = struct.unpack_from("<HHIIHH", found[0][1])
            size = next(len(b) for n, b in found if n == b"data")
            kinds[{1: "PCM", 2: "MS ADPCM"}[kind], rate, bits, ch] += 1
            wrong += kind == 1 and align != ch * bits // 8
            odd += struct.unpack_from("<I", d, 4)[0] + 8 != len(d)
            extra.update({n for n, _ in found})
            start = loop(d)
            names = {n for n, _ in found}
            by = "smpl" if any(n == b"smpl" and len(b) >= 60 for n, b in found) else "cue" if b"cue " in names else None
            if by:
                loops[by, "from 0" if start == 0 else "from inside"] += 1
                assert kind != 1 or start < size // (ch * bits // 8)
            if kind == 2:
                print("  ADPCM jump between blocks %d, step inside %d, loop %s" % (*decode_step(d), start))
        elif p.endswith(".mp3"):
            kinds["MP3"] += 1
    print("sound files", sum(kinds.values()))
    for k, n in kinds.most_common():
        print("  %5d %s" % (n, k))
    print("chunks", dict(extra), "\nloops", dict(loops), "\nwrong block size", wrong, "file size differs from the header", odd)


def scripts(game, sounds):
    absent, entry_state, prefix, refs, sizes = Count(), Count(), Count(), Count(), Count()
    stereo = Count()
    for name, e in sounds.entries.items():
        absent.update(k for k in ("channel", "volume", "pitch", "soundlevel") if k not in e)
        entry_state[sounds.state(name)] += 1
        sizes[len(e["wave list"])] += 1
        level(e)
        for w in e["wave list"]:
            mark = w[: len(w) - len(w.lstrip(PREFIX))]
            prefix[mark] += 1
            here = sounds.files(w)
            refs["found" if here else "missing"] += 1
            for f in here[:1]:
                if set(mark) & set("^<>") and f.endswith(".wav"):
                    stereo[mark, struct.unpack_from("<H", next(chunks(game.read(f)))[1], 2)[0]] += 1
    print("entries", len(sounds.entries), dict(entry_state), "\nabsent keys", dict(absent), "\nprefixes", dict(prefix), "\nfile names", dict(refs))
    print("channels of files with ^ < >", dict(stereo), "\nfiles per entry", sorted(sizes.items()))


def sentences(game, sounds):
    """scripts/sentences.txt: docs/formats/sound.md, 6.6"""
    lines = [line.strip() for line in game.read("scripts/sentences.txt").decode("latin1").splitlines()]
    lines = [line.split(None, 1) for line in lines if line and not line.startswith("//")]
    groups, letters, words, lost = collections.defaultdict(list), collections.Counter(), 0, collections.Counter()
    for name, body in lines:
        groups[re.sub("[0-9]+$", "", name)].append(int(re.search("[0-9]*$", name)[0] or -1))
    for name, body in lines:
        body = re.sub(r"\{[^}]*\}", "", body)
        folder = re.match(r"[\w/-]+/", body)
        letters.update(w[0] for part in re.findall(r"\(([^)]*)\)", body) for w in part.split())
        if name.startswith("V_"):
            continue
        lost["without a folder"] += not folder
        for word in re.sub(r"\([^)]*\)", " ", body[folder.end() if folder else 0 :]).split():
            word = word.rstrip(",.!]").lower()
            if folder and word and not word.startswith("v_"):
                words += 1
                lost["words of " + name.split("_")[0]] += "sound/%s%s.wav" % (folder[0], word) not in game.index
    print("sentences %d, groups %d, signs in brackets %s, words %d, lost %s" % (len(lines), len(groups), dict(letters), words, dict(lost)))
    print("groups of soldiers %d, of the police %d" % tuple(sum(g.startswith(p) for g in groups) for p in ("COMBINE_", "METROPOLICE_")))
    for name in "npc_combine.sentenceparameters", "npc_metropolice.sentenceparameters":
        print(name, {k: v for k, v in sounds.entries[name].items() if k in ("soundlevel", "pitch", "volume", "channel")})
    assert len(lines) == 864 and set(letters) == {"v", "p", "e"} and all(sorted(n) == list(range(len(n))) for g, n in groups.items() if g.startswith("COMBINE_"))


def surface_table(game):
    raw, full = {n.lower(): b for n, b in listed(game, "scripts/surfaceproperties_manifest.txt")}, {}

    def read(name):
        if name not in full:
            body = raw[name]
            base = next((v.lower() for k, v in body if k.lower() == "base"), "default")
            full[name] = ({} if name == "default" else dict(read(base))) | {k.lower(): v for k, v in body if k.lower() != "base"}
        return full[name]

    for n in raw:
        read(n)
    return full


def surfaces(game, sounds):
    table, state = surface_table(game), Count()
    for name, body in table.items():
        for key in ("stepleft", "stepright", "impacthard", "impactsoft", "break"):
            state[key, sounds.state(body[key]) if key in body else "none"] += 1
    print("surfaces", len(table), dict(state))
    print("same step as default:", [n for n, b in table.items() if b["stepleft"].lower() == "default.stepleft"])


def hits(game, sounds):
    """What picks the sound of a blow and of a scrape, and which scrapes go round"""
    table = surface_table(game)
    for key in ("impacthardthreshold", "scraperoughthreshold", "audiohardnessfactor", "audioroughnessfactor", "audiohardminvelocity"):
        print(key, sorted(Count(b.get(key, "none") for b in table.values()).items()))
    assert {b["impacthardthreshold"] for b in table.values()} == {b["scraperoughthreshold"] for b in table.values()} == {"0.5"}
    assert float(table["player"]["audiohardnessfactor"]) == float(table["player"]["audioroughnessfactor"]) == 0
    print("break:", sum("break" in b for b in table.values()))
    for key in ("impacthard", "impactsoft", "scraperough", "scrapesmooth"):
        names = {b[key].lower() for b in table.values()}
        round_ = sum(any(loop(game.read(f)) is not None for w in sounds.entries[n]["wave list"] for f in sounds.files(w)) for n in names)
        print("%-12s %d entries, %d go round, volume %s, dB %s" % (key, len(names), round_, sorted({sounds.entries[n]["volume"] for n in names}), Count(level(sounds.entries[n]) for n in names).most_common(3)))


def scape_table(game):
    return {n.lower(): b for n, b in listed(game, "scripts/soundscapes_manifest.txt")}


def places(table, name, override=None):
    """Numbers of the places a soundscape needs, and how deep it is nested"""
    need, depth = set(), 0
    for kind, body in table[name]:
        if not isinstance(body, list):
            continue
        b = keys(body)
        if kind.lower() == "playsoundscape":
            inner = b["name"].lower()
            if inner in table:
                more, below = places(table, inner, b.get("positionoverride", override))
                need |= more
                depth = max(depth, below + 1)
        elif b.get("position", "random") != "random":
            need.add(int(override if override is not None else b["position"]))
    return need, depth


def scapes(game, sounds):
    table, count, state = scape_table(game), Count(), Count()
    for body in table.values():
        for kind, b in body:
            count[kind.lower()] += 1
            if isinstance(b, list):
                state.update((kind.lower(), bool(sounds.files(w))) for w in waves(b))
                if kind.lower() == "playlooping":
                    f = sounds.files(keys(b)["wave"])[0]
                    state["looping file has a loop" if loop(game.read(f)) is not None else "looping file has none"] += 1
    print("soundscapes", len(table), dict(count), dict(state), "deepest nesting", max(places(table, n)[1] for n in table))


SOUND_KEYS = {
    "ambient_generic": ["message"], "func_rotating": ["message"], "func_door": ["noise1", "noise2", "locked_sound"],
    "func_door_rotating": ["noise1", "noise2", "locked_sound"], "func_tracktrain": ["movesound", "stopsound", "startsound"],
    "func_movelinear": ["startsound", "stopsound"], "func_button": ["sounds", "locked_sound"], "momentary_rot_button": ["sounds"],
    "prop_door_rotating": ["soundopen", "soundclose", "soundmove", "soundlocked", "soundunlocked", "soundopenoverride", "soundcloseoverride",
                           "soundmoveoverride", "soundlockedoverride", "soundunlockedoverride"]}


def maps(game, sounds):
    table, state, first = scape_table(game), Count(), Count()
    ambient, scape, channel, lost, moving = Count(), Count(), Count(), set(), Count()
    inputs = Count()

    def loops(name):
        e = sounds.entries.get(name.lower())
        f = [x for w in (e["wave list"] if e else [name]) for x in sounds.files(w)]
        return "no file" if not f else "mp3" if f[0].endswith(".mp3") else "loop" if loop(game.read(f[0])) is not None else "once"

    for map_name, (_, entities) in check_maps.load(game).items():
        names = {e.name for e in entities}
        generic = {e.name for e in entities if e.kind == "ambient_generic"}
        for e in entities:
            inputs.update(o[2].lower() for o in e.out if o[1].lower() in generic)
            for key in SOUND_KEYS.get(e.kind, ()):
                value = e.keys.get(key, "")
                if "button" in e.kind and value.isdigit() and value != "0":
                    value = "Buttons.snd" + value
                if value in ("", "0"):
                    continue
                s = sounds.state(value)
                state[e.kind, s] += 1
                first[e.kind, s] += map_name in check_maps.FIRST
                if s not in ("entry", "file", "sentence") and map_name in check_maps.FIRST:
                    lost.add((map_name, e.kind, key, value, s))
                if key in ("noise1", "movesound"):
                    moving[key, loops(value)] += 1
            if e.kind in ("func_door", "func_door_rotating") and all(e.keys.get(k, "").lower() in sounds.entries for k in ("noise1", "noise2")):
                a, b = (sounds.entries[e.keys[k].lower()].get("channel") for k in ("noise1", "noise2"))
                channel["move and stop on one channel" if a == b else "on different"] += 1
            if e.kind == "ambient_generic":
                entry = sounds.entries.get(e.keys["message"].lower())
                ambient["flag 32" if e.flags & 32 else "no flag 32", "flag 16" if e.flags & 16 else "at start", loops(e.keys["message"])] += 1
            if e.kind == "env_soundscape":
                name = e.keys["soundscape"].lower()
                scape["known" if name in table else "unknown"] += 1
                for n in places(table, name)[0] if name in table else ():
                    target = e.keys.get("position%d" % n, "").lower()
                    scape["place found" if target in names - {""} else "place not named" if not target else "place lost"] += 1
    for k in sorted(state):
        print("  %-24s %-22s all %5d first maps %4d" % (*k, state[k], first[k]))
    print("not found on the first maps:", *sorted(lost), sep="\n  ")
    print("inputs of ambient_generic", dict(inputs))
    print("ambient_generic", *sorted(ambient.items()), sep="\n  ")
    print("moving parts", dict(moving), "\nchannels", dict(channel), "\nenv_soundscape", dict(scape))


HIDDEN = 0x2 | 0x4 | 0x8 | 0x40 | 0x80  # sky, water, trigger, nodraw
NOT_SOLID = ("trigger_", "func_areaportal", "func_illusionary", "func_dust", "func_precip", "func_smoke", "func_occluder", "func_ladder", "func_useable", "env_")


def lump(m, i):
    start, length = m.lumps[i][:2]
    d = m.data[start : start + length]
    if d[:4] == b"LZMA":
        d = lzma.decompress(d[12:17] + struct.pack("<Q", struct.unpack_from("<I", d, 4)[0]) + d[17:], lzma.FORMAT_ALONE)
    return d


def surface_of(game, m, packed, name, depth=0):
    """$surfaceprop of a material; "" without the key, None without the material"""
    p = "materials/" + gamefiles.clean(name)
    p += "" if p.endswith(".vmt") else ".vmt"
    if p in packed:
        method, _, _, size, at = packed[p]
        assert method == 0
        d = m.data[at : at + size]
    else:
        d = game.read(p)
    if d is None or depth > 16:
        return None
    t = d.decode("latin1")
    found = re.search(r'^\s*"?\$surfaceprop"?\s+"?([^"\s]+)', t, re.M | re.I)
    if found:
        return found[1].lower()
    include = re.search(r'"?include"?\s+"?materials/([^"\s]+)', t.replace("\\", "/"), re.I)
    return surface_of(game, m, packed, include[1], depth + 1) if include else ""


def floors(game, _):
    table, state, area, ground, second = surface_table(game), Count(), Count(), Count(), Count()
    for map_name, (m, entities) in check_maps.load(game).items():
        packed = {gamefiles.clean(k): v for k, v in m.packed().items()}
        planes, texdata, texinfo, faces, models, text, offsets = (lump(m, i) for i in (1, 2, 6, 7, 14, 43, 44))
        kinds = {int(e.keys["model"][1:]): e.kind for e in entities if e.keys.get("model", "").startswith("*")}
        known = {}
        for i in range(len(models) // 48):
            if kinds.get(i, "").startswith(NOT_SOLID):
                continue
            start, count = struct.unpack_from("<2i", models, 48 * i + 40)
            for at in range(56 * start, 56 * (start + count), 56):
                plane, info, disp = struct.unpack_from("<H8xhh", faces, at)
                flags, data = struct.unpack_from("<2i", texinfo, 72 * info + 64)
                if disp < 0 and (struct.unpack_from("<f", planes, 20 * plane + 8)[0] < 0.7 or flags & HIDDEN):
                    continue
                if data not in known:
                    o = struct.unpack_from("<i", offsets, 4 * struct.unpack_from("<i", texdata, 32 * data + 12)[0])[0]
                    name = text[o : text.index(b"\0", o)].decode("latin1")
                    known[data] = name.lower(), surface_of(game, m, packed, name)
                name, surface = known[data]
                if name.startswith("tools/"):
                    continue
                kind = "no material" if surface is None else "no key" if not surface else "known" if surface in table else "unknown " + surface
                if disp >= 0:
                    ground[kind] += 1
                else:
                    state[kind, map_name in check_maps.FIRST] += 1
                    area[surface or kind] += struct.unpack_from("<f", faces, at + 24)[0]
    print("walkable drawn faces (kind, on the first maps):", dict(state), "\nterrain:", dict(ground))
    print("share of the area, %:", {k: round(100 * v / sum(area.values()), 1) for k, v in area.most_common(12)})


if __name__ == "__main__":
    g = gamefiles.Game(sys.argv[1])
    loaded = Sounds(g)
    for part in sys.argv[2:] or ["files", "scripts", "sentences", "surfaces", "hits", "scapes", "maps", "floors"]:
        print("==", part)
        {"files": files, "scripts": scripts, "sentences": sentences, "surfaces": surfaces, "hits": hits, "scapes": scapes, "maps": maps, "floors": floors, "adpcm": adpcm}[part](g, loaded)
