"""Makes the .uf2 file that the chip takes as a USB drive.

    py -I uf2.py target/ram/thumbv8m.main-none-eabihf/release/first-test

Nothing is sent to the Scope. The last line tells whether the file would only go into RAM, or
replace the program in the flash.
"""

import struct
import sys

RAM = range(0x2000_0000, 0x2008_2000)
# The end of the flash holds the files of the Scope.
FLASH = range(0x1000_0000, 0x103C_0000)
ARM_PROGRAM = 0xE48B_FF59


def pages(elf: bytes) -> dict[int, bytearray]:
    """What the program headers load, in pieces of 256 bytes."""
    assert elf[:6] == b"\x7fELF\x01\x01"
    (at,), (size, count) = struct.unpack_from("<I", elf, 28), struct.unpack_from("<HH", elf, 42)
    out = {}
    for i in range(count):
        kind, offset, _, place, length = struct.unpack_from("<5I", elf, at + i * size)
        for n in range(length if kind == 1 else 0):
            page = out.setdefault((place + n) & ~255, bytearray(256))
            page[(place + n) & 255] = elf[offset + n]
    return out


def check(elf: bytes, in_ram: bool) -> None:
    """What the emulator does not notice if it is wrong."""
    (at,), (size, count) = struct.unpack_from("<I", elf, 32), struct.unpack_from("<HH", elf, 46)
    parts = [struct.unpack_from("<10I", elf, at + i * size) for i in range(count)]
    symbols = next(part for part in parts if part[1] == 2)
    names = parts[symbols[6]][4]
    found = {}
    for i in range(symbols[4], symbols[4] + symbols[5], 16):
        name, place = struct.unpack_from("<II", elf, i)
        found[elf[names + name : elf.index(0, names + name)].decode()] = place
    vectors = [place for name, place in found.items() if "VECTORS" in name and "__" not in name[:2]]
    assert vectors and all(place % 512 == 0 for place in vectors), "table of interrupts"
    # A thunk is only the jump to it.
    flash = [at for name, at in found.items() if "change_in_ram" in name and "Thunk" not in name]
    assert bool(flash) != in_ram, "only the program in the flash may change the flash"
    for place in flash + [found[name] for name in ["DMA_IRQ_2"] if name in found]:
        assert place in RAM, "must run from RAM"


def main() -> None:
    path = sys.argv[1]
    with open(path, "rb") as file:
        elf = file.read()
    image = sorted(pages(elf).items())
    places = [place for place, _ in image]
    in_ram = all(place in RAM for place in places)
    assert in_ram or all(place in FLASH for place in places), "outside of the program's memory"
    check(elf, in_ram)
    with open(path + ".uf2", "wb") as file:
        for n, (place, page) in enumerate(image):
            head = (0x0A32_4655, 0x9E5D_5157, 0x2000, place, 256, n, len(image), ARM_PROGRAM)
            file.write(struct.pack("<8I476sI", *head, bytes(page), 0x0AB1_6F30))
    where = "only RAM" if in_ram else "THE FLASH: replaces the program that is there"
    print(f"{path}.uf2: {len(image)} pages from {places[0]:#x} to {places[-1] + 256:#x}, {where}")


main()
