"""Copies the fonts and pictures out of your own firmware backup into scope-core/assets.

Usage: python -I extract_assets.py <labor_scope_backup.bin> <output folder>
The files are Erica Synths' artwork: keep them private.
"""
import hashlib, pathlib, struct, sys

SHA256 = "19bba2ae88ceb719a4cd53478ad8699671a96c944d9262236d5bb2d34f8cf9a0"
FILES = {  # name: (flash address, size)
    "font_digits.bin": (0x1001B778, 12 * 60),
    "font_tiny.bin": (0x10035930, 60 * 3),
    "font_small.bin": (0x100359E4, 128 * 5),
    "font_title.bin": (0x1001BC60, 327),
    "save_load.bin": (0x1001BDB4, 2 * 104),
    "marker.bin": (0x1001BE90, 2 * 18),
    "logo.bin": (0x1001BEC0, 600),
    "arrow.bin": (0x1001C124, 2 * 3),
    "part_transistor.bin": (0x1001C138, 90 * 231),
    "part_led.bin": (0x1002127C, 90 * 147),
    "part_resistor.bin": (0x10024638, 90 * 116),
    "part_chip.bin": (0x10026F0C, 90 * 305),
}

source, target = sys.argv[1:]
flash = pathlib.Path(source).read_bytes()
if hashlib.sha256(flash).hexdigest() != SHA256:
    sys.exit("This is not the known v1.0 backup, so the addresses may be wrong.")
target = pathlib.Path(target)
target.mkdir(exist_ok=True)
for name, (address, size) in FILES.items():
    start = address - 0x10000000
    (target / name).write_bytes(flash[start : start + size])

# Glyph table of the title font: (offset, width) per letter, packed without gaps.
table = [struct.unpack_from("<IHH", flash, 0x1BA60 + 8 * i) for i in range(64)]
offset = 0
for start, width, _ in table:
    assert start == offset, "the title font is not packed as expected"
    offset += width
assert offset == FILES["font_title.bin"][1]
(target / "font_title_widths.bin").write_bytes(bytes(width for _, width, _ in table))
