"""Plays recordings of EmuApp.java on our whole program in EmuFirmware.java, and compares what comes out.

py -I firmware.py input  RECORDING FOLDER IMAGES  makes FOLDER/input and FOLDER/input.samples
py -I firmware.py output RECORDING FOLDER IMAGES  compares FOLDER/output with the recording

RECORDING is a file like rust/scope-core/tests/vectors/app_usb0.bin. IMAGES is the program examples/images of
scope-core, which turns files into the contents of the flash and back.
"""
import struct
import subprocess
import sys

SIZE = 256 * 1024


class Tape:
    """The format is in EmuApp.java."""

    def __init__(self, path):
        self.bytes, self.at, self.picture = open(path, "rb").read(), 0, bytes(1024)

    def raw(self, n):
        self.at += n
        assert self.at <= len(self.bytes)
        return self.bytes[self.at - n : self.at]

    def n(self, kind):
        return struct.unpack("<" + kind, self.raw(struct.calcsize(kind)))[0]

    def files(self):
        return {self.raw(self.n("B")).decode(): self.raw(self.n("H")) for _ in range(self.n("B"))}

    def outs(self):
        out = []
        while kind := self.n("B"):
            if kind == 1:
                out.append(("leds", self.n("H"), self.n("H")))
            elif kind == 2:
                out.append(("contrast", self.n("B")))
            elif kind == 3:
                if self.n("B"):
                    self.picture = self.raw(1024)
                out.append(("picture", self.picture))
            elif kind == 4:
                self.raw(self.n("B") + 2)
            elif kind == 5:
                self.raw(4)
            elif kind == 6:
                self.raw(4)
                self.raw(self.n("H"))
            elif kind == 10:
                self.raw(1)
                out.append(("usb", self.raw(768)))
            elif kind == 11:
                out.append(("uart", self.raw(self.n("B"))))
            elif kind == 12:
                out.append(("restart",))
        return out

    def passes(self):
        while self.n("B"):
            time, samples = self.n("I"), []
            for _ in range(self.n("H")):
                same, count = self.n("B"), self.n("I")
                samples += [self.raw(6)] * count if same else [self.raw(6) for _ in range(count)]
            events = [(self.n("B"), self.n("i")) for _ in range(self.n("B"))]
            usb, space, uart = self.raw(self.n("H")), self.n("I"), self.raw(self.n("B"))
            yield time, samples, events, usb, space, uart, self.outs()
            self.raw(2)

    def runs(self):
        while self.at < len(self.bytes) and self.n("B"):
            board, mountable, time = self.n("b"), self.n("B"), self.n("I")
            files = self.files()
            self.outs()
            self.raw(2)
            yield board, mountable, time, files, list(self.passes()), self.files()


def actions(events, held):
    """What to do with the button and the knob so that the program sees these events, and whether the button is down after."""
    kinds, do = {kind for kind, _ in events}, []

    def press():
        nonlocal held
        if held:
            do.append("u500")
        do.append("d0")
        held = True

    if 4 in kinds:
        if not held or 2 in kinds:
            press()
        do.append("d1000")
    if 1 in kinds or 3 in kinds:
        if not held or 2 in kinds and 4 not in kinds or {3, 4} <= kinds:
            press()
        do.append("u100" if 3 in kinds else "u500")
        held = False
    elif 2 in kinds and 4 not in kinds:
        press()
    return do + [f"t{steps}" for kind, steps in events if kind == 5], held


def convert(program, what, data):
    return subprocess.run([program, what], input=data, stdout=subprocess.PIPE, check=True).stdout


def pack(files):
    return b"".join(struct.pack("<BH", len(n), len(b)) + n.encode() + b for n, b in files.items())


def make(tape, folder, program):
    lines, at = [], 0
    with open(f"{folder}/input.samples", "wb") as out:
        for i, (board, mountable, time, files, passes, _) in enumerate(tape.runs()):
            with open(f"{folder}/{i}.before", "wb") as image:
                image.write(convert(program, "make", pack(files)) if mountable else bytes(SIZE))
            lines.append(f"start {board} {time} {folder}/{i}.before")
            held = False
            for time, samples, events, usb, _, uart, _ in passes:
                do, held = actions(events, held)
                out.write(b"".join(samples))
                part = f"{at}+{len(samples)}"
                at += len(samples)
                lines.append(" ".join(["pass", str(time), usb.hex() or "-", uart.hex() or "-", part, *do]))
            lines.append(f"end {folder}/{i}.after")
    with open(f"{folder}/input", "w", newline="\n") as out:
        out.write("\n".join(lines) + "\n")


class Display:
    """132 columns of memory, of which 128 can be seen."""

    def __init__(self):
        self.memory, self.page, self.column, self.contrast = [bytearray(132) for _ in range(8)], 0, 0, None

    def take(self, is_data, data):
        """True when it has got the last part of a picture."""
        if is_data:
            for byte in data:
                if self.column < 132:
                    self.memory[self.page][self.column] = byte
                self.column += 1
            return self.page == 7 and len(data) == 128
        args = iter(data)
        for byte in args:
            if byte == 0x81:
                self.contrast = next(args)
            elif byte in (0xA8, 0xD3, 0xAD, 0xDA, 0xD9, 0xDB, 0xD5):
                next(args)
            elif byte & 0xF0 == 0xB0:
                self.page = byte & 7
            elif byte < 0x10:
                self.column = self.column & 0xF0 | byte
            elif byte < 0x20:
                self.column = self.column & 15 | (byte & 15) << 4
        return False

    def picture(self):
        return b"".join(bytes(page[2:130]) for page in self.memory)


def results(path):
    """For each start a list of passes, each a list like that of `outs`."""
    runs, usb, display = [], b"", Display()
    for line in open(path):
        word = line.split()
        if word[0] == "start":
            runs.append([[]])
            display, usb = Display(), b""
        elif word[0] == "pass":
            runs[-1].append([])
        elif word[0] == "S":
            display.contrast = None
            if display.take(word[1] == "1", bytes.fromhex(word[2])):
                runs[-1][-1].append(("picture", display.picture()))
            if display.contrast is not None:
                runs[-1][-1].append(("contrast", display.contrast))
        elif word[0] == "L":
            runs[-1][-1].append(("leds", int(word[1]), int(word[2])))
        elif word[0] == "U":
            runs[-1][-1].append(("uart", bytes.fromhex(word[1])))
        elif word[0] == "P":
            usb += bytes.fromhex(word[1]) if len(word) > 1 else b""
            if len(usb) >= 768:
                # New: the original does not answer the requests that these are for.
                if usb[:4] != b"LS5\1" and usb[:2] != b"S\1":
                    runs[-1][-1].append(("usb", usb[:768]))
                usb = usb[768:]
        elif word[:2] == ["ROM", "RB"]:
            runs[-1][-1].append(("restart",))
        elif word[0] == "stack":
            print("stack used:", word[1])
        elif word[0] not in ("ROM", "C", "end"):
            sys.exit("ended with: " + line)
    return runs


def show(a, b):
    lit = lambda p, x, y: p[y // 8 * 128 + x] >> y % 8 & 1
    return "\n".join("".join(".+-#"[lit(a, x, y) + 2 * lit(b, x, y)] for x in range(128)) for y in range(64))


def compare(tape, folder, program):
    count, bad = {}, {}
    for i, ((*_, passes, files), got) in enumerate(zip(tape.runs(), results(f"{folder}/output"), strict=True)):
        # A part that the original holds back while the computer does not read goes into our queue at once, so
        # then only the order counts.
        held_back = any(space != 0x2000 for _, _, _, _, space, _, _ in passes)
        ours, parts = [x for list_ in got for x in list_ if x[0] == "usb"], []
        # The first of `got` is the display's start, before the first pass.
        for n, (case, mine) in enumerate(zip(passes, got[1:], strict=True)):
            want = case[-1]
            parts += [x for x in want if x[0] == "usb"]
            for kind in {kind for kind, *_ in want + mine}:
                if held_back and kind == "usb":
                    continue
                a, b = ([x for x in list_ if x[0] == kind] for list_ in (want, mine))
                count[kind] = count.get(kind, 0) + len(a)
                if a != b:
                    bad[kind] = bad.get(kind, 0) + 1
                    if sum(bad.values()) <= 5:
                        print(f"start {i} pass {n} ({case[0]} ms, events {case[2]}): {kind} {len(a)} {len(b)}")
                        if kind == "picture" and a and b:
                            print("# both, + only the original, - only ours\n" + show(a[0][1], b[0][1]))
                        elif kind != "picture":
                            print(a, b)
        if held_back:
            count["usb"] = len(parts)
            if parts != ours:
                bad["usb"] = bad.get("usb", 0) + 1
                print(f"start {i}: other USB parts")
        after = convert(program, "read", open(f"{folder}/{i}.after", "rb").read())
        if after != pack(dict(sorted(files.items()))):
            bad["files"] = bad.get("files", 0) + 1
            print(f"start {i}: other files at the end")
    print("compared:", count)
    print("DIFFERENT:" if bad else "equal", bad or "")
    sys.exit(bool(bad))


what, recording, folder, program = sys.argv[1:]
{"input": make, "output": compare}[what](Tape(recording), folder, program)
