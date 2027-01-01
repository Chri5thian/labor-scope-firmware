# Labor Scope for Python

Reads and records the three channels of a Labor Scope over USB, and changes its settings. Needs
Python 3.10 or later and, to build it, Rust.

```python
from labor_scope import Scope, find

find()  # the ports of the connected Scopes

with Scope() as scope:  # the only one, or Scope(port="COM7"), or Scope(demo=True) without one
    print(scope.settings)
    scope.set(time=5, range2="500mV", offset=-1.2)
    scope.save_state(1)  # and load_state(1) brings the settings back

    picture = scope.read()  # the scope screen: the lowest and highest volts per column
    print(picture.low.shape, picture.time[-1], picture.measure()[0].frequency)

    take = scope.record(2.0)  # every sample, 48048 a second
    print(take.volts.shape, take.gaps)
    take.save("take.wav")  # or .csv

    scope.record_to("long.wav", seconds=3600)  # straight to a file, or until Ctrl+C

    for block in scope.stream():  # live
        if block.volts[0].max() > 4:
            break
```

WAV files hold volts / 10, so that 10 V is full scale. A file is only replaced with
`overwrite=True`.

The settings have the same names and values as `labor-scope set` in `rust/labor-scope`, but with an
underscore where that has a hyphen, as in `scope.set(lissajous_time=500)`.

## Original firmware

Changing settings, recording and live samples need the version 2 firmware. With the original one
`scope.settings` is None, and only `read` works. That firmware does not send its settings either, so
say them yourself:

```python
picture = scope.read(range=("5V", "500mV", "1V"), offset=0, time=10, width=256)
```

## Development

    uv sync                                  # builds it, with the tools
    uv run pytest                            # uses made-up signals, no Scope
    uv run ruff check && uv run ruff format --check
    uv run maturin build --release           # a wheel, in target/wheels
