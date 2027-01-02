"""cut.py SRC OUT: copies, unchanged, the declarations of Switch-Toolbox's layout animation (BCLAN.cs, and from
Common.cs the animation classes, the keyframe and the target enums) into OUT, for the project next to it."""
import pathlib, re, shutil, sys
src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
layout = src / "File_Format_Library/FileFormats/Layout"
out.mkdir(parents=True, exist_ok=True)
shutil.copy(layout / "CTR/BCLAN.cs", out / "BCLAN.cs")
lines = (layout / "Common.cs").read_text(encoding="utf-8-sig").split("\n")
wanted = ["AnimationTarget", "LPATarget", "LTSTarget", "LVITarget", "LVCTarget", "LMCTarget", "LTPTarget", "CurveType",
          "BxlanPAT1", "BxlanPAI1", "BxlanPaiEntry", "BxlanPaiTag", "LPATagEntry", "LTSTagEntry", "LVITagEntry", "LVCTagEntry",
          "LMCTagEntry", "LTPTagEntry", "BxlanPaiTagEntry", "KeyFrame", "SectionCommon", "BXLAN"]
body = []
for name in wanted:
    i = next(k for k, l in enumerate(lines) if re.match(rf"    public (class|enum) {name}\b", l))
    j = next(k for k in range(i, len(lines)) if lines[k].rstrip() in ("    }", "    };"))
    body.append("\n".join(lines[i:j + 1]))
text = "\n\n".join(body)
# The one member of SectionCommon that the harness needs to see from outside the assembly.
(out / "Common.cs").write_text("using System;\nusing System.Collections.Generic;\nusing System.ComponentModel;\nusing System.Linq;\nusing Toolbox.Library.IO;\n"
                               "namespace LayoutBXLYT\n{\n" + text + "\n}\n")
