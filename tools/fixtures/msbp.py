"""MSBP."""
import json
import os
import struct
import subprocess
import sys
import tempfile

from .common import OUT, save


# Two writers and two readers that do not share code: Jungle 0.0.14 (GPL-3; run as a separate program by
# the Python 3.14 that JUNGLE_PYTHON names, from the source in JUNGLE_SRC, and never copied) and PylibMS
# 6.1.8 (MIT, REF_SITE as in the MSBT section). The files of Jungle, which reads every string as UTF-8,
# are read by both. PylibMS writes all three encodings, and what it wrote in UTF-8 is read by Jungle too.
# The two disagree on the numbers of the integer types (Jungle: i8,u8,i16,u16,i32,u32; PylibMS: u8,u16,u32,i8,i16,i32), so the comparison is on the raw numbers in the file; the crate tests both numberings in tests/handmade.rs.
# `*.dump` is the file as meant: a line `msbp big 0|1 encoding N version N`, a line `section KIND LENGTH`
# for each section, then the items, with names in hex (UTF-8): `color I NAME RRGGBBAA`, `attribute I NAME
# type N offset N` with `  value NAME` for each value of an enum, `group I id N NAME` with `  tag NAME`,
# `    parameter NAME type N` and `      value NAME`, `style I NAME WIDTH LINES FONT COLOR` (`-` for none),
# `file NAME` and `font NAME`.
JUNGLE_TOOL = r'''
import json, sys
sys.path.insert(0, sys.argv[1])
from jungle.lms import msbp as M

def tree(f):
    return {
        "colors": None if f.colors is None else [[n, list(c)] for n, c in f.colors.items()],
        "attrs": None if f.attributes is None else [[n, int(a.type), a.offset, a.labels] for n, a in f.attributes.items()],
        "groups": None if f.tag_groups is None else [[i, g.name, [[t.name, [[p.name, int(p.type), p.labels] for p in t.parameters]] for t in g.tags]] for i, g in f.tag_groups.items()],
        "styles": None if f.styles is None else [[n, s.region_width, s.line_num, s.font_index, s.base_color_index] for n, s in f.styles.items()],
        "files": f.filenames,
    }

if sys.argv[2] == "read":
    f = M.MSBPFile()
    f.parse(open(sys.argv[3], "rb").read())
    print(json.dumps(tree(f)))
else:
    spec = json.load(open(sys.argv[3]))
    f = M.MSBPFile()
    f.endianness = ">" if spec["big"] else "<"
    f.version = spec["version"]
    T = M.ValueType
    if spec["colors"] is not None:
        f.colors = {n: tuple(c) for n, c in spec["colors"]}
    if spec["attrs"] is not None:
        f.attributes = {n: M.Attribute(T(t), o, l) for n, t, o, l in spec["attrs"]}
    if spec["groups"] is not None:
        f.tag_groups = {i: M.TagGroup(n, [M.Tag(tn, [M.Parameter(pn, T(pt), pl) for pn, pt, pl in ps]) for tn, ps in ts]) for i, n, ts in spec["groups"]}
    if spec["styles"] is not None:
        f.styles = {n: M.Style(w, l, fo, co) for n, w, l, fo, co in spec["styles"]}
    f.filenames = spec["files"]
    open(sys.argv[4], "wb").write(f.save())
'''


def msbp_fixtures():
    import json, struct, subprocess, sys, tempfile
    sys.path.append(os.environ["REF_SITE"])
    from lms.common.field.lms_datatype import LMS_DataType as D
    from lms.common.lms_fileinfo import LMS_FileInfo
    from lms.fileio.encoding import FileEncoding
    from lms.fileio.endian import FileEndian
    from lms.project.definitions.attribute import LMS_AttrDefinition
    from lms.project.definitions.color import LMS_Color
    from lms.project.definitions.style import LMS_Style
    from lms.project.definitions.tag import LMS_TagDefinition, LMS_TagGroup, LMS_TagParamDefinition
    from lms.project.msbp import MSBP
    from lms.project.msbpio import read_msbp, write_msbp

    work = tempfile.mkdtemp(prefix="msbp-tool-")
    tool = os.path.join(work, "tool.py")
    with open(tool, "w") as f:
        f.write(JUNGLE_TOOL)

    def jungle(*args):
        return subprocess.run([os.environ["JUNGLE_PYTHON"], "-I", tool, os.environ["JUNGLE_SRC"], *args],
                              check=True, capture_output=True, text=True).stdout

    def jungle_read(path):
        t = json.loads(jungle("read", str(path)))
        # It reads a font of 0xFFFFFFFF as it is and a color as signed.
        if t["styles"] is not None:
            t["styles"] = [[n, w, l, None if fo == 0xFFFFFFFF else fo, None if co in (-1, 0xFFFFFFFF) else co]
                           for n, w, l, fo, co in t["styles"]]
        return t

    def sections(data, big):
        count = struct.unpack(">H" if big else "<H", data[0xE:0x10])[0]
        at, out = 0x20, []
        for _ in range(count):
            size = struct.unpack(">I" if big else "<I", data[at + 4:at + 8])[0]
            out.append((data[at:at + 4].decode(), size))
            at = (at + 16 + size + 15) // 16 * 16
        return out

    def pylib_tree(m):
        members = lambda d: [d[i] for i in sorted(d)]
        attrs = groups = None
        if m.attribute_definitions is not None:
            attrs = [[a.name, int(a.datatype), a.offset, members(a.enum_members)] for a in m.attribute_definitions]
        if m.tag_groups is not None:
            groups = [[g.group_id, g.name, [[t.name, [[p.name, int(p.datatype), members(p.enum_members) if p.datatype == D.ENUM else []]
                       for p in t.parameters]] for t in g.tag_definitions]] for g in m.tag_groups]
        return {
            "colors": [[c.name, [c.red, c.green, c.blue, c.alpha]] for c in m._colors] if m._colors is not None else None,
            "attrs": attrs,
            "groups": groups,
            "styles": [[s.name, s.region_width, s.line_number, s.font_index, s.color_index] for s in m._styles] if m._styles is not None else None,
            "files": list(m._source_files) if m._source_files is not None else None,
            "fonts": m._font_names,
        }

    def write_pylib(spec, big, encoding, version):
        info = LMS_FileInfo(FileEndian.BIG if big else FileEndian.LITTLE, encoding, version, 0)
        order = []
        colors = attrs = groups = styles = files = None
        if spec["colors"] is not None:
            colors = [LMS_Color(*c, name=n) for n, c in spec["colors"]]
            order += ["CLR1", "CLB1"] if colors else ["CLR1"]
        if spec["attrs"] is not None:
            attrs, lists = [], []
            for n, t, o, labels in spec["attrs"]:
                a = LMS_AttrDefinition(D(t), o, len(lists) if t == 9 else 0)
                a.name = n
                if t == 9:
                    lists.append(dict(enumerate(labels)))
                attrs.append(a)
            for a in attrs:
                if a.datatype == D.ENUM:
                    a.set_enum_members(lists)
            attrs = tuple(attrs)
            order += ["ATI2", "ALB1", "ALI2"]
        if spec["groups"] is not None:
            groups, tag_defs, param_defs, enums = [], [], [], []
            for gid, gname, tags in spec["groups"]:
                first = len(tag_defs)
                for tname, params in tags:
                    indices = []
                    for pname, pt, plabels in params:
                        indices.append(len(param_defs))
                        at = len(enums)
                        enums += plabels
                        param_defs.append(LMS_TagParamDefinition(pname, D(pt), list(range(at, len(enums))) if pt == 9 else None))
                    tag_defs.append(LMS_TagDefinition(tname, indices))
                groups.append(LMS_TagGroup(gname, gid, list(range(first, len(tag_defs)))))
            for g in groups:
                g.set_all_definitions(tag_defs, param_defs, enums)
            groups = tuple(groups)
            order += ["TGG2", "TAG2", "TGP2", "TGL2"]
        if spec["styles"] is not None:
            styles = [LMS_Style(w, l, fo, co, name=n) for n, w, l, fo, co in spec["styles"]]
            order += ["SYL3", "SLB1"]
        if spec["files"] is not None:
            files = list(spec["files"])
            order += ["CTI1"]
        if spec.get("fonts") is not None:
            order += ["FNT1"]
        info.section_count = len(order)
        # Its writer looks at the colors, the attributes and the styles of any file that has labels.
        return write_msbp(MSBP(info, order, colors or [], attrs or (), groups or (), styles or [], files or [], list(spec.get("fonts") or [])))

    def dump_of(data, big, encoding, version, t):
        h = lambda s: s.encode().hex()
        lines = [f"msbp big {int(big)} encoding {int(encoding)} version {version}"]
        lines += [f"section {k} {n}" for k, n in sections(data, big)]
        for i, (n, c) in enumerate(t["colors"] or []):
            lines.append(f"color {i} {h(n)} {bytes(c).hex()}")
        for i, (n, ty, o, labels) in enumerate(t["attrs"] or []):
            lines.append(f"attribute {i} {h(n)} type {ty} offset {o}")
            lines += [f"  value {h(s)}" for s in labels]
        for i, (gid, gn, tags) in enumerate(t["groups"] or []):
            lines.append(f"group {i} id {gid} {h(gn)}")
            for tn, params in tags:
                lines.append(f"  tag {h(tn)}")
                for pn, pt, pl in params:
                    lines.append(f"    parameter {h(pn)} type {pt}")
                    lines += [f"      value {h(s)}" for s in pl]
        for i, (n, w, l, fo, co) in enumerate(t["styles"] or []):
            lines.append(f"style {i} {h(n)} {w} {l} {'-' if fo is None else fo} {'-' if co is None else co}")
        lines += [f"file {h(s)}" for s in t["files"] or []]
        lines += [f"font {h(s)}" for s in t["fonts"] or []]
        return "".join(l + "\n" for l in lines)

    def check(name, data, big, encoding, version, spec, jungle_reads):
        want = {
            "colors": spec["colors"],
            "attrs": None if spec["attrs"] is None else [[n, t, o, l if t == 9 else []] for n, t, o, l in spec["attrs"]],
            "groups": spec["groups"] and [[gid, gn, [[tn, [[pn, pt, pl if pt == 9 else []] for pn, pt, pl in ps]] for tn, ps in ts]] for gid, gn, ts in spec["groups"]],
            "styles": spec["styles"],
            "files": spec["files"],
            "fonts": spec.get("fonts"),
        }
        got = pylib_tree(read_msbp(data))
        assert got == want, (name, got, want)
        if jungle_reads:
            theirs = jungle_read(OUT / name)
            assert {**theirs, "fonts": want["fonts"]} == want, (name, theirs, want)
        save(name + ".dump", dump_of(data, big, encoding, version, want).encode())

    kana = "\u30eb\u30d3"
    base = dict(
        colors=[["Red", [255, 0, 0, 255]], ["Translucent", [1, 2, 3, 128]], ["Black", [0, 0, 0, 255]]],
        attrs=[["Speaker", 1, 0, []], ["Emotion", 9, 4, ["calm", "angry", "sad" + kana]], ["Volume", 6, 8, []],
               ["Mood", 9, 12, ["a", "bb"]], ["Name", 8, 16, []]],
        groups=[[0, "System", [["Ruby", [["rt", 8, []], ["kind", 9, ["x", "yy", "zzz"]]]], ["Size", [["percent", 2, []]]]]],
                [5, "Control", [["Wait", [["frames", 4, []]]], ["Color", [["index", 0, []], ["wide", 7, []]]], ["Plain", []]]],
                [3, "Empty", []]],
        styles=[["Normal", 100, 3, 0, 1], ["Big", 640, 12, 2, 0], ["Bare", 0, 0, None, None]],
        files=["first.mstxt", "dir/second.msflow", "n" + kana + ".mstxt"],
    )
    # In version 3 the id of a group is its index.
    v3 = {**base, "groups": [[i, g[1], g[2]] for i, g in enumerate(base["groups"])]}
    # Jungle counts the characters of a name and not its bytes when it places the values of an enum, so the
    # files it writes have names in ASCII.
    ascii_base = {**base, "attrs": [[n, t, o, [s.replace(kana, "x") for s in l]] for n, t, o, l in base["attrs"]],
                  "files": [s.replace(kana, "") for s in base["files"]]}
    ascii_v3 = {**ascii_base, "groups": v3["groups"]}
    for big, version in ((False, 3), (True, 4), (False, 4), (True, 3)):
        spec = ascii_v3 if version == 3 else ascii_base
        # Jungle writes a font or a color of none as 0xFFFFFFFF, or -1 for the color.
        styles = [[n, w, l, 0xFFFFFFFF if fo is None else fo, -1 if co is None else co] for n, w, l, fo, co in spec["styles"]]
        path = os.path.join(work, "spec.json")
        with open(path, "w") as f:
            json.dump({**spec, "styles": styles, "big": big, "version": version}, f)
        name = f"jungle.{'be' if big else 'le'}.v{version}.msbp"
        jungle("write", path, str(OUT / name))
        check(name, (OUT / name).read_bytes(), big, FileEncoding.UTF8, version, spec, True)
    for big, encoding, version, label in ((False, FileEncoding.UTF16, 3, "le16.v3"), (True, FileEncoding.UTF16, 4, "be16.v4"),
                                           (False, FileEncoding.UTF32, 4, "le32.v4"), (True, FileEncoding.UTF32, 3, "be32.v3"),
                                           (False, FileEncoding.UTF8, 3, "le8.v3"), (True, FileEncoding.UTF8, 4, "be8.v4")):
        spec = v3 if version == 3 else base
        name = f"pylib.{label}.msbp"
        data = save(name, write_pylib(spec, big, encoding, version))
        check(name, data, big, encoding, version, spec, encoding == FileEncoding.UTF8)
    only = lambda **kw: {k: kw.get(k) for k in ("colors", "attrs", "groups", "styles", "files")}
    for label, spec in (("colors", only(colors=base["colors"])), ("attributes", only(attrs=base["attrs"])),
                        ("tags", only(groups=v3["groups"])), ("styles", only(styles=base["styles"])),
                        ("files", only(files=base["files"])), ("nothing", only()),
                        ("no_colors", only(colors=[])), ("no_enum", only(attrs=[base["attrs"][0], base["attrs"][2]]))):
        name = f"pylib.only_{label}.msbp"
        data = save(name, write_pylib(spec, False, FileEncoding.UTF16, 3))
        check(name, data, False, FileEncoding.UTF16, 3, spec, False)
    fonts = {**only(colors=base["colors"][:1], styles=base["styles"][:2]), "fonts": ["Font A", "f2", ""]}
    # Its reader and its writer do not agree on the length of a name in UTF-16 (bytes or characters), so the
    # names are in ASCII and the file in UTF-8, where they cannot differ.
    data = save("pylib.fonts.msbp", write_pylib(fonts, True, FileEncoding.UTF8, 4))
    check("pylib.fonts.msbp", data, True, FileEncoding.UTF8, 4, fonts, False)


msbp_fixtures()
