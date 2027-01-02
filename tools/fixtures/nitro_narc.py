"""Nitro sections."""

from struct import pack

import ndspy.fnt
import ndspy.narc

from .common import rng, save
from . import tiles  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


# A NARC has the 16-byte header and tagged sections (BTAF, BTNF, GMIF) that NCLR and the other DS
# graphics files have. ndspy writes it and reads it back; `nitro.files` holds what it found inside,
# each file after its length.
narc_files = [b"first", b"", bytes(rng.randrange(256) for _ in range(77)), b"last!"]
names = ndspy.fnt.Folder(files=["a", "b", "c", "d"], firstID=0)
narc = save("nitro.narc", ndspy.narc.NARC.fromFilesAndNames(narc_files, names).save())
assert ndspy.narc.NARC(narc).files == narc_files
save("nitro.files", b"".join(pack("<I", len(f)) + f for f in narc_files))
