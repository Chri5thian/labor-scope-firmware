"""Records a moment and draws it. Also needs matplotlib: pip install matplotlib

python plot.py --demo     without a Scope
python plot.py            with a Scope that has firmware version 2
"""

import sys

import matplotlib.pyplot as plt

from labor_scope import Scope

with Scope(demo="--demo" in sys.argv) as scope:
    take = scope.record(0.02)  # seconds

for channel in range(3):
    plt.plot(take.time * 1000, take.volts[channel], label=f"channel {channel + 1}")
plt.xlabel("milliseconds")
plt.ylabel("volts")
plt.legend()
plt.grid()
plt.show()
