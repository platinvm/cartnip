"""3DS models: CGFX and BCH."""

import pathlib
import shutil
import subprocess
import tempfile

from .common import TOOLS, save


# SPICA (gdkchan, Unlicense, C#; the commit is recorded in the pull request) writes the files with
# its own writers and reads them back: `SpicaRef make` writes one texture of each format at two sizes
# (random pixels) as CGFX and as BCH, and `SpicaRef dump` prints what SPICA reads from a file
# (dictionaries with names, textures with size, format, mip levels and a hash of the pixels). The
# `.spica` file beside each fixture is that dump. Needs SPICA_DIR (a SPICA checkout) and `dotnet`
# (DOTNET, or on PATH).
def spica_ref(*args, build=[]):
    import os

    src = TOOLS / "SpicaRef"
    dotnet = os.environ.get("DOTNET", "dotnet")
    if not build:
        out = pathlib.Path(tempfile.mkdtemp())
        proj = out / "proj"
        shutil.copytree(src, proj)
        subprocess.run([dotnet, "build", "-c", "Release", "-o", str(out / "bin"), "-v", "q",
                        f"-p:SpicaDir={os.environ['SPICA_DIR']}", str(proj)], check=True, capture_output=True)
        build.append(out / "bin" / "SpicaRef.dll")
    return subprocess.run([dotnet, str(build[0]), *map(str, args)], check=True, capture_output=True, text=True).stdout


def spica_fixtures(extension, pick):
    """Copies the files of `SpicaRef make` with the given extension whose name `pick` accepts, with
    their dumps."""
    with tempfile.TemporaryDirectory() as tmp:
        spica_ref("make", tmp)
        for path in sorted(pathlib.Path(tmp).glob("*." + extension)):
            if pick(path.stem):
                save(f"{extension}_{path.name}", path.read_bytes())
                dump = spica_ref("dump", path)
                assert "\nerror\n" not in dump, path
                save(f"{extension}_{path.stem}.spica", dump.split("\n", 1)[1].encode())


def cgfx_fixtures():
    big = ("rgba8_32x24", "etc1_32x24", "la4_32x24")
    spica_fixtures("cgfx", lambda name: name.endswith("16x8") or name in big + ("many", "mips", "empty"))


cgfx_fixtures()


def bch_fixtures():
    big = ("rgba8_32x24", "etc1_32x24", "la4_32x24")
    older = ("many_v7", "many_v8", "many_v20")
    spica_fixtures("bch", lambda name: name.endswith("16x8") or name in big + older + ("many", "mips", "empty"))


bch_fixtures()
