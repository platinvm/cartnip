"""CBMD."""

import pathlib
import random
import subprocess
import tempfile
from struct import pack

from .common import OUT, save


# Written here, as no installed tool writes a CBMD. The 3dstool banner reader (commit 3771ae9, the
# `CBanner` class and its LZ77 code built with a 5-line main, BANNER_REF names the program; it is
# what `3dstool -x` runs on a banner) reads each file back: the models it writes must be the ones
# put in, and the sound it writes must be the CWAV. Uses bcwav from the BCWAV section.
def cbmd(models, sound, order=None):
    """A CBMD. `models` is a list of (slot, data), written in the order of `order` (default: as given)."""
    import nlzss11

    offsets, body = [0] * 31, b""
    for slot, data in [models[i] for i in (order or range(len(models)))]:
        offsets[slot] = 0x88 + len(body)
        body += bytes(nlzss11.compress(data))
    body = body.ljust((len(body) + 31) // 32 * 32, b"\0")
    return b"CBMD" + pack("<I31II", 0, *offsets, 0x88 + len(body)) + body + sound


def cbmd_fixtures():
    import os

    rng = random.Random(17)
    # Text-like models, so that LZ11 finds matches, and one that it cannot compress.
    text = lambda n: b"".join(rng.choice([b"CGFX ", b"banner ", b"model ", b"\0\0\0\0", b"tex\x01\x02"]) for _ in range(n))
    sound = (OUT / "mono.bcwav").read_bytes()
    files = {
        "one.cbmd": ([(0, text(300))], sound, None),
        # Out of order, so that a model ends at the next offset that is bigger and not at the next one written.
        "many.cbmd": ([(0, text(200)), (3, rng.randbytes(90)), (9, text(120)), (30, text(60))], sound, [2, 0, 3, 1]),
        "silent.cbmd": ([(0, text(40)), (16, text(41))], b"", None),
    }
    for name, (models, wave, order) in files.items():
        data = save(name, cbmd(models, wave, order))
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run([os.environ["BANNER_REF"], OUT / name, tmp], check=True, stdout=subprocess.DEVNULL)
            for slot, model in models:
                assert (pathlib.Path(tmp) / f"banner{slot}.bcmdl").read_bytes() == model
                save(f"{name}.{slot}", model)
            assert (pathlib.Path(tmp) / "banner.bcwav").read_bytes() == wave


cbmd_fixtures()
