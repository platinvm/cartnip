// DumpNftrNinty FILE...: prints what NintyFont's NFTR classes (hadashisora/NintyFont, commit 38af946) read
// from each file, following the order of NitroFontResource's constructor. Built by tools/make_fixtures.py
// (see its nftr_fixtures); NintyFont is not part of this repository.
#include <cstdio>
#include <map>
#include <vector>
#include "binarytools/binaryreader.h"
#include "nftr.h"
#include "finf.h"
#include "cglp.h"
#include "CWDH/cwdh.h"
#include "CMAP/cmap.h"
using namespace NintyFont::NTR;
namespace NintyFont::NTR { bool isValidBlockOffset(uint32_t, uint32_t, uint32_t, BinaryTools::BinaryReader *); }

static void dump(const char *path)
{
    BinaryTools::BinaryReader br(path, true);
    br.readEndiannessByte();
    size_t size = br.getTrueFileSize();
    br.setPosition(0);
    Format::NFTR nftr(&br);
    nftr.validateSignature();
    br.setPosition(nftr.ptrInfo);
    Format::FINF finf(&br);
    finf.validateSignature();
    br.setPosition(finf.ptrGlyph - 8U);
    if (finf.fontType != 0) throw std::runtime_error("font type");
    Format::CGLP cglp(&br, nftr.version > 0x1000);
    cglp.validateSignature();
    std::vector<Format::CWDH *> cwdhs;
    std::vector<Format::CharWidths *> widths;
    uint32_t next = finf.ptrWidth - 8;
    while (isValidBlockOffset(next, 0x43574448U, size, &br)) {
        auto *c = new Format::CWDH(&br);
        cwdhs.push_back(c);
        c->validateSignature();
        c->readEntries(&br);
        widths.insert(widths.end(), c->entries->begin(), c->entries->end());
        next = c->ptrNext - 8;
    }
    std::vector<Format::CMAP *> cmaps;
    std::vector<Format::CMAPEntry *> entries;
    next = finf.ptrMap - 8;
    while (isValidBlockOffset(next, 0x434D4150U, size, &br)) {
        auto *c = new Format::CMAP(&br);
        cmaps.push_back(c);
        c->validateSignature();
        c->readEntries(&br);
        entries.insert(entries.end(), c->entries->begin(), c->entries->end());
        next = c->ptrNext - 8;
    }
    // NitroFontResource: a cell bigger than its bitmap starts with the widths (the fonts of Pokemon Black).
    bool inlineWidths = cglp.cellSize != (uint16_t)((cglp.cellWidth * cglp.cellHeight * cglp.bpp + 7) / 8);
    uint32_t count = (cglp.length - 0x10) / cglp.cellSize;
    printf("version 0x%04x\n", nftr.version);
    bool ext = finf.length == 0x20;
    printf("finf type %d line_feed %d default %d %d,%d,%d encoding %d", finf.fontType, finf.lineFeed, finf.defaultCharIndex,
           finf.defaultWidths->left, finf.defaultWidths->glyphWidth, finf.defaultWidths->charWidth, finf.encoding);
    if (ext) printf(" height %d width %d ascent %d\n", finf.height, finf.width, finf.ascent); else printf(" height - width - ascent -\n");
    printf("cglp cell %dx%d size %d baseline %d max_width %d depth %d rotation %d glyphs %u\n", cglp.cellWidth, cglp.cellHeight,
           cglp.cellSize, cglp.baselinePos, cglp.maxCharWidth, cglp.bpp, cglp.flags, count);
    printf("inline_widths %d\n", inlineWidths ? 1 : 0);
    for (auto *c : cwdhs) printf("cwdh %u %u\n", c->indexBegin, c->indexEnd);
    for (auto *c : cmaps) printf("cmap %u %u %u\n", c->codeBegin, c->codeEnd, c->mappingMethod);
    // First map that has a code wins.
    std::map<uint16_t, uint16_t> codes;
    for (auto *e : entries) codes.emplace(e->code, e->index);
    for (auto &p : codes) printf("code %u glyph %u\n", p.first, p.second);
    for (uint32_t g = 0; g < count; g++) {
        if (inlineWidths) {
            br.setPosition(cglp.bitmapPtr + (size_t)cglp.cellSize * g);
            Format::CharWidths w(&br);
            printf("width %u %d %d %d\n", g, w.left, w.glyphWidth, w.charWidth);
        } else if (g < widths.size()) {
            printf("width %u %d %d %d\n", g, widths[g]->left, widths[g]->glyphWidth, widths[g]->charWidth);
        } else printf("width %u -\n", g);
    }
}

int main(int argc, char **argv)
{
    for (int i = 1; i < argc; i++) {
        try { dump(argv[i]); } catch (std::exception &e) { printf("error %s\n", e.what()); return 1; }
    }
    return 0;
}
