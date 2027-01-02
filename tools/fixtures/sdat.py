"""DS sound: SDAT."""

import ndspy.soundBank
import ndspy.soundSequence
import ndspy.soundSequenceArchive
import ndspy.soundStream
import ndspy.soundWaveArchive

from .common import save
from .swav import swar_file


import ndspy.soundArchive, ndspy.soundBank, ndspy.soundSequence, ndspy.soundSequenceArchive, ndspy.soundStream

# Every kind of entry, some with no name or no file. The sequence archives are there because their
# names have a second offset.
sdat = ndspy.soundArchive.SDAT()
sseq = ndspy.soundSequence.SSEQ()
sseq.events = []
ssar = ndspy.soundSequenceArchive.SSAR()
sdat.sequences = [("SEQ_TITLE", sseq), (None, None), ("SEQ_B", sseq)]
sdat.sequenceArchives = [("SSAR_A", ssar), ("SSAR_B", ssar)]
sdat.banks = [(None, ndspy.soundBank.SBNK())]
waves_swar = ndspy.soundWaveArchive.SWAR(swar_file)
sdat.waveArchives = [("WAVE_A", waves_swar), (None, None), ("WAVE_B", waves_swar)]
sdat.streams = [("STRM_A", ndspy.soundStream.STRM())]
sound = save("sound.sdat", sdat.save())
# What ndspy reads back: our kind number (as in the SDAT), the index, the name and the file's tag.
read = ndspy.soundArchive.SDAT(sound)
kinds = {0: read.sequences, 1: read.sequenceArchives, 2: read.banks, 3: read.waveArchives, 7: read.streams}
tags = {0: "SSEQ", 1: "SSAR", 2: "SBNK", 3: "SWAR", 7: "STRM"}
save("sound.fields", "".join(
    f"{kind} {i} {name or '-'} {'-' if item is None else tags[kind]}\n"
    for kind, entries in kinds.items() for i, (name, item) in enumerate(entries)
).encode())
