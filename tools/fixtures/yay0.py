"""Yay0."""

import random

from .common import fields, save
from ._szs_ref import szs_ref


# Files written by the six Yay0 encoders of szs (which convert their Yaz0 output) and by gclib's
# `Yay0.compress` (MIT, github.com/LagoLunatic/gclib, gclib/yaz0_yay0.py and gclib/fs_helpers.py at
# commit dff7278; GCLIB names the checkout folder), which both szs and gclib must read back to the
# input. yay0.pack and yay0.fields are laid out as yaz0.pack and yaz0.fields are.
def yay0_fixtures():
    import os, sys

    sys.path.insert(0, os.environ["GCLIB"])
    from io import BytesIO
    from gclib.yaz0_yay0 import Yay0

    r = random.Random(43)
    words = [bytes(r.randrange(256) for _ in range(r.randrange(1, 9))) for _ in range(40)]
    far = bytes(r.randrange(256) for _ in range(4096))
    inputs = {
        "words": b"".join(r.choice(words) for _ in range(1200)) + b"end",
        "runs": b"\7" * 5000 + b"ab" * 300 + b"\0" * 20 + b"xyz" * 5,
        "far": far + far + b"x",
        "noise": bytes(r.randrange(256) for _ in range(300)),
        "one": b"x",
        "empty": b"",
    }
    szs = ["worst", "mkw", "mk8", "libyaz0", "ctlib", "haroohie"]
    pack, lines = bytearray(), []
    for name, data in inputs.items():
        lines.append(("plain", name, len(pack), len(data)))
        pack += data
    for name, data in inputs.items():
        blocks = {f"szs-{a}": szs_ref("szs-yay0-enc", data, a) for a in szs if name not in ("far", "noise") or a == "mkw"}
        blocks["gclib"] = Yay0.compress(BytesIO(data)).getvalue()
        for encoder, block in blocks.items():
            assert block[:4] == b"Yay0" and int.from_bytes(block[4:8], "big") == len(data)
            assert szs_ref("szs-yay0-dec", block) == data, (name, encoder)
            assert Yay0.decompress(BytesIO(block)).getvalue() == data, (name, encoder)
            lines.append(("block", name, encoder, len(pack), len(block)))
            pack += block
    save("yay0.pack", bytes(pack))
    fields("yay0.fields", lines)


yay0_fixtures()
