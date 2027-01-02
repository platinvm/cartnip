"""3DS RomFS."""

from .common import OUT


# Written here, as no installed tool writes RomFS; pyctr 0.7.6 reads it back and lists what it found
# in test.romfs.files and bare.romfs.files: "dir<tab>path" and "file<tab>path<tab>offset<tab>size",
# offsets counting from the start of the file.
def ctr_romfs_fixtures():
    import io
    from struct import pack
    from pyctr.type.romfs import RomFSReader, RomFSDirectoryEntry

    none = 0xFFFFFFFF
    # name: bytes for a file, dict for a directory. The order is the order of the sibling lists.
    tree = {
        "zz.txt": b"last in the alphabet, first in the list\n",
        "empty": b"",
        "sub": {"x": bytes(range(256)) * 3, "deeper": {"z": b"z", "nothing": {}}, "y": b"why"},
        "héllo wörld.bin": b"\1\2\3\4\5",
        "日本 😀": {"a": b"nested under a name outside the basic plane"},
        "a.txt": b"A\n",
    }

    def level3():
        dirs, files, data = bytearray(), bytearray(), bytearray()

        def entry(table, fixed, name):
            at = len(table)
            raw = name.encode("utf-16le")
            table.extend(bytes(fixed - 4) + pack("<I", len(raw)) + raw + bytes(-len(raw) % 4))
            return at

        def patch(table, at, *words):
            table[at : at + 4 * len(words)] = pack(f"<{len(words)}I", *words)

        def fill(at, node):
            subdirs = [(entry(dirs, 0x18, n), c) for n, c in node.items() if isinstance(c, dict)]
            inside = []
            for name, content in node.items():
                if not isinstance(content, dict):
                    inside.append(entry(files, 0x20, name))
                    data.extend(bytes(-len(data) % 16))
                    files[inside[-1] + 8 : inside[-1] + 24] = pack("<QQ", len(data), len(content))
                    data.extend(content)
            patch(dirs, at + 8, subdirs[0][0] if subdirs else none, inside[0] if inside else none)
            for i, f in enumerate(inside):
                patch(files, f, at, inside[i + 1] if i + 1 < len(inside) else none)
                patch(files, f + 24, none)
            for i, (d, content) in enumerate(subdirs):
                patch(dirs, d, at, subdirs[i + 1][0] if i + 1 < len(subdirs) else none)
                patch(dirs, d + 16, none)
                fill(d, content)

        entry(dirs, 0x18, "")
        patch(dirs, 0, 0, none)
        patch(dirs, 16, none)
        fill(0, tree)
        buckets = pack("<3I", none, none, none)  # lookups by hash are used by neither reader
        at, header = 0x28, [0x28]
        for table in (buckets, dirs, buckets, files):
            header += [at, len(table)]
            at += len(table)
        start = (at + 15) // 16 * 16
        body = pack("<10I", *header, start) + buckets + dirs + buckets + files
        return body + bytes(start - at) + data

    def read_back(name, image):
        (OUT / name).write_bytes(image)
        lines = []
        with RomFSReader(io.BytesIO(image)) as r:
            def walk(path, node):
                info = r.get_info_from_path(path)
                if isinstance(info, RomFSDirectoryEntry):
                    assert set(info.contents) == set(node)
                    lines.append(f"dir\t{path}")
                    for child in info.contents:
                        walk(path.rstrip("/") + "/" + child, node[child])
                else:
                    assert r.open(path).read() == node
                    lines.append(f"file\t{path}\t{r.data_offset + info.offset}\t{info.size}")
            walk("/", tree)
        (OUT / (name + ".files")).write_bytes("".join(l + "\n" for l in lines).encode())

    body = level3()
    # 0x20 bytes of master hash put level 3 at 0x1000. The hashes themselves are left as zeros.
    ivfc = b"IVFC" + pack("<II", 0x10000, 0x20) + pack("<QQII", 0, 0x20, 12, 0) * 2
    ivfc += pack("<QQII", 0, len(body), 12, 0) + pack("<II", 0x5C, 0)
    read_back("test.romfs", ivfc.ljust(0x1000, b"\0") + body)
    read_back("bare.romfs", body)


ctr_romfs_fixtures()
