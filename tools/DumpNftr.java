import io.github.turtleisaac.nds4j.images.NitroFont;
import java.nio.file.Files;
import java.nio.file.Paths;

/**
 * DumpNftr FILE...: prints what Nds4j's NitroFont reads (github.com/turtleisaac/Nds4j, commit d6d1148), one
 * line for each field, map and width block, for each mapped code, for each glyph's widths and for a checksum of
 * its pixels. Run by tools/make_fixtures.py. Nds4j is not part of this repository.
 */
public class DumpNftr {
    public static void main(String[] args) throws Exception {
        for (String path : args) {
            NitroFont font = new NitroFont(Files.readAllBytes(Paths.get(path)));
            NitroFont.FontInfo f = font.getFontInfo();
            NitroFont.GlyphData g = font.getGlyphData();
            boolean ext = f.getHeight() >= 0;
            System.out.printf("finf type %d line_feed %d default %d %d,%d,%d encoding %d", f.getFontType(), f.getLineFeed(),
                    f.getDefaultCharIndex(), f.getDefaultLeft(), f.getDefaultGlyphWidth(), f.getDefaultCharWidth(), f.getEncoding());
            System.out.println(ext ? String.format(" height %d width %d ascent %d", f.getHeight(), f.getWidth(), f.getAscent())
                    : " height - width - ascent -");
            System.out.printf("cglp cell %dx%d size %d baseline %d max_width %d depth %d rotation %d glyphs %d%n", g.getCellWidth(),
                    g.getCellHeight(), g.getCellSize(), g.getBaselinePos(), g.getMaxCharWidth(), g.getBpp(), g.getFlags(), g.getNumGlyphs());
            for (NitroFont.WidthGroup w : font.getWidthGroups()) System.out.printf("cwdh %d %d%n", w.getIndexBegin(), w.getIndexEnd());
            for (NitroFont.CharMap m : font.getCharMaps()) System.out.printf("cmap %d %d %d%n", m.getCodeBegin(), m.getCodeEnd(), m.getMapType());
            for (int c = 0; c < 0x10000; c++) {
                int i = font.getGlyphIndex(c);
                if (i >= 0) System.out.printf("code %d glyph %d%n", c, i);
            }
            int max = (1 << g.getBpp()) - 1;
            for (int i = 0; i < g.getNumGlyphs(); i++) {
                int[] w = font.widthsFor(i);
                if (w == null) System.out.printf("width %d -%n", i);
                else System.out.printf("width %d %d %d %d%n", i, w[0], w[1], w[2]);
                long h = 0x811C9DC5L;
                for (int p : g.getGlyphPixels(i)) h = ((h ^ (p * max / 255)) * 0x01000193L) & 0xFFFFFFFFL;
                System.out.printf("pixels %d %08x%n", i, h);
            }
        }
    }
}
