"""MSBT."""
import os
import random
import struct
import sys

from .common import OUT, save


# PylibMS 6.1.8 (MIT, pure Python, from a throwaway venv named by REF_SITE) writes every file, reads it
# back, and must give what was put in; the labels and texts of the UTF-16 little-endian files without
# tags were also read by pymsbt 1.0.2 (an unrelated parser). `*.dump` is the file as meant: a first
# line `msbt big 0|1 encoding N version N slots N` (slots of LBL1, or 0 without it), a line `section KIND LENGTH` for each section (the
# length of its body), and for each message by index `entry INDEX NAME_HEX` followed by its parts
# (`text HEX` in UTF-8, `open GROUP INDEX PARAMS_HEX`, `close GROUP INDEX`), `attr HEX` and `style N`
# where the file has them. Names of a file with NLI1 are the numbers in decimal.
def msbt_fixtures():
    import contextlib, io, struct, sys
    sys.path.append(os.environ["REF_SITE"])
    from lms.common.lms_fileinfo import LMS_FileInfo
    from lms.fileio.encoding import FileEncoding
    from lms.fileio.endian import FileEndian
    from lms.message.lms_messagetext import LMS_MessageText
    from lms.message.msbt import MSBT, MSBTSection as S
    from lms.message.msbtio import read_msbt, write_msbt
    from lms.message.tag.lms_tag import LMS_EncodedTag
    from pymsbt.msbt import MSBTFile

    def section_list(data, big):
        count = struct.unpack(">H" if big else "<H", data[0xE:0x10])[0]
        at, out = 0x20, []
        for _ in range(count):
            size = struct.unpack(">I" if big else "<I", data[at + 4:at + 8])[0]
            out.append((data[at:at + 4].decode(), size))
            at = (at + 16 + size + 15) // 16 * 16
        return out

    def to_segments(parts):
        segments = []
        for part in parts:
            if isinstance(part, str):
                segments.append(part)
            elif part[0] == "open":
                segments.append(LMS_EncodedTag(part[1], part[2], list(part[3])))
            else:
                segments.append(LMS_EncodedTag(part[1], part[2], is_closing=True))
        return segments

    def normal(parts):
        return [p for p in parts if p != ""]

    def from_pylib(message):
        out = []
        for part in message:
            if isinstance(part, str):
                out.append(part)
            elif part.is_closing:
                out.append(("close", part.group_id, part.tag_index))
            else:
                out.append(("open", part.group_id, part.tag_index, bytes(part.parameters)))
        return normal(out)

    def msbt(name, entries, sections, big=False, encoding=FileEncoding.UTF16, version=3, slots=0x65,
             attr_size=4, offsets=None, unknown=None, labels=None, pymsbt_too=False):
        endian = FileEndian.BIG if big else FileEndian.LITTLE
        m = MSBT(LMS_FileInfo(endian, encoding, version, len(sections)), slots, attr_size, list(sections), {}, offsets)
        m._unsupported_sections = unknown or {}
        # create_entry adds a section for an attribute or a style, so leave them out where there is none.
        has = {kind: kind in sections for kind in (S.ATR1, S.TSY1)}
        entries = [(l, p, a if has[S.ATR1] else None, st if has[S.TSY1] else None) for l, p, a, st in entries]
        sections = list(sections)
        for label, parts, attr, style in entries:
            m.create_entry(label, message=LMS_MessageText(to_segments(parts), None), attribute=attr, style_index=style)
        data = save(name, write_msbt(m))
        read = read_msbt(data)
        assert len(read) == len(entries)
        dump = [f"msbt big {int(big)} encoding {int(encoding)} version {version} slots {read.slot_count if S.LBL1 in sections else 0}"]
        dump += [f"section {kind} {size}" for kind, size in section_list(data, big)]
        for i, (label, parts, attr, style) in enumerate(entries):
            e = read[i]
            assert e.name == label and from_pylib(e.message) == normal(parts), (name, label)
            assert e.attribute == attr and e.style_index == style
            dump.append(f"entry {i} {label.encode().hex()}")
            for part in normal(parts):
                if isinstance(part, str):
                    dump.append("  text " + part.encode().hex())
                elif part[0] == "open":
                    dump.append(f"  open {part[1]} {part[2]} {bytes(part[3]).hex()}")
                else:
                    dump.append(f"  close {part[1]} {part[2]}")
            if has[S.ATR1]:
                dump.append("  attr " + attr.hex())
            if has[S.TSY1]:
                dump.append(f"  style {style}")
        for kind, body in (unknown or {}).items():
            assert any(k == kind for k, _ in section_list(data, big))
        save(name + ".dump", ("\n".join(dump) + "\n").encode())
        if pymsbt_too:
            with contextlib.redirect_stdout(io.StringIO()):
                other = MSBTFile(str(OUT / name)).text_labels
            # It shows a text as `[(type: text, data: TEXT)]`.
            text = lambda p: "[(type: text, data: %s)]" % "".join(normal(p)) if normal(p) else "[]"
            assert {k: str(v) for k, v in other.items()} == {l: text(p) for l, p, _, _ in entries}, name

    own = random.Random(5)
    rich = [
        ("first", ["Hello ", ("open", 1, 2, b"\x10\x20\x30\x40"), "world", ("close", 1, 2), "!"], b"\1\2\3\4", 7),
        ("second", ["Caf\u00e9 \u65e5\u672c \U0001f600 \U00010348"], b"\5\6\7\x08", 0),
        ("third", [], b"\0\0\0\0", 3),
        ("fourth", [("open", 0, 3, b""), ("open", 2, 1, b"\xff\xfe"), ("close", 2, 1), ("close", 0, 3)], b"\x09\x0a\x0b\x0c", 1),
        ("a", ["line one\nline two\r\n\ttabbed"], b"\xff\xff\xff\xff", 2**32 - 1),
        ("z" * 60, ["x" * 700], b"\x00\x01\x02\x03", 5),
    ]
    sections = [S.LBL1, S.ATR1, S.TXT2, S.TSY1]
    msbt("le16.msbt", rich, sections)
    msbt("be16.msbt", rich, sections, big=True)
    msbt("le8.v4.msbt", rich, [S.LBL1, S.TXT2], encoding=FileEncoding.UTF8, version=4)
    msbt("be8.msbt", rich, [S.LBL1, S.ATR1, S.TXT2], big=True, encoding=FileEncoding.UTF8)
    msbt("be32.v4.msbt", rich, [S.LBL1, S.ATR1, S.TXT2, S.TSY1], big=True, encoding=FileEncoding.UTF32, version=4)
    msbt("le32.msbt", rich, [S.LBL1, S.TXT2], encoding=FileEncoding.UTF32)
    numbered = [(str(n), p, a, s) for n, (_, p, a, s) in zip((0, 7, 4294967295, 12, 3, 99), rich)]
    msbt("nli1.msbt", numbered, [S.NLI1, S.ATR1, S.TXT2])
    msbt("nli1.be.msbt", numbered, [S.NLI1, S.TXT2], big=True)
    plain = [(f"label_{i:03d}_{'x' * (i % 7)}", ["text %d %s" % (i, "y" * own.randrange(30))], None, None) for i in range(300)]
    msbt("many.msbt", plain, [S.LBL1, S.TXT2], slots=31, pymsbt_too=True)
    msbt("one_slot.msbt", plain[:40], [S.LBL1, S.TXT2], slots=1, pymsbt_too=True)
    msbt("many_slots.msbt", plain[:5], [S.LBL1, S.TXT2], slots=1000)
    msbt("empty.msbt", [], [S.LBL1, S.TXT2])
    msbt("blank.msbt", [("only", [""], None, None)], [S.LBL1, S.TXT2], pymsbt_too=True)
    msbt("offsets.msbt", rich[:3], [S.LBL1, S.ATO1, S.ATR1, S.TXT2], offsets=[0, None, 2])
    msbt("other.msbt", rich[:2], [S.LBL1, "ZZZ1", S.TXT2, "YYY2"], unknown={"ZZZ1": b"some data", "YYY2": b""})


msbt_fixtures()
