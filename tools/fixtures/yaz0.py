"""Yaz0."""

import random

from .common import fields, save
from ._szs_ref import szs_ref


# Files written by the encoders of szs, the yaz0 crate, oead 1.3.0 (`oead.yaz0.compress`) and gclib
# (`Yaz0.compress`, MIT, github.com/LagoLunatic/gclib, gclib/yaz0_yay0.py and gclib/fs_helpers.py at
# commit dff7278; GCLIB names the checkout folder), all of which must read each one back to its input.
# yaz0.pack holds the inputs, then the blocks; yaz0.fields lists them: `plain name offset length`,
# `block name encoder offset length`.
def yaz0_fixtures():
    import os, sys

    sys.path.insert(0, os.environ["GCLIB"])
    from io import BytesIO
    from gclib.yaz0_yay0 import Yaz0
    import oead

    r = random.Random(41)
    words = [bytes(r.randrange(256) for _ in range(r.randrange(1, 9))) for _ in range(40)]
    far = bytes(r.randrange(256) for _ in range(4096))
    inputs = {
        "words": b"".join(r.choice(words) for _ in range(1200)) + b"end",
        # Runs of 273 or more need the three-byte match, and 2 to 17 the two-byte one.
        "runs": b"\7" * 5000 + b"ab" * 300 + b"\0" * 20 + b"xyz" * 5,
        "far": far + far + b"x",
        "noise": bytes(r.randrange(256) for _ in range(300)),
        "one": b"x",
        "empty": b"",
    }
    everything = ["szs-worst", "szs-mkw", "szs-mk8", "szs-libyaz0", "szs-ctlib", "szs-haroohie",
                  "crate-naive", "crate-lookahead", "oead-0", "oead-7", "oead-9", "gclib"]
    few = ["szs-mkw", "crate-lookahead", "oead-7", "gclib"]
    use = {"far": few, "noise": few}

    def encode(encoder, data):
        if encoder == "gclib":
            return Yaz0.compress(BytesIO(data)).getvalue()
        kind, arg = encoder.split("-")
        if kind == "szs":
            return szs_ref("szs-yaz0-enc", data, arg)
        if kind == "crate":
            return szs_ref("crate-yaz0-enc", data, arg)
        return bytes(oead.yaz0.compress(data, 0, int(arg)))

    pack, lines = bytearray(), []
    for name, data in inputs.items():
        lines.append(("plain", name, len(pack), len(data)))
        pack += data
    for name, data in inputs.items():
        for encoder in use.get(name, everything):
            block = encode(encoder, data)
            assert block[:4] == b"Yaz0" and int.from_bytes(block[4:8], "big") == len(data)
            # Every reader reads it back. The crate's own reader fails on some empty blocks.
            assert szs_ref("szs-yaz0-dec", block) == data, (name, encoder)
            assert bytes(oead.yaz0.decompress(block)) == data, (name, encoder)
            assert Yaz0.decompress(BytesIO(block)).getvalue() == data, (name, encoder)
            if data:
                assert szs_ref("crate-yaz0-dec", block) == data, (name, encoder)
            lines.append(("block", name, encoder, len(pack), len(block)))
            pack += block
    # The alignment oead puts in the header (bytes 8 to 11) is not read.
    aligned = bytes(oead.yaz0.compress(inputs["words"], 128, 7))
    assert aligned[8:12] == (128).to_bytes(4, "big") and szs_ref("szs-yaz0-dec", aligned) == inputs["words"]
    lines.append(("block", "words", "oead-7-aligned-128", len(pack), len(aligned)))
    pack += aligned
    save("yaz0.pack", bytes(pack))
    fields("yaz0.fields", lines)


yaz0_fixtures()
