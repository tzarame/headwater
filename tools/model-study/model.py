"""Readers of models written from docs/formats/models.md and animation.md. Any broken rule raises an error."""
import array
import struct

U = struct.unpack_from
INCH = 39.37007874  # metres to map units


def text(d, at):
    return d[at : d.index(b"\0", at)].decode("latin1")


def read_mdl(d):
    assert d[:4] == b"IDST" and U("<i", d, 76)[0] == len(d)
    materials, at, folders, folders_at, places, skins, skins_at, parts, parts_at = U("<9i", d, 204)
    m = dict(version=U("<i", d, 4)[0], sum=U("<I", d, 8)[0], flags=U("<i", d, 152)[0], box=U("<6f", d, 104))
    m["surface"] = text(d, U("<i", d, 308)[0])
    m["materials"] = [text(d, at + 64 * i + U("<i", d, at + 64 * i)[0]) for i in range(materials)]
    m["folders"] = [text(d, U("<i", d, folders_at + 4 * i)[0]) for i in range(folders)]
    m["skins"] = [U("<%dH" % places, d, skins_at + 2 * places * i) for i in range(skins)]
    assert max(max(s) for s in m["skins"]) < materials
    m["parts"] = []
    before = 0  # vertices of the previous variants
    for p in range(parts):
        part = parts_at + 16 * p
        _, variants, _, offset = U("<4i", d, part)
        m["parts"].append([])
        for k in range(variants):
            at = part + offset + 148 * k
            meshes, meshes_at, vertices, start = U("<4i", d, at + 72)
            assert start == 48 * before
            out, local = [], 0
            for q in range(meshes):
                mesh = at + meshes_at + 116 * q
                place, back, count, first = U("<4i", d, mesh)
                assert mesh + back == at and first == local and 0 <= place < places
                out.append(dict(place=place, first=before + first, counts=U("<8i", d, mesh + 52)))
                assert out[-1]["counts"][0] == count
                local += count
            assert local == vertices
            before += vertices
            m["parts"][-1].append(out)
    return m


def read_vvd(d):
    """counts per level, vertices (x y z, normal, u v) in LOD 0 order, tangents and weights (3 shares, 3 bones, count) in the same order"""
    assert d[:4] == b"IDSV" and U("<i", d, 4)[0] == 4
    counts, rows, table, vertices, tangents = U("<8i", d, 16), *U("<4i", d, 48)
    n = counts[0]
    assert tangents == vertices + 48 * n and len(d) == tangents + 16 * n
    order = []
    for i in range(rows):
        _, first, count = U("<3i", d, table + 12 * i)
        order += range(first, first + count)
    order = order or range(n)
    assert sorted(order) == list(range(n))
    f = array.array("f", d[vertices:tangents])
    return dict(sum=U("<I", d, 8)[0], levels=U("<i", d, 12)[0], counts=counts, rows=rows,
                vertices=[tuple(f[12 * i + 4 : 12 * i + 12]) for i in order],
                tangents=[U("<4f", d, tangents + 16 * i) for i in order],
                weights=[U("<3f4B", d, vertices + 48 * i) for i in order])


def read_vtx(d):
    """levels -> meshes (all variants in a row) -> (vertex numbers inside the mesh, triangle corners)"""
    assert U("<i", d, 0)[0] == 7
    covered, levels, parts_at = [(0, 36)], {}, U("<i", d, 32)[0]
    strips_total = 0
    for p in range(U("<i", d, 28)[0]):
        part = parts_at + 8 * p
        variants, offset = U("<2i", d, part)
        covered.append((part, 8))
        for k in range(variants):
            variant = part + offset + 8 * k
            count, levels_at = U("<2i", d, variant)
            covered.append((variant, 8))
            for l in range(count):
                level = variant + levels_at + 12 * l
                meshes, meshes_at, threshold = U("<2if", d, level)
                covered.append((level, 12))
                out = levels.setdefault(l, (threshold, []))[1]
                for q in range(meshes):
                    mesh = level + meshes_at + 9 * q
                    groups, groups_at = U("<2i", d, mesh)
                    covered.append((mesh, 9))
                    numbers, corners = [], []
                    for h in range(groups):
                        g = mesh + groups_at + 25 * h
                        nv, vertices, ni, indices, ns, strips = U("<6i", d, g)
                        covered += [(g, 25), (g + vertices, 9 * nv), (g + indices, 2 * ni), (g + strips, 27 * ns)]
                        strips_total += ns
                        index = array.array("H", d[g + indices : g + indices + 2 * ni])
                        assert not ni or max(index) < nv
                        for s in range(ns):
                            si, sfirst, _, _, _, kind = U("<4ihB", d, g + strips + 27 * s)
                            assert kind == 1 and si % 3 == 0  # a plain list of triangles
                            corners += [len(numbers) + i for i in index[sfirst : sfirst + si]]
                        numbers += [U("<H", d, g + vertices + 9 * i + 4)[0] for i in range(nv)]
                    out.append((numbers, corners))
    covered.append((U("<i", d, 24)[0], 8 * U("<i", d, 20)[0]))
    end = 0
    for at, size in sorted(c for c in covered if c[1]):
        assert at >= end  # no overlaps
        end = at + size
    assert end == len(d)
    unknown = len(d) - sum(c[1] for c in covered)
    return dict(sum=U("<I", d, 16)[0], levels=[levels[l] for l in sorted(levels)], unknown=unknown - 8 * strips_total)


def triangles(mdl, vvd, vtx, level=0):
    """(material place, corners as numbers into vvd["vertices"]) for every mesh"""
    meshes = [q for part in mdl["parts"] for variant in part for q in variant]
    assert len(meshes) == len(vtx["levels"][level][1])
    out = []
    for mesh, (numbers, corners) in zip(meshes, vtx["levels"][level][1]):
        assert not numbers or max(numbers) < mesh["counts"][level]
        out.append((mesh["place"], [mesh["first"] + numbers[c] for c in corners]))
    return out


def read_phy(d):
    """solids, one or more; a solid is a list of convex pieces: (points in map units, triangles seen counter-clockwise from outside)"""
    header, _, count = U("<3i", d, 0)
    assert header == 16 and count > 0
    solids, at = [], 16
    for _ in range(count):
        end = at + 4 + U("<i", d, at)[0]
        solids.append(read_solid(d, at + 4, end))
        at = end
    return dict(sum=U("<I", d, 12)[0], solids=solids, pieces=[p for s in solids for p in s], text=d[end:].rstrip(b"\0").decode("latin1"))


def read_solid(d, at, end):
    base = at + 28 if d[at : at + 4] == b"VPHY" else at
    assert d[base + 44 : base + 48] == b"IVPS" and U("<I", d, base + 28)[0] >> 8 == end - base
    root = base + U("<i", d, base + 32)[0]
    pieces, todo, covered = [], [root], {(base, 48)}
    while todo:
        node = todo.pop()
        right, piece = U("<2i", d, node)
        covered.add((node, 28))
        if right:
            todo += [node + 28, node + right]
        if piece:
            at = node + piece
            points, _, bits, count = U("<4i", d, at)
            corners = [[e & 0xFFFF for e in U("<3I", d, at + 16 + 16 * t + 4)] for t in range(count)]
            used = {i for t in corners for i in t}
            covered |= {(at, 16 + 16 * count)} | {(at + points + 16 * i, 16) for i in used}
            assert (bits >> 8) * 16 == 16 + 16 * count + 16 * len(used)
            if not right:  # a node with children holds the hull of the whole solid
                p = {i: U("<3f", d, at + points + 16 * i) for i in used}
                pieces.append(({i: (x * INCH, z * INCH, -y * INCH) for i, (x, y, z) in p.items()}, corners))
    at = base
    for start, size in sorted(covered):
        assert start == at  # neither gaps nor overlaps
        at += size
    assert at == end
    return pieces


def read_vhv(d):
    """(level, colours as (blue, green, red, 255) in the vertex order of dx90.vtx) for every mesh"""
    version, checksum, _, size, total, meshes = U("<iI4i", d, 0)
    assert version == 2 and size == 4
    out, end = [], (40 + 28 * meshes + 511) // 512 * 512
    for i in range(meshes):
        level, count, at = U("<3i", d, 40 + 28 * i)
        assert at == end
        end += 4 * count
        out.append((level, d[at:end]))
    assert total == sum(len(c) // 4 for _, c in out) and len(d) == (end + 511) // 512 * 512
    return dict(sum=checksum, meshes=out)
