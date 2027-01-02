"""DS sound: SSEQ."""

from struct import pack

import ndspy

from .common import fields, save
from ._sseq import sseq_file, sseq_lines


def sseq_fixtures():
    import ndspy.soundSequence as S

    def varlen(n):
        out = [n & 0x7F]
        while n >> 7:
            n >>= 7
            out.append(n & 0x7F | 0x80)
        return bytes(reversed(out))

    def note(pitch, velocity, duration):
        return bytes([pitch, velocity]) + varlen(duration)

    simple = [0xC0, 0xC1, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xCB, 0xCC, 0xCD,
              0xCE, 0xCF, 0xD0, 0xD1, 0xD2, 0xD3, 0xD5, 0xD6]
    body = [
        pack("<BH", 0xFE, 0b11), b"\x93\x01", "one",
        pack("<BH", 0xE1, 120), pack("<BH", 0xE3, 0xFFF0),
        b"\x81" + varlen(1 << 7 | 5), b"\x81" + varlen(0x3FFF),
        note(60, 100, 1), note(0, 0x80 | 127, 300), note(127, 1, 0x1FFFFF), b"\x80" + varlen(0), b"\x80" + varlen(129),
        # Four of them only take a few values, or ndspy refuses them.
        *[bytes([c, 1 if c in (0xC7, 0xC8, 0xCC, 0xCE) else 0x90 + c - 0xC0]) for c in simple],
        b"\xD4\x03", note(64, 90, 24), b"\xFC",
        *[pack("<BBh", op, op - 0xB0, (-1) ** op * (op - 0xAF) * 1000) for op in range(0xB0, 0xBE)],
        b"\xA2", b"\x94", "skip",
        b"\xA0" + note(62, 80, 0)[:2] + pack("<hh", -3, 20),
        b"\xA0\x80" + pack("<hh", 1, 100), b"\xA0\x81" + pack("<hh", 0, 1000), b"\xA0\xC1" + pack("<hh", -5, 5),
        b"\xA1\xB3\x02\x03", b"\xA1\xB0\x00\x01", b"\xA1\x80\x07", b"\xA1\xC1\x04", b"\xA1\x81\x09",
        "skip:", b"\x95", "sub",
        note(67, 60, 12), "again:", b"\x80" + varlen(48), b"\x94", "again",
        "sub:", note(72, 64, 6), b"\xFD",
        "one:", b"\x81\x02", note(55, 70, 96), b"\x80" + varlen(96), b"\xFF",
    ]
    data = save("music.sseq", sseq_file(body))
    start = int.from_bytes(data[0x18:0x1C], "little")
    sseq = ndspy.soundSequence.SSEQ(data)
    # ndspy reads it back as it finds it; the lines are what a command decoder has to agree with.
    fields("music.fields", sseq_lines(data[start:]))
    assert sseq.parsed is False
    assert any(line[2] == "prefixed" for line in sseq_lines(data[start:]))


sseq_fixtures()
