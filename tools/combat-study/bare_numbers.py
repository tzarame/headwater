"""Which numbers of a description stand without a source and without a reason? docs/behaviour/*.md. Holds no game data.

python3 -P tools/combat-study/bare_numbers.py docs/behaviour/enemies.md [more files]      one second

A point is a paragraph, an item of a list with everything that is indented under it, or a row of a table. It is bare if it holds a number and neither
a mark of a source nor a word of a reason; a row also counts as explained by the head of its table, by the line above it and by the title of its part.
The list is for reading, not a verdict: a reason may stand in the next point.
"""
import re
import sys

MARK = re.compile(r"\[(?:файлы|авторы|вывод|код|кадры|меню|замер|гипотеза|неизвестно|игра|\d+\]|\d+/\d+)|\.py|[Дд]овод|[Оо]ткуда")
REASON = re.compile(r"\b(?:иначе|потому|чтобы|поэтому|так что|значит|столько же|длина|радиус из|как у|как в|как при|по правилу|правило \d|прежн)|`[\w-]+\.md`|\b\d+\.\d+(?:, п\. \d+)?\)|раздел \d")
# what is no number of ours: names in quotes of code, numbers of objects, parts, points, maps
NOISE = re.compile(r"`[^`]*`|#\d+(?:[–-]\d+)?|\bп\. \d+|\(\d+(?:\.\d+)+\)|\b\d+\.\d+(?:\.\d+)?\b(?=[,.;:)]| и |$)|\[[^\]]*\]|раздел\w* \d+|\bбит\w* [\d, и]+|^\s*(?:\d+\.|\|)")
NUMBER = re.compile(r"(?<![\w#-])\d+(?:,\d+)?(?:[–-]\d+(?:,\d+)?)?\s?(?:°|%|с\b|кг|ед|раз|×)?")


def points(text):
    """(line, title of the part, what explains it from outside, text)"""
    title, above, head, out, code = "", "", "", [], False
    lines = text.split("\n")
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            code = not code
        elif code or not line.strip() or re.fullmatch(r"[|\s:-]+", line):
            pass
        elif line.startswith("#"):
            title, above = line.strip("# "), ""
        elif line.startswith("|"):
            head = line if not lines[i - 1].startswith("|") else head
            if line is not head:
                out.append((i + 1, title, head + above, line))
        else:
            start, own = i, [line]
            while i + 1 < len(lines) and lines[i + 1].startswith("  ") and lines[i + 1].strip():
                i += 1
                own.append(lines[i])
            above = " ".join(own)
            out.append((start + 1, title, "", above))
        i += 1
    return out


def bare(path):
    found = []
    for line, title, outside, text in points(open(path, encoding="utf-8").read()):
        if re.search(r"Неизвестное|Источники|Проверк|замер|Замер|Порядок|Готовность|источники", title) or text.startswith(("**Проверк", "**Источник", "- **[")):
            continue
        plain = NOISE.sub(" ", text)
        if NUMBER.search(plain) and not MARK.search(text + outside) and not REASON.search(text) and not re.search(r"\[файлы\]|\[1\]", title):
            found.append((line, title, text))
    return found


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for name in sys.argv[1:]:
        rows = bare(name)
        print("== %s: %d" % (name, len(rows)))
        for line, title, text in rows:
            print("%5d  %s | %s" % (line, title[:40], " ".join(text.split())[:230]))
