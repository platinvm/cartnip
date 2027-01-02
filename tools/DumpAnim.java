import io.github.turtleisaac.nds4j.g3d.*;
import java.nio.file.*;
import java.util.*;

/**
 * DumpAnim KIND FILE...: prints what Nds4j reads from animation files (KIND is nsbca, nsbta,
 * nsbtp, nsbma or nsbva), in the text format of the tests of each cartnip crate. A line "== FILE" comes
 * first for each file, and "error" instead of the rest if Nds4j fails. Frames are sampled up to the
 * last multiple of 4 below the frame count: after it, files store the values one by one and Nds4j does
 * not read them that way.
 */
public class DumpAnim {
    static String f(double v) {
        String s = String.format(Locale.ROOT, "%.5f", v);
        return s.equals("-0.00000") ? "0.00000" : s;
    }

    static int last(int frames) {
        return frames == 0 ? -1 : (frames - 1) & ~3;
    }

    public static void main(String[] args) throws Exception {
        String kind = args[0];
        for (int a = 1; a < args.length; a++) {
            StringBuilder s = new StringBuilder();
            s.append("== ").append(args[a]).append('\n');
            try {
                byte[] data = Files.readAllBytes(Paths.get(args[a]));
                switch (kind) {
                    case "nsbca": nsbca(new SkeletalAnimationSet(data), s); break;
                    case "nsbta": nsbta(new TextureSrtAnimationSet(data), s); break;
                    case "nsbtp": nsbtp(new TexturePatternAnimationSet(data), s); break;
                    case "nsbma": nsbma(new MaterialColorAnimationSet(data), s); break;
                    case "nsbva": nsbva(new VisibilityAnimationSet(data), s); break;
                    default: throw new IllegalArgumentException(kind);
                }
            } catch (Throwable t) {
                s = new StringBuilder("== " + args[a] + "\nerror\n");
            }
            System.out.print(s);
        }
    }

    static void nsbca(SkeletalAnimationSet set, StringBuilder s) {
        for (SkeletalAnimationSet.Animation an : set.getAnimations()) {
            s.append("animation ").append(an.getName()).append(" frames ").append(an.getFrameCount()).append('\n');
            int i = 0;
            for (SkeletalAnimationSet.NodeAnim n : an.getNodes()) {
                s.append("track ").append(i++).append('\n');
                for (int part = 0; part < 3; part++) {
                    String tag = part == 0 ? "t" : part == 1 ? "r" : "s";
                    double[] probe = part == 0 ? n.translationAt(0) : part == 1 ? n.rotationAt(0) : n.scaleAt(0);
                    if (probe == null) { s.append(tag).append(" bind\n"); continue; }
                    // A part that is left out reads as its neutral value: the tests know which is which.
                    for (int fr = 0; fr <= last(an.getFrameCount()); fr++) {
                        double[] v = part == 0 ? n.translationAt(fr) : part == 1 ? n.rotationAt(fr) : n.scaleAt(fr);
                        s.append(tag).append(' ').append(fr);
                        if (part == 1) {
                            // Stored for row vectors, printed for column vectors.
                            for (int r = 0; r < 3; r++) for (int c = 0; c < 3; c++) s.append(' ').append(f(v[c * 3 + r]));
                        } else {
                            for (double x : v) s.append(' ').append(f(x));
                        }
                        s.append('\n');
                    }
                }
            }
        }
    }

    static void nsbta(TextureSrtAnimationSet set, StringBuilder s) {
        for (TextureSrtAnimationSet.Animation an : set.getAnimations()) {
            s.append("animation ").append(an.getName()).append(" frames ").append(an.getFrameCount()).append('\n');
            for (TextureSrtAnimationSet.MaterialSrt m : an.getMaterials()) {
                s.append("material ").append(m.getName()).append('\n');
                for (int fr = 0; fr <= last(an.getFrameCount()); fr++) {
                    s.append("c ").append(fr).append(' ').append(f(m.scaleSAt(fr))).append(' ').append(f(m.scaleTAt(fr)));
                    // Only the stored frames of every curve are the same as ours: a rotation is
                    // blended as an angle here, and as (sin, cos) there.
                    s.append(' ').append(fr % 4 == 0 ? f(m.rotationAt(fr)) : "-");
                    s.append(' ').append(f(m.transSAt(fr))).append(' ').append(f(m.transTAt(fr))).append('\n');
                }
            }
        }
    }

    static void nsbtp(TexturePatternAnimationSet set, StringBuilder s) {
        for (TexturePatternAnimationSet.Animation an : set.getAnimations()) {
            s.append("animation ").append(an.getName()).append(" frames ").append(an.getFrameCount()).append('\n');
            for (TexturePatternAnimationSet.MaterialPattern m : an.getMaterials()) {
                s.append("material ").append(m.getName()).append('\n');
                for (Map.Entry<Integer, TexturePatternAnimationSet.TexturePalette> e : m.getKeyframes().entrySet())
                    s.append("k ").append(e.getKey()).append(' ').append(e.getValue().getTexture()).append(' ')
                     .append(e.getValue().getPalette()).append('\n');
                // What it shows at the first 40 frames, every 16th one and the last.
                for (int fr = 0; fr < an.getFrameCount(); fr++) {
                    if (fr >= 40 && fr % 16 != 0 && fr != an.getFrameCount() - 1) continue;
                    TexturePatternAnimationSet.TexturePalette tp = m.at(fr);
                    s.append("a ").append(fr).append(' ');
                    s.append(tp == null ? "-" : tp.getTexture() + " " + tp.getPalette()).append('\n');
                }
            }
        }
    }

    static void nsbma(MaterialColorAnimationSet set, StringBuilder s) {
        for (MaterialColorAnimationSet.Animation an : set.getAnimations()) {
            s.append("animation ").append(an.getName()).append(" frames ").append(an.getFrameCount()).append('\n');
            for (MaterialColorAnimationSet.MaterialColor m : an.getMaterials()) {
                s.append("material ").append(m.getName()).append('\n');
                String[] tags = {"diffuse", "ambient", "specular", "emission"};
                MaterialColorAnimationSet.ColorChannel[] c = {m.getDiffuse(), m.getAmbient(), m.getSpecular(), m.getEmission()};
                for (int k = 0; k < 4; k++) {
                    s.append(tags[k]).append(c[k].isConstant() ? " constant" : " frames");
                    for (int fr = 0; fr < (c[k].isConstant() ? 1 : an.getFrameCount()); fr++) s.append(' ').append(c[k].rawAt(fr));
                    s.append('\n');
                }
                s.append("alpha").append(m.getAlpha().isConstant() ? " constant" : " frames");
                for (int fr = 0; fr < (m.getAlpha().isConstant() ? 1 : an.getFrameCount()); fr++) s.append(' ').append(m.getAlpha().at(fr));
                s.append('\n');
            }
        }
    }

    static void nsbva(VisibilityAnimationSet set, StringBuilder s) {
        for (VisibilityAnimationSet.Animation an : set.getAnimations()) {
            s.append("animation ").append(an.getName()).append(" frames ").append(an.getFrameCount())
             .append(" nodes ").append(an.getNodeCount()).append('\n');
            for (int fr = 0; fr < an.getFrameCount(); fr++) {
                s.append("f ").append(fr).append(' ');
                for (int n = 0; n < an.getNodeCount(); n++) s.append(an.isVisible(n, fr) ? '1' : '0');
                s.append('\n');
            }
        }
    }
}
