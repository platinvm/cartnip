"""DS sound: SSAR."""

from struct import pack

from .common import fields, save
from ._sseq import sseq_file, sseq_lines, sseq_places


def ssar_fixtures():
    import struct
    import ndspy.soundSequenceArchive as A

    def note(pitch, velocity, duration):
        return bytes([pitch, velocity, duration])

    # The same commands as in a sequence, behind a table: see sseq_file for the places.
    commands = [
        "first:", b"\x81\x03", note(60, 100, 24), b"\x80\x18", note(64, 100, 24), b"\xFF",
        "second:", b"\xFE\x03\x00", b"\x93\x01", "track", b"\xC1\x50", b"\xB0\x01\x05\x00", b"\xA2", b"\x94", "loop",
        "loop:", note(70, 90, 6), b"\x94", "loop", "track:", b"\x95", "sub", b"\xFF", "sub:", b"\xE1\x78\x00", b"\xFD",
        "third:", b"\xA0\x3C\x40" + struct.pack("<hh", -2, 2), b"\xA1\xC0\x04", b"\xFF",
    ]
    offsets = sseq_places(commands)
    body = sseq_file(commands)[0x1C:]
    # (bank, volume, channel pressure, polyphonic pressure, player) for each slot; -1 is no sequence
    table = [
        (offsets["first"], 3, 127, 64, 50, 0),
        (offsets["second"], 513, 100, 1, 2, 3),
        (-1, 0, 0, 0, 0, 0),
        (offsets["third"], 65535, 255, 255, 255, 255),
        (offsets["first"], 1, 2, 3, 4, 5),
    ]
    data_at = 0x20 + 12 * len(table)
    size = data_at + len(body)
    data = pack("<4sHHIHH", b"SSAR", 0xFEFF, 0x100, size, 0x10, 1) + pack("<4sIII", b"DATA", size - 0x10, data_at, len(table))
    data += b"".join(pack("<iH4B2x", *row) for row in table) + body
    data = save("effects.ssar", data)
    ssar = A.SSAR(data)
    rows, starts = [], []
    for i, (_, s) in enumerate(ssar.sequences):
        offset = -1 if s.firstEventOffset is None else s.firstEventOffset
        rows.append(("sequence", i, offset, s.bankID, s.volume, s.channelPressure, s.polyphonicPressure, s.playerID))
        if offset != -1 and offset not in starts:
            starts.append(offset)
    lines = [("event",) + line[:] for line in sseq_lines(data[data_at:size], sorted(starts))]
    fields("effects.fields", rows + lines)


ssar_fixtures()
