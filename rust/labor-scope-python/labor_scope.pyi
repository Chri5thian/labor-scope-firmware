"""Reads, records and changes the settings of a Labor Scope over USB."""

from collections.abc import Iterable
from os import PathLike
from typing import final

import numpy as np
from numpy.typing import NDArray

__all__ = ["Measurement", "Picture", "Recorded", "Scope", "Stream", "Take", "find"]

def find() -> list[str]:
    """The serial ports of all connected Scopes."""

@final
class Scope:
    """A connected Labor Scope: the only one, or the one on `port`. With `demo=True` it makes up
    signals instead. Threads can share it, also during a recording.
    """

    def __new__(cls, port: str | None = None, *, demo: bool = False) -> Scope: ...
    def __enter__(self) -> Scope: ...
    def __exit__(self, *_error: object) -> None: ...
    def close(self) -> None:
        """Ends the connection, so that another program can use the Scope."""

    @property
    def settings(self) -> dict[str, str] | None:
        """All settings as they are now, by name, with values as `set` takes them. None with the
        original firmware, which does not send them.
        """

    def set(self, **changes: str | float) -> dict[str, str]:
        """Changes settings, such as `set(time=5, range2="500mV", offset=-1.2)`, and gives all as
        they became. Without the number of a channel, range, offset and coupling are for all three.
        Write a name such as lissajous-time with an underscore: `set(lissajous_time=500)`.
        """

    def load_state(self, number: int) -> dict[str, str]:
        """Takes the settings of the measuring screens from a state, 1 to 8, and gives all as they
        became.
        """

    def save_state(self, number: int, *, overwrite: bool = False) -> None:
        """Saves the settings of the measuring screens in a state, 1 to 8. It replaces a filled one
        only with `overwrite=True`.
        """

    def read(
        self,
        *,
        range: str | float | Iterable[str | float] | None = None,
        offset: str | float | Iterable[str | float] | None = None,
        time: int | None = None,
        width: int | None = None,
    ) -> Picture:
        """The picture on the scope screen.

        The original firmware does not send its settings, so give them here: `range` and `offset`
        (one, or one per channel), `time` in milliseconds and `width` in columns. Without them it
        counts as set to 5V, 0, 1 and 512. Version 2 knows better, and does not look at them.
        """

    def record(self, seconds: float) -> Take:
        """Records every sample for so many seconds, and keeps them in memory."""

    def record_to(
        self,
        path: str | PathLike[str],
        seconds: float | None = None,
        *,
        overwrite: bool = False,
    ) -> Recorded:
        """Records every sample to a file, without keeping them in memory: WAV when the name ends
        in .wav, otherwise CSV. Ctrl+C always leaves a file that is complete up to there. Without
        `seconds` that is how the recording ends, and the program goes on after it.
        """

    def stream(self) -> Stream:
        """Records, and gives the samples in blocks as they come. The recording stops when the loop
        over it ends. The Scope keeps half a second, so a loop that takes longer misses samples.
        """

@final
class Stream:
    """Blocks of samples as they come. Ends the recording when nothing uses it any more, such as
    after a loop, or with `close`.
    """

    def __iter__(self) -> Stream: ...
    def __next__(self) -> Take: ...
    def close(self) -> None:
        """Ends the recording now."""

@final
class Picture:
    """The picture of the scope screen: the lowest and highest volts per column."""

    @property
    def low(self) -> NDArray[np.float32]:
        """Lowest volts, as an array of (3, columns)."""

    @property
    def high(self) -> NDArray[np.float32]:
        """Highest volts, as an array of (3, columns)."""

    @property
    def time(self) -> NDArray[np.float64]:
        """Seconds from the first column."""

    @property
    def torn(self) -> bool:
        """Whether the picture changed while it was read, so that it can be of two moments. Only the
        original firmware does that.
        """

    def measure(self) -> list[Measurement]:
        """The measurements of each channel."""

@final
class Take:
    """Every sample of a recording."""

    @property
    def volts(self) -> NDArray[np.float32]:
        """Volts, as an array of (3, samples)."""

    @property
    def time(self) -> NDArray[np.float64]:
        """Seconds from the start of the recording."""

    @property
    def rate(self) -> float:
        """Samples per second."""

    @property
    def gaps(self) -> list[tuple[int, int | None]]:
        """Where samples are missing: the first sample after it, and how many there are missing.
        Those have the value before them. None if the Scope does not know how many, and then the
        time after it is a little too early.
        """

    def measure(self) -> list[Measurement]:
        """The measurements of each channel. Above 20 seconds only the lowest and highest volts."""

    def save(self, path: str | PathLike[str], *, overwrite: bool = False) -> None:
        """Saves every sample: WAV when the name ends in .wav, otherwise CSV."""

@final
class Recorded:
    """What `record_to` saved."""

    @property
    def seconds(self) -> float: ...
    @property
    def lost(self) -> int:
        """Samples that are missing because the computer was too slow. They still count in the
        time.
        """

    @property
    def gaps(self) -> int:
        """Places where the Scope itself missed samples. It does not know how many, so the time
        after it is a little too early.
        """

@final
class Measurement:
    """Measurements of one channel, in volts and hertz. None if there is no certain value."""

    @property
    def min(self) -> float: ...
    @property
    def max(self) -> float: ...
    @property
    def peak_to_peak(self) -> float: ...
    @property
    def mean(self) -> float | None: ...
    @property
    def rms(self) -> float | None: ...
    @property
    def frequency(self) -> float | None: ...
    @property
    def clipped(self) -> bool:
        """The signal is larger than the Range setting allows, so the real minimum or maximum is
        further out.
        """
