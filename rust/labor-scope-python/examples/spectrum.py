"""Prints the five strongest frequencies of a channel.

python spectrum.py 1 --demo     channel 1, without a Scope
python spectrum.py 1            channel 1 of a Scope that has firmware version 2
"""

import sys

import numpy as np

from labor_scope import Scope

channel = int(sys.argv[1])
with Scope(demo="--demo" in sys.argv) as scope:
    take = scope.record(1.0)

volts = take.volts[channel - 1] - take.volts[channel - 1].mean()
# The window makes the ends soft, so that a wave that is cut off there does not add frequencies.
window = np.hanning(len(volts))
heights = np.abs(np.fft.rfft(volts * window)) * 2 / window.sum()
hertz = np.fft.rfftfreq(len(volts), 1 / take.rate)

# A peak is higher than both of its neighbours, and high enough to be more than noise.
middle = heights[1:-1]
peaks = np.flatnonzero((middle > heights[:-2]) & (middle >= heights[2:]) & (middle > 0.01)) + 1
strongest = peaks[np.argsort(heights[peaks])[::-1][:5]]
for peak in strongest:
    print(f"{hertz[peak]:8.1f} Hz  {heights[peak]:.3f} V")
