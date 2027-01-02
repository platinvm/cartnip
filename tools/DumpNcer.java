import io.github.turtleisaac.nds4j.images.CellBank;
import java.lang.reflect.*;
import java.nio.file.*;

/**
 * DumpNcer FILE...: prints what Nds4j's CellBank (io.github.turtleisaac:Nds4j 1.0.0) reads, one line
 * per cell and object. Run by tools/make_fixtures.py. Nds4j is not part of this repository.
 */
public class DumpNcer {
    static Object get(Object o, String f) throws Exception {
        Field x = o.getClass().getDeclaredField(f); x.setAccessible(true); return x.get(o);
    }
    public static void main(String[] args) throws Exception {
        for (String a : args) {
            StringBuilder s = new StringBuilder();
            try {
                CellBank bank = new CellBank(Files.readAllBytes(Paths.get(a)));
                int bankType = (int) get(bank, "bankType");
                Object[] cells = (Object[]) get(bank, "cells");
                s.append("cells ").append(cells.length).append("\n");
                for (Object c : cells) {
                    Object[] oams = (Object[]) get(c, "oams");
                    s.append("cell ").append(oams.length);
                    if (bankType != 0)
                        s.append(" bounds ").append(get(c, "minX")).append(' ').append(get(c, "minY")).append(' ')
                         .append(get(c, "maxX")).append(' ').append(get(c, "maxY"));
                    s.append("\n");
                    for (Object o : oams) {
                        int[] size = CellBank.getOamSize((CellBank.Cell.OAM) o);
                        boolean rot = (boolean) get(o, "rotation");
                        int rs = (int) get(o, "rotationScaling");
                        boolean dbl = rot && (boolean) get(o, "sizeDisable");
                        s.append(" obj x ").append(get(o, "xCoord")).append(" y ").append(get(o, "yCoord"))
                         .append(" size ").append(size[0]).append('x').append(size[1])
                         .append(" affine ").append(rot ? 1 : 0).append(" double ").append(dbl ? 1 : 0)
                         .append(" flipx ").append(!rot && (rs & 8) != 0 ? 1 : 0)
                         .append(" flipy ").append(!rot && (rs & 16) != 0 ? 1 : 0)
                         .append(" bpp8 ").append((int) get(o, "colors") == 256 ? 1 : 0)
                         .append(" tile ").append(get(o, "tileOffset"))
                         .append(" pal ").append(get(o, "palette")).append("\n");
                    }
                }
            } catch (Throwable t) { s.append("error\n"); }
            System.out.print("file " + Paths.get(a).getFileName() + "\n" + s);
        }
    }
}
