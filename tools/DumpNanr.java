import io.github.turtleisaac.nds4j.images.CellAnimation;
import java.nio.file.Files;
import java.nio.file.Paths;

/**
 * DumpNanr FILE...: prints what Nds4j's CellAnimation reads (github.com/turtleisaac/Nds4j, commit d6d1148): the
 * animations with their name, element kind, flags, play mode and loop start, and each frame's duration, cell,
 * translation, rotation and scale. Run by tools/make_fixtures.py. Nds4j is not part of this repository.
 */
public class DumpNanr {
    public static void main(String[] args) throws Exception {
        for (String path : args) {
            System.out.println("file " + path);
            CellAnimation anim;
            try {
                anim = new CellAnimation(Files.readAllBytes(Paths.get(path)));
            } catch (RuntimeException e) {
                System.out.println("error " + e.getMessage());
                continue;
            }
            CellAnimation.Animation[] all = anim.getAnimations();
            System.out.println("animations " + all.length);
            for (int i = 0; i < all.length; i++) {
                CellAnimation.Animation a = all[i];
                CellAnimation.Animation.Frame[] frames = a.getFrames();
                System.out.printf("anim %d name %s element %d flags %d mode %d loop %d frames %d%n", i, a.getName(), a.getElement(),
                        a.getType() >> 16, a.getMode(), a.getLoopStartFrame(), frames.length);
                for (CellAnimation.Animation.Frame f : frames) {
                    StringBuilder line = new StringBuilder(String.format(" frame duration %d cell %d", f.getDuration(), f.getCellIndex()));
                    if (a.getElement() != CellAnimation.ELEMENT_INDEX) line.append(String.format(" move %d %d", f.getTranslateX(), f.getTranslateY()));
                    if (a.getElement() == CellAnimation.ELEMENT_SRT)
                        line.append(String.format(" turn %d scale %d %d", f.getRotation(), Math.round(f.getScaleX() * 4096), Math.round(f.getScaleY() * 4096)));
                    System.out.println(line);
                }
            }
        }
    }
}
