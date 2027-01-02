"""Runs tools/Pk3dsRef (GARC, DARC, PICA200 and BCLIM fixtures). Needs PK3DS_CTR (the folder pk3DS.Core/CTR of a pk3DS checkout) and `dotnet` (DOTNET, or on PATH)."""

import pathlib
import shutil
import subprocess
import tempfile

from .common import TOOLS


def pk3ds_ref(*args):
    import os

    src = TOOLS / "Pk3dsRef"
    dotnet = os.environ.get("DOTNET", "dotnet")
    with tempfile.TemporaryDirectory() as tmp:
        proj = pathlib.Path(tmp) / "proj"
        shutil.copytree(src, proj)
        subprocess.run([dotnet, "build", "-c", "Release", "-o", str(pathlib.Path(tmp) / "bin"), "-v", "q",
                        f"-p:Pk3dsCtr={os.environ['PK3DS_CTR']}", str(proj)], check=True, capture_output=True)
        return subprocess.run([dotnet, str(pathlib.Path(tmp) / "bin" / "Pk3dsRef.dll"), *map(str, args)],
                              check=True, capture_output=True, text=True).stdout
