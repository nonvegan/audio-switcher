#!/usr/bin/env python3
"""Makes app.ico from app.svg. Needs rsvg-convert. Only to be run after a change to the drawing."""

import struct
import subprocess
import zlib
from pathlib import Path

HERE = Path(__file__).parent
DRAWING = (HERE / "app.svg").read_text()


def png(size):
    # A small icon needs more of the disc to stay readable.
    scale = 1.2 if size < 20 else 1.1 if size < 40 else 1
    drawing = DRAWING.replace("scale(1)", f"scale({scale})")
    command = ["rsvg-convert", "-w", str(size), "-h", str(size)]
    return subprocess.run(command, input=drawing.encode(), capture_output=True, check=True).stdout


def pixels(data, size):
    """The rows of an RGBA picture, from the top."""
    at, packed = 8, b""
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at : at + 8])
        if kind == b"IHDR":
            assert data[at + 16 : at + 18] == b"\x08\x06", "not RGBA"
        if kind == b"IDAT":
            packed += data[at + 8 : at + 8 + length]
        at += length + 12
    raw, wide = zlib.decompress(packed), size * 4
    rows, before = [], bytearray(wide)
    for start in range(0, len(raw), wide + 1):
        method, row = raw[start], bytearray(raw[start + 1 : start + 1 + wide])
        for i in range(wide):
            left, up = row[i - 4] if i > 3 else 0, before[i]
            corner = before[i - 4] if i > 3 else 0
            guess = left + up - corner
            nearest = min((left, up, corner), key=lambda value: abs(guess - value))
            row[i] = (row[i] + (0, left, up, (left + up) // 2, nearest)[method]) & 255
        rows.append(row)
        before = row
    return rows


def bitmap(size):
    """Older parts of Windows only read small icons in this form."""
    out = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    for row in reversed(pixels(png(size), size)):
        for r, g, b, a in zip(row[::4], row[1::4], row[2::4], row[3::4]):
            out += bytes((b, g, r, a))
    return out + bytes((size + 31) // 32 * 4 * size)


sizes = [16, 20, 24, 32, 40, 48, 64, 256]
images = [png(size) if size == 256 else bitmap(size) for size in sizes]
icon, start = struct.pack("<HHH", 0, 1, len(sizes)), 6 + 16 * len(sizes)
for size, image in zip(sizes, images):
    icon += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), start)
    start += len(image)
(HERE / "app.ico").write_bytes(icon + b"".join(images))
