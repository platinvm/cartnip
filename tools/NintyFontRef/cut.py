"""cut.py SRC OUT: copies the reading functions of NintyFont's cmap.cpp and charwidths.cpp, unchanged, into OUT."""
import re, sys, pathlib
src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
def funcs(path, names):
    lines = path.read_text(encoding="utf-8-sig").split("\n"); res = []
    for n in names:
        i = next(k for k, l in enumerate(lines) if l.startswith("    ") and not l.startswith("     ") and n in l and not l.strip().endswith(";"))
        j = next(k for k in range(i, len(lines)) if lines[k] == "    }")
        res.append("\n".join(lines[i:j + 1]))
    return "\n".join(res)
(out / "cmap_read.cpp").write_text('#include <stdexcept>\n#include "cmap.h"\nnamespace NintyFont::NTR::Format\n{\n' +
  funcs(src / "formats/NFTR/CMAP/cmap.cpp", ["CMAP::CMAP(BinaryTools::BinaryReader* br)", "CMAP::validateSignature()", "CMAP::readEntries(", "CMAP::~CMAP()"]) + "\n}\n")
(out / "cw_read.cpp").write_text('#include "charwidths.h"\nnamespace NintyFont::NTR::Format\n{\n' +
  funcs(src / "formats/NFTR/CWDH/charwidths.cpp", ["CharWidths::CharWidths(BinaryTools::BinaryReader *br)", "CharWidths::copy(", "CharWidths::CharWidths(int8_t", "CharWidths::~CharWidths()"]) + "\n}\n")

(out / "valid_read.cpp").write_text('#include <cstdint>\n#include "binarytools/binaryreader.h"\nnamespace NintyFont::NTR\n{\n' +
  funcs(src / "formats/NFTR/nitrofontresource.cpp", ["bool isValidBlockOffset(uint32_t offset, uint32_t blockMagic, uint32_t fileLen, BinaryTools::BinaryReader *br)"]) + "\n}\n")
