"""The 16-byte header and tagged sections of the DS graphics files."""

from struct import pack


def nitro(magic, *sections):
    body = b"".join(tag + pack("<I", len(d) + 8) + d for tag, d in sections)
    return magic + pack("<HHIHH", 0xFEFF, 0x100, 16 + len(body), 16, len(sections)) + body
