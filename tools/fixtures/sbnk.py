"""DS sound: SBNK."""

import random

from .common import fields, save


def sbnk_lines(data):
    """One line per instrument slot, as ndspy reads the record: what is there and its note definitions."""
    import struct
    import ndspy.soundBank as B

    def note(n):
        return f"{int(n.type)} {n.waveID} {n.waveArchiveIDID} {n.pitch} {n.attack} {n.decay} {n.sustain} {n.release} {n.pan}"

    lines = []
    for i in range(struct.unpack_from("<I", data, 0x38)[0]):
        kind, at = struct.unpack_from("<BHx", data, 0x3C + 4 * i)
        cls = B.instrumentClass(kind)
        if cls is None:
            lines.append(f"{i} empty")
            continue
        inst, _ = cls.fromData(kind, data, at)
        if isinstance(inst, B.SingleNoteInstrument):
            lines.append(f"{i} single {note(inst.noteDefinition)}")
        elif isinstance(inst, B.RangeInstrument):
            last = inst.firstPitch + len(inst.noteDefinitions) - 1
            lines.append(f"{i} range {inst.firstPitch} {last} " + " ".join(note(d) for d in inst.noteDefinitions))
        else:
            lines.append(f"{i} regional " + " ".join(f"{r.lastPitch} {note(r.noteDefinition)}" for r in inst.regions))
    return lines


def sbnk_fixtures():
    import ndspy.soundBank as B

    rng = random.Random(7)

    def note(kind, index=0):
        return B.NoteDefinition(
            waveID_dutyCycle=rng.randrange(0x10000) if kind == 1 else index, waveArchiveIDID=rng.randrange(4),
            pitch=rng.randrange(1, 128), attack=rng.randrange(256), decay=rng.randrange(256),
            sustain=rng.randrange(256), release=rng.randrange(256), pan=rng.randrange(128), type=kind)

    instruments = [
        B.SingleNoteInstrument(note(1)),
        None,
        B.SingleNoteInstrument(note(2, 5)),
        B.SingleNoteInstrument(note(3)),
        B.RangeInstrument(36, [note(1) for _ in range(5)]),
        B.RangeInstrument(60, [note(2, i % 8) for i in range(1)]),
        B.RegionalInstrument([B.RegionalInstrument.Region(e, note(1)) for e in (30, 60, 90, 127)]),
        B.RegionalInstrument([B.RegionalInstrument.Region(e, note(1)) for e in (0, 10, 20, 30, 40, 50, 60, 127)]),
        B.RegionalInstrument([B.RegionalInstrument.Region(127, note(3))]),
        None,
    ]
    data = save("bank.sbnk", B.SBNK.fromInstruments(instruments).save()[0])
    lines = sbnk_lines(data)
    fields("bank.fields", [[line] for line in lines])
    assert [line.split()[1] for line in lines].count("empty") == 2


sbnk_fixtures()
