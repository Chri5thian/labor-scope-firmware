"""Writes the mean voltage of each channel to voltages.csv every second, until Ctrl+C.

python log_voltage.py --demo     without a Scope
python log_voltage.py            with a Scope that has firmware version 2
"""

import sys
import time
from datetime import datetime

from labor_scope import Scope

# "x" stops with an error if the file is there already, so that no old one is lost.
with Scope(demo="--demo" in sys.argv) as scope, open("voltages.csv", "x") as file:
    print("time,ch1_v,ch2_v,ch3_v", file=file)
    try:
        while True:
            # The mean of a tenth of a second, so that hum and noise matter less.
            means = scope.record(0.1).volts.mean(axis=1)
            line = datetime.now().isoformat(timespec="seconds")
            line += "".join(f",{volts:.3f}" for volts in means)
            print(line)
            print(line, file=file, flush=True)
            time.sleep(0.9)
    except KeyboardInterrupt:
        print("Saved in voltages.csv")
