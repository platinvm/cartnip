"""Patches: IPS, BPS and UPS."""

import os
import random
import subprocess
import tempfile
import zlib
from pathlib import Path

from .common import OUT, save

# Flips (Floating IPS, GPL-3, https://github.com/Alcaro/Flips, built with `make TARGET=cli`) writes the IPS
# and BPS patches and applies all three. UPS cannot be created by it (libups does not implement it),
# so this script writes the UPS patches itself, and Flips has to read them: what it gives back must be
# the target. Set FLIPS to the binary. Built from commit ff216a7.
FLIPS = os.environ["FLIPS"]


def flips(*args):
    r = subprocess.run([FLIPS, "--exact", *args], capture_output=True)
    return r.returncode == 0


def number(n):
    out = b""
    while True:
        x = n & 0x7F
        n >>= 7
        if n == 0:
            return out + bytes([0x80 | x])
        out += bytes([x])
        n -= 1


def crc(data):
    return zlib.crc32(data).to_bytes(4, "little")


def ups(source, target):
    # Runs of differing bytes, each with the count of equal bytes before it.
    body, i, last = b"", 0, 0
    n = max(len(source), len(target))
    get = lambda d, k: d[k] if k < len(d) else 0
    while i < n:
        if get(source, i) == get(target, i):
            i += 1
            continue
        body += number(i - last)
        while i < n and get(source, i) != get(target, i):
            body += bytes([get(source, i) ^ get(target, i)])
            i += 1
        # a differing run ends with a zero: the XOR of one more byte that is equal
        body += b"\0"
        i += 1
        last = i
    head = b"UPS1" + number(len(source)) + number(len(target)) + body
    head += crc(source) + crc(target)
    return head + crc(head)


def fix_crc(patch):
    """Puts the right CRC-32 of the patch itself in its last four bytes."""
    return patch[:-4] + crc(patch[:-4])


def run_flips(patch, source, tmp):
    """What Flips makes of `patch` applied to `source`: the bytes, or None if it refuses."""
    tmp = Path(tmp)
    (tmp / "p").write_bytes(patch)
    (tmp / "s").write_bytes(source)
    out = tmp / "o"
    out.unlink(missing_ok=True)
    return out.read_bytes() if flips("--apply", str(tmp / "p"), str(tmp / "s"), str(out)) and out.exists() else None


def patch_fixtures():
    r = random.Random(11)
    blob = lambda n: bytes(r.randrange(256) for _ in range(n))

    def base(n):
        # Some zeros, some repeats, some noise, so that every kind of action has something to do.
        out = b""
        while len(out) < n:
            out += r.choice([blob(r.randrange(1, 60)), bytes(r.randrange(1, 40)), blob(8) * r.randrange(2, 9)])
        return out[:n]

    def edit(data, *changes):
        data = bytearray(data)
        for at, new in changes:
            data[at : at + len(new)] = new
        return bytes(data)

    a = base(3000)
    b = base(70000)
    cases = {
        "edits": (a, edit(a, (5, b"xyz"), (700, blob(40)), (2990, b"\xff" * 10))),
        "runs": (a, edit(a, (100, b"\x00" * 300), (1000, b"\xaa" * 1500))),
        "grown": (a, a[:900] + blob(333) + a[900:] + bytes(200)),
        "shrunk": (a, a[:1200] + a[1900:2500]),
        "moved": (a, a[1500:] + a[:1500]),
        "big": (b, edit(b, (1000, blob(66000)), (69990, b"\x01" * 10))),
    }
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        for name, (src, tgt) in cases.items():
            save(f"patch_{name}.src", src)
            save(f"patch_{name}.tgt", tgt)
            (tmp / "src").write_bytes(src)
            (tmp / "tgt").write_bytes(tgt)
            made = {"ips": "--ips", "bps": "--bps-delta", "bpl": "--bps-linear"}
            for ext, flag in made.items():
                if name == "big" and ext == "bpl":
                    continue
                p = OUT / f"patch_{name}.{ext}"
                # Flips refuses to make a patch it cannot read back, and empty files.
                if flips("--create", flag, str(tmp / "src"), str(tmp / "tgt"), str(p)):
                    assert run_flips(p.read_bytes(), src, tmp) == tgt, (name, ext)
                else:
                    p.unlink(missing_ok=True)
            p = ups(src, tgt)
            save(f"patch_{name}.ups", p)
            assert run_flips(p, src, tmp) == tgt, (name, "ups")
            assert run_flips(p, tgt, tmp) == src, (name, "ups backwards")

        # A patch with metadata: Flips takes it from a file.
        (tmp / "src").write_bytes(cases["edits"][0])
        (tmp / "tgt").write_bytes(cases["edits"][1])
        (tmp / "meta.xml").write_bytes(b"<bps>hello</bps>")
        p = OUT / "patch_meta.bps"
        assert flips("--create", "--bps", f"--manifest={tmp / 'meta.xml'}", str(tmp / "src"), str(tmp / "tgt"), str(p))

        # Damage: one small patch of each kind, with every byte set to six values and every length cut.
        # The CRC-32 of the patch is put right again after each change, so that the body is what is
        # tested. Each line says what Flips did: `ok <crc32 of the result>` or `err`.
        src = a[:400]
        tgt = edit(src, (3, b"hello"), (200, b"\x00" * 30)) + blob(20)
        (tmp / "src").write_bytes(src)
        (tmp / "tgt").write_bytes(tgt)
        save("patch_damage.src", src)
        save("patch_damage.tgt", tgt)
        small = {}
        for ext, flag in (("ips", "--ips"), ("bps", "--bps-delta")):
            assert flips("--create", flag, str(tmp / "src"), str(tmp / "tgt"), str(tmp / f"d.{ext}"))
            small[ext] = (tmp / f"d.{ext}").read_bytes()
        small["ups"] = ups(src, tgt)
        for ext, p in small.items():
            save(f"patch_damage.{ext}", p)
            lines = []
            variants = []
            for i in range(len(p)):
                for v in sorted({0, 1, 0x7F, 0x80, 0xFF, p[i] ^ 0x55} - {p[i]}):
                    q = p[:i] + bytes([v]) + p[i + 1 :]
                    variants.append(q if ext == "ips" else fix_crc(q))
            for n in range(len(p)):
                variants.append(p[:n])
            for q in variants:
                out = run_flips(q, src, tmp)
                lines.append("err" if out is None else f"ok {zlib.crc32(out):08x}")
            save(f"patch_damage.{ext}.flips", ("\n".join(lines) + "\n").encode())


patch_fixtures()
