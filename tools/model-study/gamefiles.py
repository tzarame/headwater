"""Read-only access to an installed game: archives, loose files, maps. See docs/formats/game-content.md."""
import mmap
import os
import re
import struct

ARCHIVES = ["hl2_pak", "hl2_textures", "hl2_sound_misc", "hl2_misc"]  # order of gameinfo.txt, voices left out


class Game:
    def __init__(self, root):
        self.hl2 = os.path.join(root, "hl2")
        self.parts = {}
        self.index = {}
        for name in ARCHIVES:
            self._archive(name)
        for folder, _, names in os.walk(self.hl2):
            for n in names:
                if n.endswith(".vpk"):
                    continue
                full = os.path.join(folder, n)
                self.index.setdefault(os.path.relpath(full, self.hl2).lower(), full)

    def _archive(self, name):
        data = open(os.path.join(self.hl2, name + "_dir.vpk"), "rb").read()
        magic, version, tree = struct.unpack_from("<III", data)
        assert magic == 0x55AA1234
        base = {1: 12, 2: 28}[version]
        pos = base

        def text():
            nonlocal pos
            end = data.index(b"\0", pos)
            s = data[pos:end].decode("latin1")
            pos = end + 1
            return s

        while ext := text():
            while folder := text():
                while stem := text():
                    _, preload, part, offset, length, stop = struct.unpack_from("<IHHIIH", data, pos)
                    assert stop == 0xFFFF
                    pos += 18
                    head = data[pos : pos + preload]
                    pos += preload
                    path = ("" if folder == " " else folder + "/") + stem + ("" if ext == " " else "." + ext)
                    if part == 0x7FFF:
                        entry = (head, data, base + tree + offset, length)
                    else:
                        entry = (head, "%s_%03d.vpk" % (name, part), offset, length)
                    self.index.setdefault(path.lower(), entry)

    def read(self, path):
        entry = self.index.get(clean(path))
        if entry is None:
            return None
        if isinstance(entry, str):
            return open(entry, "rb").read()
        head, part, offset, length = entry
        if not length:
            return head
        if isinstance(part, str):
            if part not in self.parts:
                f = open(os.path.join(self.hl2, part), "rb")
                self.parts[part] = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
            part = self.parts[part]
        return head + part[offset : offset + length]

    def maps(self):
        return sorted(p for p in self.index if p.startswith("maps/") and p.endswith(".bsp"))


def clean(path):
    path = path.replace("\\", "/").lower()
    while "//" in path:
        path = path.replace("//", "/")
    return path.strip("/")


class Map:
    """Static props and packed files of a map. See docs/formats/bsp-v20.md, sections 13 and 14."""

    def __init__(self, game, path):
        f = open(game.index[path], "rb")
        self.names, self.props, self.version, self.data = [], [], None, b""
        if not os.fstat(f.fileno()).st_size:
            return
        self.data = d = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
        self.version = struct.unpack_from("<i", d, 4)[0]
        self.lumps = [struct.unpack_from("<iiiI", d, 8 + 16 * i) for i in range(64)]
        start = self.lumps[35][0]
        for i in range(struct.unpack_from("<i", d, start)[0] if self.lumps[35][1] >= 4 else 0):
            ident, flags, version, offset, length = struct.unpack_from("<iHHii", d, start + 4 + 16 * i)
            if ident == 1936749168 and length:
                assert not flags & 1
                self.prop_version = version
                p = offset
                n = struct.unpack_from("<i", d, p)[0]
                self.names = [d[p + 4 + 128 * k : p + 4 + 128 * k + 128].split(b"\0")[0].decode("latin1") for k in range(n)]
                p += 4 + 128 * n
                count = struct.unpack_from("<i", d, p)[0]
                leaves = struct.unpack_from("<%dH" % count, d, p + 4)
                p += 4 + 2 * count
                n = struct.unpack_from("<i", d, p)[0]
                p += 4
                self.prop_size = (offset + length - p) / n if n else 0
                size = int(self.prop_size)
                for k in range(n):
                    q = p + k * size
                    v = struct.unpack_from("<6f3H2Bi2f3f", d, q)
                    self.props.append(dict(origin=v[0:3], angles=v[3:6], model=self.names[v[6]], solid=v[9], flags=v[10],
                                           skin=v[11], fade=v[12:14], light=v[14:17], leaves=leaves[v[7] : v[7] + v[8]]))

    def entities(self):
        """Keys in lower case; of repeated keys the first is kept."""
        start, length = self.lumps[0][:2]
        text = self.data[start : start + length].rstrip(b"\0").decode("latin1")
        for block in re.findall(r"\{(.*?)\n\}", text, re.S):
            yield {k.lower(): v for k, v in reversed(re.findall(r'"([^"]*)"\s+"([^"]*)"', block))}

    def leaf(self, point):
        """Number of the leaf that holds the point and whether it is solid. See bsp-v20.md, section 7."""
        d, (planes, nodes, leaves, models) = self.data, (self.lumps[i][0] for i in (1, 5, 10, 14))
        node = struct.unpack_from("<i", d, models + 36)[0]
        while node >= 0:
            plane, front, back = struct.unpack_from("<3i", d, nodes + 32 * node)
            x, y, z, distance = struct.unpack_from("<4f", d, planes + 20 * plane)
            node = front if x * point[0] + y * point[1] + z * point[2] > distance else back
        return -1 - node, bool(struct.unpack_from("<i", d, leaves + 32 * (-1 - node))[0] & 1)

    def packed(self):
        """name -> (method, crc, packed size, size, data offset)"""
        d, out = self.data, {}
        if not d:
            return out
        start, length = self.lumps[40][:2]
        if length < 22:
            return out
        end = d.rfind(b"PK\5\6", start, start + length)
        count = struct.unpack_from("<H", d, end + 10)[0]
        pos = start + struct.unpack_from("<I", d, end + 16)[0]
        for _ in range(count):
            assert d[pos : pos + 4] == b"PK\1\2"
            method = struct.unpack_from("<H", d, pos + 10)[0]
            crc, packed, size, ln, le, lc = struct.unpack_from("<IIIHHH", d, pos + 16)
            local = start + struct.unpack_from("<I", d, pos + 42)[0]
            name = d[pos + 46 : pos + 46 + ln].decode("latin1")
            a, b = struct.unpack_from("<HH", d, local + 26)
            out[name] = (method, crc, packed, size, local + 30 + a + b)
            pos += 46 + ln + le + lc
        return out
