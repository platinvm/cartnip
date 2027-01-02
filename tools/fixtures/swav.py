"""DS sound: SWAV."""

import random
from struct import pack

import ndspy.soundWaveArchive

from .common import save


import audioop
import ndspy.soundWave, ndspy.soundWaveArchive

# audioop decodes IMA ADPCM, and the DS uses the same step table. It clamps to -0x8000 where the DS
# stops at -0x7FFF, and the values differ from there on, so streams end before that happens. The
# DS puts the low nibble first, audioop the high one.
def ds_adpcm(start, index, nibbles):
    data = bytes(a << 4 | b for a, b in zip(nibbles[::2], nibbles[1::2]))
    pcm, _ = audioop.adpcm2lin(data, 2, (start, index))
    samples = [int.from_bytes(pcm[i:i + 2], "little", signed=True) for i in range(0, len(pcm), 2)]
    end = samples.index(-0x8000) if -0x8000 in samples else len(samples)
    end -= end % 2
    data = data[:end // 2]
    ds = pack("<hBB", start, index, 0) + bytes(b >> 4 | (b & 15) << 4 for b in data)
    return ds, b"".join(pack("<h", v) for v in samples[:end])


adpcm_rng = random.Random(5)
# Mostly small steps, so that the stream runs long before it clips.
while True:
    nibbles = [adpcm_rng.choice([0, 1, 2, 3, 8, 9, 10, 11] * 3 + [4, 12, 5, 13, 6, 14, 7, 15]) for _ in range(4000)]
    ds, expected = ds_adpcm(-1200, 30, nibbles)
    if len(expected) >= 1000:
        break
save("adpcm.bin", ds)
save("adpcm.pcm", expected)

pcm = b"".join(pack("<h", int(9000 * ((i * 37 % 200) / 100 - 1))) for i in range(400))
adpcm, _ = audioop.lin2adpcm(pcm, 2, (0, 0))
decoded, _ = audioop.adpcm2lin(adpcm, 2, (0, 0))
save("wave.pcm", decoded)
swapped = bytes(4) + bytes(b >> 4 | (b & 15) << 4 for b in adpcm)
W, T = ndspy.soundWave.SWAV.fromData, ndspy.soundWave.WaveType
waves = [
    W(swapped, waveType=T.ADPCM, sampleRate=16000, loopOffset=1, totalLength=len(swapped) // 4),
    W(pcm, waveType=T.PCM16, isLooped=True, sampleRate=8000, loopOffset=10, totalLength=len(pcm) // 4),
    W(pcm[:300:2], waveType=T.PCM8, isLooped=True, sampleRate=11025, loopOffset=7, totalLength=150 // 4),
]
swar_file = save("waves.swar", ndspy.soundWaveArchive.SWAR.fromWaves(waves).save()[0])
# What ndspy reads back from the archive: type, looped, rate, loop offset, total length.
back = ndspy.soundWaveArchive.SWAR(swar_file)
save("waves.fields", "".join(
    f"{int(w.waveType)} {int(w.isLooped)} {w.sampleRate} {w.loopOffset} {w.totalLength}\n" for w in back.waves
).encode())
