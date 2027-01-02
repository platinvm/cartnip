"""Writes SSEQ files from commands, shared by the SSEQ and SSAR fixtures."""

from struct import pack


def sseq_lines(data, starts=(0,)):
    """One line for every command that ndspy reaches: offset, length and what it is."""
    import ndspy.soundSequence as S

    events, _ = S.readSequenceEvents(data, list(starts))
    offsets, off = {}, 0
    for e in events:
        offsets[id(e)] = off
        off += e.dataLength
    lines = []
    for e in events:
        if isinstance(e, S.RawDataSequenceEvent):
            continue
        at, n = offsets[id(e)], e.dataLength
        if isinstance(e, S.NoteSequenceEvent):
            what = ("note", e.type, e.velocity | (0x80 if e.unknownFlag else 0), e.duration)
        elif isinstance(e, S.RestSequenceEvent):
            what = ("rest", e.duration)
        elif isinstance(e, S.InstrumentSwitchSequenceEvent):
            what = ("program", e.bankID, e.instrumentID)
        elif isinstance(e, S.BeginTrackSequenceEvent):
            what = ("track", e.trackNumber, offsets[id(e.firstEvent)])
        elif isinstance(e, S.JumpSequenceEvent):
            what = ("jump", offsets[id(e.destination)])
        elif isinstance(e, S.CallSequenceEvent):
            what = ("call", offsets[id(e.destination)])
        elif isinstance(e, S.RandomSequenceEvent):
            what = ("prefixed", 0xA0, e.subType)
        elif isinstance(e, S.FromVariableSequenceEvent):
            what = ("prefixed", 0xA1, e.subType)
        elif isinstance(e, S.IfSequenceEvent):
            what = ("if",)
        elif 0xB0 <= e.type <= 0xBD:
            what = ("variable", e.type, e.variableID, e.value)
        elif isinstance(e, S.BeginLoopSequenceEvent):
            what = ("loopstart", e.loopCount)
        elif isinstance(e, S.EndLoopSequenceEvent):
            what = ("loopend",)
        elif isinstance(e, S.ReturnSequenceEvent):
            what = ("return",)
        elif isinstance(e, S.DefineTracksSequenceEvent):
            what = ("alloc", sum(1 << t for t in e.trackNumbers))
        elif isinstance(e, S.EndTrackSequenceEvent):
            what = ("end",)
        else:
            what = ("command", e.type, int(e.value) & 0xFFFF)
        lines.append((at, n) + what)
    return lines


def sseq_places(commands):
    """Where the places in a list of commands are: see sseq_file."""
    places, at = {}, 0
    for c in commands:
        if isinstance(c, str) and c.endswith(":"):
            places[c[:-1]] = at
        else:
            at += 3 if isinstance(c, str) else len(c)
    return places


def sseq_file(commands):
    """An SSEQ around commands, which are bytes or the name of a place to jump to (three bytes).
    A place is a string in the list that ends with ':'."""
    places = sseq_places(commands)
    body = b"".join(
        (places[c].to_bytes(3, "little") if isinstance(c, str) else c)
        for c in commands
        if not (isinstance(c, str) and c.endswith(":"))
    )
    body += bytes(-len(body) % 4)
    size = 0x1C + len(body)
    head = pack("<4sHHIHH", b"SSEQ", 0xFEFF, 0x100, size, 0x10, 1) + pack("<4sII", b"DATA", size - 0x10, 0x1C)
    return head + body
