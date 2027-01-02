"""Tickets."""

import os
import pathlib
import re
import subprocess
import tempfile
from struct import pack

from pyctr.crypto.engine import CryptoEngine

from .common import fields, save


# Written here, as no installed tool writes a ticket with every signature type. Read back by two readers that write
# what they found next to the file:
#  * pyctr 0.7.6 (MIT, pip install pyctr==0.7.6): its `CryptoEngine.load_from_ticket` takes three fields, the
#    encrypted title key, the title id and the common key index, from fixed places of an RSA-2048 ticket. They are
#    caught when it hands them on, and written to `*.pyctr`.
#  * ctrtool 1.3.0 (3DSGuy/Project_CTR, commit d52c2b0e788c2d085763d7c5dcc4b2edd9ffb7d8, built with `make deps && make`
#    in ctrtool/; CTRTOOL names the program; the repository has no licence file at its root, and it is only run), in
#    `*.ctrtool`: what its text shows, as one "name value" line per item: signature type, issuer, title key (as it is),
#    ticket id, device id, title id, ticket version, license type, key id, the account id, the demo launch count, and the
#    content indexes it enables. It takes only RSA-2048 with SHA-256 and a content index; it also wants the records
#    of contents to be 0x84 bytes.
# Neither reads the public key, the versions and the limits but the launch count, the audit field, or the unused
# fields: those rest on 3dbrew only.
SIGNATURES = {0x10000: (0x200, 0x3C), 0x10001: (0x100, 0x3C), 0x10002: (0x3C, 0x40),
              0x10003: (0x200, 0x3C), 0x10004: (0x100, 0x3C), 0x10005: (0x3C, 0x40)}


def index(sections):
    """A content index from (kind, flags, record size, records) sections, each record (offset, mask bytes)."""
    at = 0x14 + 0x14 * len(sections)
    heads, body = b"", b""
    for kind, flags, size, records in sections:
        data = b"".join(pack(">I", offset) + mask.ljust(size - 4, b"\0") for offset, mask in records)
        heads += pack(">IIIIHH", at + len(body), len(records), size, len(data), kind, flags)
        body += data
    total = at + len(body)
    return pack(">HHIIHHI", 1, 0x14, total, 0x14, len(sections), 0x14, 0) + heads + body


def ticket(signature, content_index=None, launches=((4, 3), (1, 100))):
    size, padding = SIGNATURES[signature]
    head = bytearray(0x164)
    head[0:0x40] = b"Root-CA00000003-XS0000000c".ljust(0x40, b"\0")
    head[0x40:0x7C] = bytes(range(0x40, 0x7C))
    head[0x7C:0x7F] = bytes([1, 2, 3])
    head[0x7F:0x8F] = bytes(range(0xA0, 0xB0))
    head[0x90:0x9C] = pack(">QI", 0x0123456789ABCDEF, 0xAABBCCDD)
    head[0x9C:0xA4] = pack(">Q", 0x0004000000055D00)
    head[0xA4:0xA8] = pack(">HH", 0x0F0F, 0x1C20)
    head[0xA8:0xB0] = pack(">II", 0x11223344, 0xFFFF0000)
    head[0xB0:0xB2] = bytes([1, 5])
    head[0xB2:0xB4] = pack(">H", 0x0102)
    head[0xDC:0xE0] = pack(">I", 0x55667788)
    head[0xE1] = 7
    for i, (code, limit) in enumerate(launches):
        head[0x124 + 8 * i:0x12C + 8 * i] = pack(">II", code, limit)
    signature_bytes = bytes((i * 5 + 1) & 0xFF for i in range(size))
    data = pack(">I", signature) + signature_bytes + bytes(padding) + bytes(head)
    return data + (content_index or b"")


def ctrtool_lines(text):
    lines = []
    for raw in text.splitlines():
        m = re.match(r"^[| \\-]*?(\w+):\s*(.*?)\s*$", raw)
        if m and m.group(2):
            key, value = m.groups()
            if key in ("SigType", "Issuer", "TicketId", "DeviceId", "TitleId", "LicenseType", "KeyId", "ECAccountID", "DemoLaunchCnt"):
                lines.append((key.lower(), value))
            elif key == "TitleKey":
                lines.append((key.lower(), value.split()[0]))
            elif key == "TicketVersion":
                lines.append((key.lower(), value.split()[0]))
        elif m is None:
            enabled = re.match(r"^[| \\-]*(0x[0-9a-f]{4})$", raw)
            if enabled:
                lines.append(("enabled", enabled.group(1)))
    return lines


def ticket_file(name, data, pyctr=True):
    save(name, data)
    if pyctr:
        got = []

        class Spy(CryptoEngine):
            def load_encrypted_titlekey(self, key, common_key_index, title_id):
                got.append((key.hex(), common_key_index, title_id.hex()))

        Spy(setup_b9_keys=False).load_from_ticket(data)
        fields(name + ".pyctr", [("titlekey", got[0][0]), ("common_key_index", got[0][1]), ("title_id", got[0][2])])
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / name
        path.write_bytes(data)
        run = subprocess.run([os.environ["CTRTOOL"], "-t", "tik", path], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if run.returncode == 0:
        fields(name + ".ctrtool", ctrtool_lines(run.stdout))
    else:
        print(f"{name}: ctrtool says: {run.stderr.strip()}")


# Mask bytes: bit 0 of the first byte is the first index of the record.
plain = index([(3, 0, 0x84, [(0, bytes([0x0F, 0, 0x80, 0x01]))])])
many = index([(3, 0, 0x84, [(0, bytes([0x01, 0x10])), (0x400, bytes([0xFF])), (0xFC00, bytes([0x81])), (0xFC01, bytes([0xFF]))]),
              (1, 0, 0x20, [(0, bytes(0x1C))])])
for code in SIGNATURES:
    ticket_file(f"sig{code:x}.tik", ticket(code, plain), pyctr=code in (0x10001, 0x10004))
ticket_file("many.tik", ticket(0x10004, many, launches=((4, 3), (1, 100), (4, 5))))
ticket_file("old.tik", ticket(0x10004), pyctr=False)
