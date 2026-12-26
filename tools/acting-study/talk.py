"""Rules of speech, scripts/talker: what each person of the first maps says if the player presses the use key. docs/behaviour/talk.md. Holds no game data.

python3 -P tools/acting-study/talk.py "<folder that holds hl2>" [map ...]      10 seconds
python3 -P tools/acting-study/talk.py "<folder that holds hl2>" speakers       every env_speaker: who says it, the longest words, the pause
"""
import collections
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "map-study"), os.path.join(HERE, "..", "model-study")]
from check_maps import Game, load  # noqa: E402
from scenes import acts, key, read_all  # noqa: E402

FIRST = ["d1_trainstation_0%d" % i for i in range(1, 7)] + ["d1_canals_01"]
STATES = dict(none=0, idle=1, alert=2, combat=3, scripted=4, playdead=5, dead=6)
MARKS = "matchonce rescenedelay respeakdelay applycontext applycontexttoworld".split()


class Rules:
    def __init__(self, game, first="talker/response_rules.txt"):
        self.game, self.files, self.tests, self.answers, self.rules = game, [], {}, {}, {}
        self.read(first)

    def read(self, name):
        path = "scripts/" + name.lower().replace("\\", "/")
        if path in self.files:
            return
        self.files.append(path)
        text = re.sub(r"//[^\n]*", "", self.game.read(path).decode("latin1"))
        lines = [[a if q else b for a, q, b in ((m[1], m[1] is not None, m[0]) for m in re.finditer(r'"([^"]*)"|[{}]|[^\s{}"]+', line))] for line in text.split("\n")]
        words = [line for line in lines if line]
        while words:
            kind, *rest = words.pop(0)
            kind = kind.lower()
            if kind == "#include":
                self.read(rest[0])
            elif kind == "criterion":
                self.tests[rest[0].lower()] = rest[1:]
            else:  # enumeration, response, rule: a body in braces, or a response in one line
                body = []
                if "{" in rest or words and words[0][0] == "{":
                    if "{" not in rest:
                        rest += words.pop(0)
                    inner = rest[rest.index("{") + 1 :]
                    while "}" not in inner:
                        body += [inner] if inner else []
                        inner = words.pop(0)
                    body += [inner[: inner.index("}")]] if inner[0] != "}" else []
                elif len(rest) > 1:
                    body = [rest[1:]]
                name = rest[0].lower()
                while kind == "rule" and name in self.rules:  # five names are used for several different rules
                    name += "'"
                {"response": self.answers, "rule": self.rules}.get(kind, {})[name] = body

    def needs(self, rule):
        out = [self.tests[name.lower()] for line in self.rules[rule] if line[0].lower() == "criteria" for name in line[1:]]
        return out + [line for line in self.rules[rule] if line[0].lower() not in ["criteria", "response"] + MARKS]

    def score(self, rule, pairs):
        total = 0
        for name, wanted, *more in self.needs(rule):
            more = [w.lower() for w in more]
            if fits(pairs.get(name.lower()), wanted):
                total += float(more[more.index("weight") + 1]) if "weight" in more else 1
            elif "required" in more:
                return 0
        return total

    def best(self, pairs):
        scores = {rule: self.score(rule, pairs) for rule in self.rules}
        top = max(scores.values())
        return sorted(rule for rule, s in scores.items() if s == top) if top else []

    def says(self, rule):
        groups = [g.lower() for line in self.rules[rule] if line[0].lower() == "response" for g in line[1:]]
        return [line for g in groups for line in self.answers[g] if line[0].lower() in ("scene", "speak", "sentence", "response")]


def number(value):
    name = re.fullmatch(r"\[\w+::(\w+)\]", value)
    try:
        return float(STATES[name[1].lower()] if name else value)
    except ValueError:
        return None


def fits(value, wanted):
    if value is None:
        return False
    for part in wanted.split(","):
        sign, right = re.match(r"\s*(<=|>=|!=|<|>|)(.*)", part).groups()
        a, b = number(value), number(right)
        same = a == b if a is not None and b is not None else value.lower() == right.lower()
        if sign in ("", "!="):
            good = same != (sign == "!=")
        else:
            good = a is not None and b is not None and {"<": a < b, ">": a > b, "<=": a <= b, ">=": a >= b}[sign]
        if not good:
            return False
    return True


def speakers(game):
    scenes, count = read_all(game), 0
    for name, (_, entities, *_) in sorted(load(game).items()):
        for e in entities:
            if e.kind != "env_speaker":
                continue
            book = Rules(game, re.sub(r"^scripts[\\/]", "", e.keys["rulescript"], flags=re.I))
            said = [line for rule in book.best(dict(concept=e.keys["concept"])) for line in book.says(rule)]
            words = [(a["name"], v["end"]) for line in said for a, v in acts(scenes[key(line[1])]) if v["kind"] == "speak"]
            longest, pause = max(end for _, end in words), float(e.keys["delaymin"])
            print("%s %s: %d scenes, words up to %.1f s, pause %s-%s, says %s" % (name, e.keys["concept"], len(said), longest, e.keys["delaymin"], e.keys["delaymax"], ", ".join(sorted({n for n, _ in words}))))
            assert longest < pause and all(line[0].lower() == "scene" for line in said) and int(e.keys["spawnflags"]) & 1
            count += 1
    print("%d speakers" % count)


def main(root, *wanted):
    game = Game(root)
    if wanted == ("speakers",):
        return speakers(game)
    book, maps, scenes = Rules(game), load(game), read_all(game)
    print("%d files, %d tests, %d answers, %d rules" % (len(book.files), len(book.tests), len(book.answers), len(book.rules)))
    named = {p for a in book.answers.values() for line in a if line[0].lower() == "scene" for p in ([line[1].replace("$gender01", g) for g in ("male01", "female01")] if "$gender01" in line[1] else [line[1]])}
    print("scenes in answers: %d, not in the game: %d" % (len(named), sum(key(p) not in scenes for p in named)))
    found = {}
    for name in wanted or FIRST:
        print("==", name)
        entities = maps[name][1]
        crime = next((e.keys.get("initialstate", "0") for e in entities if e.keys.get("globalstate") == "gordon_precriminal"), "0")
        for i, e in enumerate(entities):
            if e.kind not in ("npc_citizen", "npc_vortigaunt", "npc_metropolice"):
                continue
            pairs = dict(concept="TLK_USE", classname=e.kind, name=e.name, map=name, npcstate="1", seenbyplayer="1", seeplayer="1", distancetoplayer="60", timesincecombat="999", health="40", playerhealth="100", playerhealthfrac="1", gordon_precriminal=crime)
            pairs.update((k.lower(), v) for k, v in (p.split(":")[:2] for p in e.keys.get("responsecontext", "").split(",") if ":" in p))
            rules, sends = book.best(pairs), [o[1:4] for o in e.out if o[0].lower() == "onplayeruse"]
            found[name, e.name] = {re.split(r"[\\/]", line[1])[-1] for r in rules for line in book.says(r)}
            if e.kind != "npc_metropolice" or rules or sends:
                print("  #%d %s %s: %s%s" % (i, e.name, e.keys.get("responsecontext", ""), "; ".join("%s says %d: %s" % (r, len(book.says(r)), ", ".join(sorted(found[name, e.name])[:3])) for r in rules) or "no rule", "  sends %s" % sends if sends else ""))
    if not wanted:
        assert found["d1_trainstation_01", "pacer"] == {"cit_pacing.vcd"} and not found["d1_trainstation_01", "citizen_queue_start_1"]
        assert len(found["d1_trainstation_02", "citizen_passerby"]) == 5 and not any(v for (m, n), v in found.items() if "cop" in n)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(*sys.argv[1:])
