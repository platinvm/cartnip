"""BCSTM."""

import random
import subprocess
from struct import pack

from .common import OUT, save
from ._dsp import dsp_frames, dsp_reference


# Every file is decoded by vgmstream r2023. ffmpeg 6.1.1 must give the same samples for the one
# whose coefficients it can decode exactly. Uses dsp_reference and dsp_frames from the DSP-ADPCM section.


def bcstm(encoding, channels, block_len, block_samples, last_len, last_samples, loop=None, coefs=(), history=()):
    """A BCSTM. `channels` holds the bytes of each channel, `history` the SEEK entry of each block."""
    count, blocks = len(channels), (len(channels[0]) - 1) // block_len + 1
    stride = (last_len + 31) // 32 * 32
    samples = (blocks - 1) * block_samples + last_samples
    body = b"".join(c[b * block_len:(b + 1) * block_len] for b in range(blocks - 1) for c in channels)
    body += b"".join(c[(blocks - 1) * block_len:].ljust(stride, b"\0") for c in channels)

    stream = pack("<4B11I", encoding, loop is not None, count, 0, 32000, loop or 0, samples, blocks, block_len,
                  block_samples, last_len, last_samples, stride, 4, block_samples)
    stream += pack("<HHI", 0x1F00, 0, 0x18)
    entries, adpcm = b"", b""
    for i, c in enumerate(coefs):
        # Entry i is at 4 + 8 * count + 8 * i from the table, its data after all the entries.
        start = 4 + 16 * count + 46 * i
        entries += pack("<HHI", 0x300, 0, start - (4 + 8 * count + 8 * i))
        # The starting history is zero, as vgmstream takes it to be. The loop context is made up.
        adpcm += pack("<16hBxhhBxhh2x", *c, channels[i][0], 0, 0, 0x21, 100 + i, -200 - i)
    refs = b"".join(pack("<HHI", 0x4102, 0, 4 + 8 * count + 8 * i) for i in range(count))
    table = pack("<I", count) + refs + entries + adpcm if coefs else bytes(4)
    info = pack("<HHI", 0x4100, 0, 24) + pack("<HHI", 0, 0, 0xFFFFFFFF)
    info += pack("<HHI", 0x101, 0, 24 + len(stream)) + stream + table

    sections = [(0x4000, b"INFO", info)]
    if coefs:
        seek = b"".join(pack("<2h", *h) for block in history for h in block)
        sections.append((0x4001, b"SEEK", seek))
    sections.append((0x4002, b"DATA", bytes(0x18) + body))
    refs, out, at = b"", b"", 0x40
    for kind, magic, content in sections:
        size = (len(content) + 39) // 32 * 32
        refs += pack("<HHII", kind, 0, at, size)
        out += magic + pack("<I", size) + content.ljust(size - 8, b"\0")
        at += size
    head = b"CSTM" + pack("<HHIIHH", 0xFEFF, 0x40, 0x02000000, at, len(sections), 0) + refs
    return head.ljust(0x40, b"\0") + out


def bcstm_save(name, data, ffmpeg=True):
    save(name, data)
    pcm = save(name + ".pcm", dsp_reference("vgmstream", name, data))
    if ffmpeg:
        assert dsp_reference("ffmpeg", name, data) == pcm, name
    return pcm


def bcstm_dsp(rng, name, coefs, ffmpeg):
    """Two channels of 3 blocks of 8 frames, the last one short, looped."""
    samples = 2 * 112 + 61
    size = samples // 14 * 8 + 1 + (samples % 14 + 1) // 2
    frames = [dsp_frames(rng, samples)[:size] for _ in coefs]
    args = (2, frames, 64, 112, size - 128, 61, 30, coefs)
    # vgmstream ignores the SEEK block, so its output gives the history to put there.
    first = dsp_reference("vgmstream", name, bcstm(*args, [[(0, 0)] * 2] * 3))
    at = lambda sample, ch: int.from_bytes(first[(sample * 2 + ch) * 2:][:2], "little", signed=True)
    history = [[(0, 0)] * 2] + [[(at(b * 112 - 1, ch), at(b * 112 - 2, ch)) for ch in (0, 1)] for b in (1, 2)]
    assert bcstm_save(name, bcstm(*args, history), ffmpeg) == first
    save(name + ".seek", "".join(f"{a} {b}\n" for block in history for a, b in block).encode())


def bcstm_fields(names):
    """What vgmstream reads from the headers."""
    import json, os

    lines = []
    for name in names:
        out = subprocess.run([os.environ.get("VGMSTREAM_CLI", "vgmstream-cli"), "-m", "-I", OUT / name],
                             check=True, capture_output=True).stdout
        info = json.loads(out.splitlines()[0])
        loop = info.get("loopingInfo") or {"start": -1}
        lines.append((name, info["sampleRate"], info["channels"], info["numberOfSamples"], loop["start"]))
    save("bcstm.fields", "".join(" ".join(map(str, line)) + "\n" for line in lines).encode())


def bcstm_fixtures():
    rng = random.Random(14)
    coefs = [[c for _ in range(8) for c in (rng.randint(-4096, 4096), rng.randint(-2048, 2048))] for _ in "lr"]
    bcstm_dsp(rng, "round.bcstm", coefs, ffmpeg=False)
    # Pairs that neither die away at once nor run into the limits all the time.
    pairs = [(0, 0), (2048, 0), (0, 0), (0, 2048), (2048, -2048), (0, -2048), (-2048, 0), (0, 0)]
    coefs = [sum(map(list, pairs), []), sum(map(list, reversed(pairs)), [])]
    bcstm_dsp(rng, "whole.bcstm", coefs, ffmpeg=True)
    # PCM: ffmpeg starts these 24 bytes early, at the front of the DATA block, so vgmstream only.
    bcstm_save("pcm8.bcstm", bcstm(0, [rng.randbytes(150), rng.randbytes(150)], 64, 64, 22, 22), ffmpeg=False)
    # PCM16, looped from the first sample, with three channels.
    waves = [rng.randbytes(2 * 85) for _ in range(3)]
    bcstm_save("pcm16.bcstm", bcstm(1, waves, 64, 32, 42, 21, loop=0), ffmpeg=False)
    bcstm_fields(["round.bcstm", "whole.bcstm", "pcm8.bcstm", "pcm16.bcstm"])


bcstm_fixtures()
