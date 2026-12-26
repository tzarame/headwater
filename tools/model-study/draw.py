"""Draws models and their collision pieces to a PNG, to look at. Never put the pictures into the repository.

python3 -P tools/model-study/draw.py "<folder that contains hl2>" out.png <model>[@<sequence>[#<cell>][/<frame>][+<body>]][:level|:hull] ...

A sequence is a name or a number and may come from an included model. Without one the model keeps its rest pose.
A cell is a place in the grid of a sequence, a body is the number that chooses the variants of the parts.
"""
import math
import multiprocessing
import os
import re
import struct
import sys
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import anim
import model
from gamefiles import Game, clean

SIZE, SMOOTH, COLUMNS, BACK = 420, 2, 3, (62, 66, 72)
COLOURS = [(230, 120, 60), (80, 170, 230), (120, 210, 110), (230, 210, 90), (190, 120, 220), (90, 210, 200)]


def read_vtf(d):
    """The largest level up to 512 of a DXT1 or DXT5 texture, see docs/formats/textures.md."""
    w, h = struct.unpack_from("<HH", d, 16)
    kind, levels = struct.unpack_from("<iB", d, 52)
    block = {13: 8, 15: 16}[kind]
    size = lambda i: ((max(1, w >> i) + 3) // 4) * ((max(1, h >> i) + 3) // 4) * block
    level = 0
    while max(w, h) >> level > 512 and level < levels - 1:
        level += 1
    at = len(d) - struct.unpack_from("<H", d, 24)[0] * sum(size(i) for i in range(level + 1))
    w, h = max(1, w >> level), max(1, h >> level)
    out = [BACK + (255,)] * (w * h)
    for y in range(0, h, 4):
        for x in range(0, w, 4):
            alpha = [255] * 16
            if kind == 15:
                a, b = d[at], d[at + 1]
                steps = [((7 - k) * a + k * b) // 7 for k in range(1, 7)] if a > b else [((5 - k) * a + k * b) // 5 for k in range(1, 5)] + [0, 255]
                bits = int.from_bytes(d[at + 2 : at + 8], "little")
                alpha = [([a, b] + steps)[bits >> 3 * k & 7] for k in range(16)]
            c0, c1, bits = struct.unpack_from("<HHI", d, at + block - 8)
            a, b = (((c >> 11) * 255 // 31, (c >> 5 & 63) * 255 // 63, (c & 31) * 255 // 31) for c in (c0, c1))
            four = c0 > c1 or kind == 15
            mix = lambda i, j, n: tuple((i * p + j * q) // n for p, q in zip(a, b))
            colours = [a, b, mix(2, 1, 3), mix(1, 2, 3)] if four else [a, b, mix(1, 1, 2), (0, 0, 0)]
            for k in range(16):
                code = bits >> 2 * k & 3
                if x + k % 4 < w and y + k // 4 < h:
                    out[(y + k // 4) * w + x + k % 4] = colours[code] + (alpha[k] if four or code < 3 else 0,)
            at += block
    return w, h, out


def texture(mdl, place):
    name = mdl["materials"][mdl["skins"][0][place]]
    for folder in mdl["folders"]:
        data = game.read("materials/%s/%s.vmt" % (folder, name))
        if data is None:
            continue
        found = re.search(r'(?im)^\s*"?\$basetexture"?\s+"?([^"\r\n]+)', data.decode("latin1"))
        image = game.read("materials/%s.vtf" % found.group(1).strip()) if found else None
        return (read_vtf(image) if image else None), bool(re.search(rb'(?i)\$(alphatest|translucent)"?\s+"?1', data))
    return None, False


def faces(name, sequence, how):
    """(three points x y z u v, clockwise from outside; texture; has holes; colour)"""
    data = game.read(name)
    mdl, bones = model.read_mdl(data), anim.Skeleton(game, name).bones
    sequence, _, body = sequence.partition("+")
    sequence, _, frame = sequence.partition("/")
    sequence, _, cell = sequence.partition("#")
    pose, names = {}, {}
    if sequence:
        holder, found = anim.find(game, name, sequence)
        names = {b["name"]: i for i, b in enumerate(holder.bones)}
        pose = holder.pose(holder.animations[found["animations"][int(cell or 0)]], int(frame or 0))
    posed = anim.matrices(bones, pose, names, bool(sequence))
    if how == "hull":
        phy = model.read_phy(game.read(name[:-3] + "phy"))
        titles = re.findall(r'solid\s*\{[^}]*?"name"\s+"([^"]*)"', phy["text"].lower())
        numbers = {b["name"].lower(): i for i, b in enumerate(bones)}
        for i, (title, pieces) in enumerate(zip(titles, phy["solids"])):
            for k, (points, corners) in enumerate(pieces):
                if title in numbers:
                    points = {j: anim.apply(posed[numbers[title]], p) for j, p in points.items()}
                for a, b, c in corners:
                    yield [points[j] + (0, 0) for j in (a, c, b)], None, False, COLOURS[(i + k) % 6]
        return
    vvd, vtx = model.read_vvd(game.read(name[:-3] + "vvd")), model.read_vtx(game.read(name[:-3] + "dx90.vtx"))
    places = anim.skin(bones, posed, vvd["vertices"], vvd["weights"])
    shown, body = [], int(body or 0)
    for part in mdl["parts"]:
        shown += [k == body % len(part) for k, variant in enumerate(part) for _ in variant]
        body //= len(part)
    for (place, corners), seen in zip(model.triangles(mdl, vvd, vtx, int(how or 0)), shown):
        if seen:
            image, holes = texture(mdl, place)
            for i in range(0, len(corners), 3):
                yield [places[j] + vvd["vertices"][j][6:] for j in corners[i : i + 3]], image, holes, (200, 60, 200)


def view(job, yaw=0.55, pitch=0.25):
    name, _, how = job.partition(":")
    name, _, sequence = name.partition("@")
    name, side = clean(name), SIZE * SMOOTH
    drawn = list(faces(name, sequence.lower(), how))
    low, high = ([f(p[k] for corners, *_ in drawn for p in corners) for k in range(3)] for f in (min, max))
    middle, radius = [(a + b) / 2 for a, b in zip(low, high)], math.dist(low, high) / 2
    cy, sy, cp, sp = math.cos(yaw), math.sin(yaw), math.cos(pitch), math.sin(pitch)
    picture, depth = [BACK] * side**2, [0.0] * side**2

    def project(p):
        x, y, z = (p[k] - middle[k] for k in range(3))
        near = x * cy + y * sy
        d = radius * 3.2 - near * cp - z * sp
        return side / 2 + side * 1.5 * (y * cy - x * sy) / d, side / 2 - side * 1.5 * (z * cp - near * sp) / d, 1 / d

    for (a, b, c), image, holes, colour in drawn:
        (ax, ay, az), (bx, by, bz), (cx, cy_, cz) = map(project, (a, b, c))
        area = (bx - ax) * (cy_ - ay) - (by - ay) * (cx - ax)
        if area < 1e-9:  # turned away: visible triangles are clockwise, with y down that is positive
            continue
        u, v = [b[k] - a[k] for k in range(3)], [c[k] - a[k] for k in range(3)]
        n = u[2] * v[1] - u[1] * v[2], u[0] * v[2] - u[2] * v[0], u[1] * v[0] - u[0] * v[1]
        shade = 0.9 + 1.1 * max(0, (0.35 * n[0] + 0.5 * n[1] + 0.8 * n[2]) / (math.hypot(*n) or 1))
        for y in range(max(0, int(min(ay, by, cy_))), min(side, int(max(ay, by, cy_)) + 1)):
            for x in range(max(0, int(min(ax, bx, cx))), min(side, int(max(ax, bx, cx)) + 1)):
                i = ((bx - x) * (cy_ - y) - (by - y) * (cx - x)) / area * az
                j = ((cx - x) * (ay - y) - (cy_ - y) * (ax - x)) / area * bz
                k = ((ax - x) * (by - y) - (ay - y) * (bx - x)) / area * cz
                z, at = i + j + k, y * side + x
                if min(i, j, k) < 0 or z <= depth[at]:
                    continue
                texel = colour
                if image:
                    w, h, pixels = image
                    s, t = ((i * a[q] + j * b[q] + k * c[q]) / z % 1 for q in (3, 4))
                    texel = pixels[int(t * h) % h * w + int(s * w) % w]
                    if holes and texel[3] < 128:
                        continue
                depth[at], picture[at] = z, [min(255, p * shade) for p in texel[:3]]
    small = [[picture[(y * SMOOTH + p) * side + x * SMOOTH + q] for p in range(SMOOTH) for q in range(SMOOTH)] for y in range(SIZE) for x in range(SIZE)]
    return bytes(int(sum(c[k] for c in cell) / len(cell)) for cell in small for k in range(3))


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    game, jobs = Game(sys.argv[1]), sys.argv[3:]
    with multiprocessing.get_context("fork").Pool(2) as pool:
        cells = pool.map(view, jobs, 1)
    cells += [bytes(BACK) * SIZE**2] * (-len(cells) % COLUMNS)
    line = SIZE * 3
    rows = b"".join(b"\0" + b"".join(c[y * line : y * line + line] for c in cells[i : i + COLUMNS]) for i in range(0, len(cells), COLUMNS) for y in range(SIZE))
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    header = struct.pack(">2I5B", SIZE * COLUMNS, SIZE * len(cells) // COLUMNS, 8, 2, 0, 0, 0)
    with open(sys.argv[2], "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
