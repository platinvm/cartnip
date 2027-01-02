"""DS sound: STRM."""

import random
from struct import pack

from .common import fields, save
from ._dsp import dsp_reference


def strm_fixtures():
    from ndspy import WaveType
    import ndspy.soundStream as T

    rng = random.Random(9)

    def adpcm_block(body):
        # The header is the first sample and the step index. Small steps keep the stream from
        # clipping, where vgmstream and the DS may differ.
        head = pack("<hBB", rng.randrange(-3000, 3000), rng.randrange(0, 30), 0)
        return head + bytes(rng.choice([0x00, 0x11, 0x22, 0x33, 0x88, 0x99, 0xAA, 0xBB, 0x45, 0xC5]) for _ in range(body))

    def blocks(make, sizes):
        return [make(n) for n in sizes]

    raw = lambda n: rng.randbytes(n)
    streams = {
        # name: (type, looped, loop offset, rate, samples per block, samples in the last block, channels)
        "pcm8": (WaveType.PCM8, True, 10, 8000, 64, 20, [blocks(raw, [64, 64, 20])]),
        "pcm16": (WaveType.PCM16, False, 0, 22050, 32, 12, [blocks(raw, [64, 64, 24]) for _ in range(2)]),
        # An ADPCM block has four bytes of header and two samples in each byte after.
        "adpcm": (WaveType.ADPCM, True, 64, 32768, 64, 32, [blocks(adpcm_block, [32, 32, 16]) for _ in range(2)]),
        "adpcm1": (WaveType.ADPCM, False, 0, 16000, 400, 400, [blocks(adpcm_block, [200])]),
    }
    lines = []
    for name, (wave, looped, loop, rate, per_block, in_last, channels) in streams.items():
        strm = T.STRM.fromChannels(channels)
        strm.waveType, strm.isLooped, strm.loopOffset, strm.sampleRate = wave, looped, loop, rate
        strm.samplesPerBlock, strm.samplesInLastBlock = per_block, in_last
        data = strm.save()[0]
        back = T.STRM(data)
        if name == "adpcm1":
            # ndspy leaves the four bytes of header out of the sizes of a stream of one block, and
            # reads them back in. vgmstream counts them, as the other streams do, so does this.
            data = bytearray(data)
            for at in (0x30, 0x38):
                data[at:at + 4] = pack("<I", int.from_bytes(data[at:at + 4], "little") + 4)
            data = bytes(data)
        save(name + ".strm", data)
        save(name + ".strm.pcm", dsp_reference("vgmstream", name + ".strm", data))
        lines.append((name, int(back.waveType), int(back.isLooped), len(back.channels), back.sampleRate, back.loopOffset,
                      (len(back.channels[0]) - 1) * back.samplesPerBlock + back.samplesInLastBlock, len(back.channels[0])))
    fields("strm.fields", lines)


strm_fixtures()
