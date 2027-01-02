"""DSP-ADPCM helpers, shared by the fixtures of DSP-ADPCM, BCSTM, BCWAV and STRM."""

import pathlib
import subprocess
import tempfile
from struct import pack


# Reference decoders: vgmstream r2023 (`vgmstream-cli` on PATH, or named by VGMSTREAM_CLI), and
# ffmpeg 6.1.1. ffmpeg does not round the predicted sample, so it only agrees exactly on
# coefficients that are multiples of 2048.


def dsp_reference(tool, name, data):
    """The 16-bit samples that `tool` decodes from a file called `name`."""
    import array, os, sys, wave

    with tempfile.TemporaryDirectory() as tmp:
        source, target = pathlib.Path(tmp) / name, pathlib.Path(tmp) / "out.wav"
        source.write_bytes(data)
        if tool == "ffmpeg":
            command = ["ffmpeg", "-v", "error", "-i", source, "-c:a", "pcm_s16le", target]
        else:
            command = [os.environ.get("VGMSTREAM_CLI", "vgmstream-cli"), "-i", "-o", target, source]
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        with wave.open(str(target)) as w:
            assert w.getsampwidth() == 2
            samples = array.array("h", w.readframes(w.getnframes()))
    if sys.byteorder == "big":
        samples.byteswap()
    return samples.tobytes()


def dsp_frames(rng, samples):
    """Random frames. Any bytes decode, as long as the pair number is below 8."""
    data = bytearray()
    while len(data) < (samples + 13) // 14 * 8:
        data.append(rng.randrange(8) << 4 | rng.randrange(13))
        data += rng.randbytes(7)
    return bytes(data)


def dsp_file(samples, coefs, history, frames):
    """A mono .dsp file: the header is big-endian."""
    head = pack(">IIIHHIII", samples, samples // 14 * 16 + samples % 14 + 2, 32000, 0, 0, 2, 0, 2)
    head += pack(">16hHHhh", *coefs, 0, frames[0], *history)
    return head.ljust(0x60, b"\0") + frames


def dsp_as_cstm(samples, coefs, history, frames):
    """The same sound as a mono BCSTM of one block, which is what ffmpeg can open."""
    size = samples // 14 * 8 + (samples % 14 and 1 + (samples % 14 + 1) // 2)
    padded = (size + 31) // 32 * 32
    stream = pack("<4B11I", 2, 0, 1, 0, 32000, 0, samples, 1, padded, samples, size, samples, padded, 4, samples)
    stream += pack("<HHI", 0x1F00, 0, 0x18)
    table = pack("<IHHI", 1, 0x4102, 0, 12) + pack("<HHI", 0x300, 0, 8) + pack("<16h14x", *coefs)
    info = pack("<HHI", 0x4100, 0, 24) + bytes(8) + pack("<HHI", 0x101, 0, 24 + len(stream)) + stream + table
    blocks = [(b"INFO", info), (b"SEEK", pack("<2h", *history)), (b"DATA", bytes(0x18) + frames[:size])]
    blocks = [magic + pack("<I", (len(body) + 39) // 32 * 32) + body.ljust((len(body) + 39) // 32 * 32 - 8, b"\0")
              for magic, body in blocks]
    refs, at = b"", 0x40
    for kind, block in enumerate(blocks):
        refs += pack("<HHII", 0x4000 + kind, 0, at, len(block))
        at += len(block)
    head = b"CSTM" + pack("<HHIIHH", 0xFEFF, 0x40, 0x02000000, at, 3, 0) + refs
    return head.ljust(0x40, b"\0") + b"".join(blocks)
