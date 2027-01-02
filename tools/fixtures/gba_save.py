"""GBA save libraries: ROMs that only hold the strings the save libraries leave."""

import os
import random
import subprocess
import tempfile
from pathlib import Path

from .common import save

# VBA-M's libretro port (src/libretro/libretro.cpp, GPL, commit 756d042) looks for these strings to choose
# the save memory. Its `find_string` and the block under "Autodetect save type is needed" are copied, by
# hand and outside this repository, into a small program that reads the files given as arguments and
# prints, for each, the kind it chose (`none`, `sram`, `eeprom`, `flash512`, `flash1m`) and 0 or 1 for the
# clock. Set VBAM_SCAN to that program. One ROM of each case is written, with no game data.
SCAN = os.environ["VBAM_SCAN"]


def gba_save_fixtures():
    r = random.Random(23)
    table = bytes(b for b in range(256) if b not in b"_SFEPRAMLHIT")

    def rom(size, *strings):
        data = bytearray(r.choice(table) for _ in range(size))
        for at, text in strings:
            at = at % size if at >= 0 else size + at
            data[at : at + len(text)] = text
        return bytes(data)

    cases = {
        "none": rom(0x400),
        "eeprom": rom(0x400, (0x100, b"EEPROM_V124")),
        "eeprom_end": rom(0x400, (-11, b"EEPROM_V124")),
        "eeprom_start": rom(0x400, (0, b"EEPROM_V111")),
        "sram": rom(0x400, (0x2A0, b"SRAM_V113")),
        "sram_fast": rom(0x400, (0x2A0, b"SRAM_F_V100")),
        "flash": rom(0x400, (0x80, b"FLASH_V126")),
        "flash512": rom(0x400, (0x80, b"FLASH512_V131")),
        "flash1m": rom(0x400, (0x80, b"FLASH1M_V103")),
        "rtc": rom(0x400, (0x30, b"SIIRTC_V001")),
        "rtc_end": rom(0x400, (-11, b"SIIRTC_V001")),
        "flash1m_rtc": rom(0x400, (0x30, b"SIIRTC_V001"), (0x200, b"FLASH1M_V102")),
        "eeprom_sram": rom(0x400, (0x30, b"SRAM_V112"), (0x200, b"EEPROM_V124")),
        "flash1m_sram": rom(0x400, (0x30, b"FLASH1M_V103"), (0x200, b"SRAM_V112")),
        "flash_eeprom": rom(0x400, (0x30, b"EEPROM_V120"), (0x200, b"FLASH_V126")),
        "flash_flash512": rom(0x400, (0x30, b"FLASH512_V131"), (0x200, b"FLASH_V126")),
        "sram_sram_fast": rom(0x400, (0x30, b"SRAM_F_V100"), (0x200, b"SRAM_V112")),
        "two_flash1m": rom(0x400, (0x30, b"FLASH1M_V102"), (0x200, b"FLASH1M_V103")),
        "big": rom(0x30000, (0x2FF00, b"FLASH1M_V103"), (0x20000, b"SIIRTC_V001")),
        # Lookalikes: the same text, but not what a library writes.
        "short_version": rom(0x400, (0x100, b"FLASH1M_V10x")),
        "letters": rom(0x400, (0x100, b"FLASH1M_Vabc")),
        "lowercase": rom(0x400, (0x100, b"flash1m_v103")),
        "name_only": rom(0x400, (0x100, b"SRAM_ saved")),
        "eeprom_name_only": rom(0x400, (0x100, b"EEPROM_")),
        "flash_name_only": rom(0x400, (0x100, b"FLASH1M_")),
        "rtc_no_version": rom(0x400, (0x100, b"SIIRTC_V")),
    }
    with tempfile.TemporaryDirectory() as tmp:
        blob, index, files = b"", [], []
        for name, data in cases.items():
            (Path(tmp) / name).write_bytes(data)
            files.append(str(Path(tmp) / name))
        out = subprocess.run([SCAN, *files], capture_output=True, text=True, check=True).stdout.split("\n")
        for (name, data), said in zip(cases.items(), out):
            index.append(f"{name} {len(blob)} {len(data)} {said}")
            blob += data
    save("gba_save.roms", blob)
    save("gba_save.index", ("\n".join(index) + "\n").encode())


gba_save_fixtures()
