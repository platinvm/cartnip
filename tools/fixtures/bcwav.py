"""BCWAV."""

import random
import subprocess
from struct import pack

from .common import OUT, fields, save
from ._dsp import dsp_frames, dsp_reference


# Every file is decoded by vgmstream r2168 (bcwav, in meta/bfwav.c), which also gives the fields.
# Uses dsp_reference and dsp_frames from the DSP-ADPCM section.
def bcwav(encoding, channels, samples, loop=None, coefs=(), rate=32728):
    """A BCWAV. `channels` holds the stored bytes of each channel, `coefs` the 16 coefficients of each."""
    count = len(channels)
    # The table, the entries of the channels, then their ADPCM information.
    entry = lambda i: 4 + 8 * count + 0x14 * i
    adpcm = lambda i: entry(count) + 0x2E * i
    table = pack("<I", count) + b"".join(pack("<HHI", 0x7100, 0, entry(i)) for i in range(count))
    at = 0x18
    for i, c in enumerate(channels):
        kind = 0x300 if coefs else 0
        table += pack("<HHIHHII", 0x1F00, 0, at, kind, 0, adpcm(i) - entry(i) if coefs else 0xFFFFFFFF, 0)
        at += (len(c) + 31) // 32 * 32
    for i, c in enumerate(coefs):
        # The starting history is zero, as vgmstream takes it to be. The loop context is made up.
        table += pack("<16hBxhhBxhh2x", *c, channels[i][0], 0, 0, 0x21, 100 + i, -200 - i)
    body = pack("<BBHIIII", encoding, loop is not None, 0, rate, loop or 0, samples, 0) + table
    sections = [(0x7000, b"INFO", body), (0x7001, b"DATA", bytes(0x18) + b"".join(c.ljust((len(c) + 31) // 32 * 32, b"\0") for c in channels))]
    refs, out, start = b"", b"", 0x40
    for kind, magic, content in sections:
        size = (len(content) + 39) // 32 * 32
        refs += pack("<HHII", kind, 0, start, size)
        out += magic + pack("<I", size) + content.ljust(size - 8, b"\0")
        start += size
    head = b"CWAV" + pack("<HHIIHH", 0xFEFF, 0x40, 0x02010000, start, len(sections), 0) + refs
    return head.ljust(0x40, b"\0") + out


def bcwav_fixtures():
    import json, os

    rng = random.Random(15)
    samples = 14 * 40 + 9
    size = samples // 14 * 8 + 1 + (samples % 14 + 1) // 2
    random_coefs = lambda: [c for _ in range(8) for c in (rng.randint(-4096, 4096), rng.randint(-2048, 2048))]
    files = {
        "mono.bcwav": bcwav(2, [dsp_frames(rng, samples)[:size]], samples, coefs=[random_coefs()]),
        "stereo.bcwav": bcwav(2, [dsp_frames(rng, samples)[:size] for _ in "lr"], samples, loop=70,
                              coefs=[random_coefs() for _ in "lr"], rate=22050),
        "pcm8.bcwav": bcwav(0, [rng.randbytes(77) for _ in "lr"], 77, rate=8000),
        "pcm16.bcwav": bcwav(1, [rng.randbytes(2 * 50) for _ in range(3)], 50, loop=0, rate=44100),
    }
    lines = []
    for name, data in files.items():
        save(name, data)
        save(name + ".pcm", dsp_reference("vgmstream", name, data))
        out = subprocess.run([os.environ.get("VGMSTREAM_CLI", "vgmstream-cli"), "-m", "-I", OUT / name],
                             check=True, capture_output=True).stdout
        info = json.loads(out.splitlines()[0])
        loop = info.get("loopingInfo") or {"start": -1}
        lines.append((name, info["sampleRate"], info["channels"], info["numberOfSamples"], loop["start"]))
    fields("bcwav.fields", lines)


bcwav_fixtures()
