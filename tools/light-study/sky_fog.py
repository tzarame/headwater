"""Does the fog of the 3D sky show in the pictures that the game itself drew? The ring of haze `effects/fog_…` around the room of the sky. docs/formats/bsp-v20.md, 16.2 and 17.2. Holds no game data.

python3 -P tools/light-study/sky_fog.py "<folder that contains hl2>"      about three minutes, 2 processes

Only pixels that look through a sky surface at an almost opaque part of the ring count: what is behind it does not matter there.
"""
import math
import multiprocessing
import os
import re
import statistics
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from check_light import blocked, dot  # noqa: E402
from decals import SIDES, cross  # noqa: E402
from details import U, hit, levels, pick  # noqa: E402
from frames import pictures, sides  # noqa: E402
from gamefiles import Game, Map, clean  # noqa: E402
from sky import is_sky  # noqa: E402

OPAQUE, PLACES, NEAR = 200, 25, 8


def ring(m):
    """(triangles as three pairs of point and texture place, name of the material, is it relief)"""
    d, at, out, name, relief = m.data, lambda lump: m.lumps[lump][0], [], None, False
    for f in range(m.lumps[7][1] // 56):
        edge, edges, info, bent = U("<ihhh", d, at(7) + 56 * f + 4)
        if info < 0:
            continue
        t, texture = U("<8f", d, at(6) + 72 * info), at(2) + 32 * U("<i", d, at(6) + 72 * info + 68)[0]
        words, w, h = U("<3i", d, texture + 12)
        start = at(43) + U("<i", d, at(44) + 4 * words)[0]
        here = d[start : d.find(b"\0", start)].decode("latin1").lower()
        if not here.startswith("effects/fog_d"):
            continue
        name = here
        corners = [U("<3f", d, at(3) + 12 * U("<2H", d, at(12) + 4 * abs(q))[q < 0]) for q in U("<%di" % edges, d, at(13) + 4 * edge)]
        place = lambda p: ((dot(t[:3], p) + t[3]) / w, (dot(t[4:7], p) + t[7]) / h)
        if bent < 0:
            points = [(c, place(c)) for c in corners]
            out += [(points[0], points[i], points[i + 1]) for i in range(1, len(points) - 1)]
            continue
        relief, record = True, at(26) + 176 * bent
        first, n = U("<i", d, record + 12)[0], 2 ** U("<i", d, record + 20)[0]
        k = min(range(4), key=lambda i: math.dist(corners[i], U("<3f", d, record)))
        corners, points = corners[k:] + corners[:k], []
        for i in range((n + 1) ** 2):
            r, c = i // (n + 1) / n, i % (n + 1) / n
            one, two = ([a + (b - a) * r for a, b in zip(corners[x], corners[y])] for x, y in ((0, 1), (3, 2)))
            flat, (x, y, z, far) = [a + (b - a) * c for a, b in zip(one, two)], U("<4f", d, at(33) + 20 * (first + i))
            points.append(([a + b * far for a, b in zip(flat, (x, y, z))], place(flat)))
        for i in range(n * (n + 1)):
            if i % (n + 1) < n:
                out += [(points[i], points[i + 1], points[i + n + 1]), (points[i + n + 2], points[i + 1], points[i + n + 1])]
    return out, name, relief


def study(job):
    root, path = job
    game = Game(root)
    m = Map(game, path)
    camera = next((e for e in m.entities() if e.get("classname") == "sky_camera"), None) if m.version == 20 else None
    triangles, name, relief = ring(m) if camera else ([], None, False)
    if not triangles or camera.get("fogenable") != "1":
        return None
    text = game.read("materials/%s.vmt" % name).decode("latin1").lower()
    image = levels(game.read(clean("materials/%s.vtf" % re.search(r'\$basetexture"?\s+"([^"]+)', text)[1])), 256)[0]
    numbers = lambda key: [float(v) for v in camera[key].split()]
    (middle, scale, start, end), rows, places = (numbers("origin"), float(camera.get("scale", 16)), float(camera["fogstart"]), float(camera["fogend"])), [], 0
    for key, (size, file) in sorted(pictures(m).items()):
        eye = [int(v) for v in key.split("_")]
        if size < 32 or m.leaf(eye)[1] or places == PLACES:
            continue
        small, before = [a + b / scale for a, b in zip(middle, eye)], len(rows)
        for side, (w, _, pixels) in list(zip(SIDES, sides(size, file)))[:4]:
            shade = numbers("fogcolor")
            if camera.get("fogblend") == "1":
                if camera.get("use_angles") == "1":
                    pitch, yaw = (math.radians(v) for v in numbers("angles")[:2])
                    to = [-math.cos(pitch) * math.cos(yaw), -math.cos(pitch) * math.sin(yaw), math.sin(pitch)]
                else:
                    to = [v / (math.hypot(*numbers("fogdir")) or 1) for v in numbers("fogdir")]
                part = 0.5 + 0.5 * dot(side[0], to)
                shade = [part * a + (1 - part) * b for a, b in zip(shade, numbers("fogcolor2"))]
            for i in range(0, size * size, 3):
                x, y = (i % size + 0.5) / size * 2 - 1, (i // size + 0.5) / size * 2 - 1
                way = [a + x * b + y * c for a, b, c in zip(*side)]
                if not -0.02 < way[2] / math.hypot(*way) < 0.3:
                    continue
                best = None
                for a, b, c in triangles:
                    e, f, s = ([p - q for p, q in zip(v, a[0])] for v in (b[0], c[0], small))
                    h, q = cross(way, f), cross(s, e)
                    det = dot(e, h)
                    if abs(det) > 1e-9:
                        u, v, t = dot(s, h) / det, dot(way, q) / det, dot(f, q) / det
                        if u >= 0 and v >= 0 and u + v <= 1 and t > 0 and (best is None or t < best[0]):
                            best = t, [(1 - u - v) * k + u * n + v * o for k, n, o in zip(a[1], b[1], c[1])]
                texel = pick(image, *best[1]) if best else (0,) * 4
                if texel[3] < OPAQUE or blocked(m, small, [a + 0.98 * best[0] * b for a, b in zip(small, way)]):
                    continue
                wall, _ = hit(m, eye, [a + 40000 * b for a, b in zip(eye, way)])
                if wall is None or not is_sky(m, [a - 0.2 * b for a, b in zip(wall, way)]):
                    continue
                far = best[0] * scale * (math.hypot(*way) if camera.get("fogradial") == "1" else 1)
                f = min(1, max(0, (far - start) / (end - start)))
                rows.append((pixels[i][:3], [a * (1 - f) + b * f for a, b in zip(texel, shade)], texel[:3]))
        places += len(rows) > before
    if len(rows) < 30:
        return None
    # hills and models stand before the ring in many pixels, so count those that have one of the two colours
    like = lambda k: sum(max(abs(a - b) for a, b in zip(r[0], r[k])) <= NEAR for r in rows if max(abs(a - b) for a, b in zip(r[1], r[2])) > 2 * NEAR)
    apart = [r for r in rows if max(abs(a - b) for a, b in zip(r[1], r[2])) > 2 * NEAR]
    if len(apart) < 30:
        return None
    middle = lambda k: "%3d %3d %3d" % tuple(statistics.median(r[k][c] for r in apart) for c in range(3))
    return "%-14s %-6s %6d %6d   %s %6d   %s %6d" % (path[5:-4], "relief" if relief else "flat", len(apart), places, middle(1), like(1), middle(2), like(2))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    print("map            ring   pixels places   in the fog of the sky: colour, pixels   without it: colour, pixels")
    with multiprocessing.get_context("fork").Pool(2) as pool:
        for row in pool.imap(study, [(sys.argv[1], p) for p in Game(sys.argv[1]).maps()], 1):
            if row:
                print(row, flush=True)
