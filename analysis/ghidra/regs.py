"""Compares the registers of two recordings of Regs.java at the same mark.

py -I regs.py original.txt ours.txt running [block...]   blocks: names below, all if none is given

py -I regs.py original.txt ours.txt running..irq ADC DMA   all writes to these blocks between two marks, in order

Ends with 1 if something differs that EXPECTED does not explain.
"""
import sys

BLOCKS = {
    "CLOCKS": 0x40010000, "RESETS": 0x40020000, "IO_BANK0": 0x40028000, "PADS": 0x40038000,
    "XOSC": 0x40048000, "PLL_SYS": 0x40050000, "PLL_USB": 0x40058000, "UART1": 0x40078000,
    "SPI0": 0x40080000, "ADC": 0x400A0000, "PWM": 0x400A8000, "TIMER0": 0x400B0000,
    "BOOTRAM": 0x400E0000, "TICKS": 0x40108000, "DMA": 0x50000000, "USB": 0x50110000,
    "SIO": 0xD0000000, "PPB": 0xE000E000,
}  # fmt: skip
# Bits that the chip sets and the program cannot.
STATUS = {0x400A0000: 0x100, 0x5000000C: 1 << 26}
# Differences that are meant: address, original, ours, reason. None is a register that was not touched.
EXPECTED = [
    (0x40010030, 0x802, 0x002, "clk_ref has no switch at this bit"),
    (0x4001003C, 0x801, 0x001, "clk_sys has no switch at this bit"),
    (0x4001004C, 0x10000, None, "the value after a reset"),
    (0x40010054, 0x800, 0x820, "clk_hstx from PLL_SYS, not from clk_sys: both 150 MHz, and nothing uses it"),
    (0x40048000, 0xFABAA0, 0xFAB000, "the chip ignores a wrong range (0) and keeps the 0xaa0 from before"),
    (0x4004800C, 0xBC0, 0xB80, "the crystal gets 62.8 ms in place of 64.2 ms to start"),
    (0xE000E008, 0x20000000, None, "only matters for locks between two cores"),
    (0xE000ED88, 0x300303, 0xF00303, "both halves of the FPU's switch, the chip looks at the first only"),
    (0x40028234, 0x0C000000, 0xCC000000, "a 1 clears an old edge: two writes for the two pins there, one here"),
    (0x40080020, 1, None, "clears an overrun of the receiver, which cannot come as each byte is read"),
    (0x400B0020, 8, None, "stops the alarm, which does not run yet"),
    (0x400B0044, 8, None, "the first interrupt sets the alarm there, here the start does"),
    (0x50000404, 0xC, 4, "the end of a UART reply, which the original only notes"),
    (0x5000008C, 0x324041, 0x324001, "what the display answers: the original clears this bit before each picture"),
    (0x5011004C, 0x48000, None, "pulls USB down until it starts"),
    (0x5011004C, 0x20010000, 0x10000, "one event per packet of endpoint 0: here it is set when the computer resets the bus"),
]  # fmt: skip
# Locks of the chip's start-up program and of the SIO block: only ever let go at the start.
LOCKS = [range(0x400E080C, 0x400E082C), range(0xD0000100, 0xD0000180)]


def places(at, *values):
    """Both are addresses of the program's own memory, which are never the same."""
    return (at < 0x50000400 and at >= 0x50000000 and at % 16 < 8 or at == 0xE000ED08) and all(
        v is not None and 0x20000000 <= v < 0x20082000 for v in values
    )


def block(a):
    return next((n for n, b in BLOCKS.items() if b <= a < b + (0x10000 if b == 0x40010000 else 0x8000)), "?")


def finals(path, mark):
    found, here = {}, False
    for line in open(path):
        word = line.split()
        if word[0] == "=":
            here = word[1] == mark
        elif here and word[0] == "F":
            a = int(word[1], 16)
            found[a] = int(word[2], 16) & ~STATUS.get(a, 0)
        if word[0] == "RESET":
            print("used while in reset:", line.strip())
    if not found:
        sys.exit(f"no mark {mark} in {path}")
    return found


def order(path, start, end):
    """All writes between two marks. Addresses of the program's memory become RAM."""
    steps, here = [], False
    for line in open(path):
        word = line.split()
        if word[0] == "=":
            here = word[1] == start or here and word[1] != end
        elif here and word[0] == "W":
            at, v = int(word[1], 16), int(word[2], 16)
            v &= ~STATUS.get(at, 0)
            steps.append((block(at), f"{at:08x}", "RAM" if places(at, v) else f"{v:08x}"))
    return steps


def text(v):
    return "untouched" if v is None else f"{v:08x}"


def main():
    original, ours, mark, *only = sys.argv[1:]
    if ".." in mark:
        a, b = ([x for x in order(f, *mark.split("..")) if x[0] in only] for f in (original, ours))
        for x in a if a == b else [*a, "ours:", *b]:
            print(*x if x != "ours:" else [x])
        print("same order" if a == b else "NEW order")
        sys.exit(a != b)
    a, b = finals(original, mark), finals(ours, mark)
    bad, same = 0, {}
    for at in sorted(a.keys() | b.keys()):
        name = block(at)
        if only and name not in only:
            continue
        x, y = a.get(at), b.get(at)
        if x == y:
            same[name] = same.get(name, 0) + 1
            continue
        why = next((r for e, p, q, r in EXPECTED if (e, p, q) == (at, x, y)), None)
        if any(at in lock for lock in LOCKS):
            why = "locks that nothing holds"
        if places(at, x, y):
            why = "place in memory"
        if at == 0x400B001C:
            why = "time of the first alarm"
        if at == 0x50000084 and x == 0:
            why = "where the display's answer goes, which the original sets with the first picture"
        # Not for the USB register that is something else after a reset.
        if {x, y} == {None, 0} and at != 0x5011004C:
            why = "0, as after a reset"
        bad += why is None
        print(f"{'    ' if why else 'NEW '}{name:9} {at:08x}  original {text(x):9}  ours {text(y):9}  {why or ''}")
    print("equal:", ", ".join(f"{n} {k}" for n, k in same.items()))
    sys.exit(bad > 0)


main()
