"""What the DS 3D animation fixtures share: the G3D container and dictionary writers, and the run of Nds4j."""

import pathlib
import subprocess
import tempfile
from struct import pack

from .common import OUT, TOOLS, save


def g3d_dictionary(entries):
    size = len(entries[0][1])
    tree = 12 + 4 * len(entries)
    body = b"".join(d for _, d in entries) + b"".join(n.encode().ljust(16, b"\0") for n, _ in entries)
    head = pack("<BBHHHI", 0, len(entries), tree + 4 + len(body), 8, tree, 0x17F).ljust(tree, b"\0")
    return head + pack("<HH", size, 4 + size * len(entries)) + body


def g3d_file(magic, tag, items):
    """A file of one block, `tag`, that holds a dictionary of the animations `items`, (name, data)."""
    at = 8 + len(g3d_dictionary([(n, bytes(4)) for n, _ in items]))
    entries = []
    for name, data in items:
        entries.append((name, pack("<I", at)))
        at += len(data)
    block = tag + pack("<I", at) + g3d_dictionary(entries) + b"".join(d for _, d in items)
    return magic + pack("<HHIHH", 0xFEFF, 1, 20 + len(block), 16, 1) + pack("<I", 20) + block


def g3d_dump(kind, names):
    import os

    classpath = os.environ["NDS4J_G3D"]
    java = pathlib.Path(os.environ.get("JAVA_HOME", "")) / "bin"
    java, javac = (str(java / x) if (java / x).exists() else x for x in ("java", "javac"))
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([javac, "-cp", classpath, "-d", tmp, str(TOOLS / "DumpAnim.java")], check=True)
        dump = subprocess.run([java, "-cp", f"{classpath}:{tmp}", "DumpAnim", kind, *(str(OUT / n) for n in names)],
                              check=True, capture_output=True, text=True).stdout
    assert "error" not in dump
    for name in names:
        head = f"== {OUT / name}\n"
        save(name + ".dump", dump.split(head, 1)[1].split("== ", 1)[0].encode())


def g3d_count(frames, step):
    """How many values a curve stores: every step frames, then every frame after the last multiple."""
    return (frames - 1) // step + 1 + (frames - 1) % step if frames else 0
