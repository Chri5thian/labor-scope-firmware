# The MCP server

What an AI assistant can do with the Scope, once you have [connected it](assistants.md).

It can measure with your Scope, change its settings and record. It also gets a guide to the Labor, so that it can help
you to build and connect circuits. It does not see your breadboard and cannot turn a knob of the Labor: it asks you.

## The tools

| Tool | What it does | Original firmware, and version 1 |
|---|---|---|
| `guide` | gives the guide to the Labor and the Scope, by topic | yes |
| `list_scopes` | lists the connected Scopes | yes |
| `measure` | measures the picture on the Scope, with the wave itself if asked for | yes |
| `save_picture` | saves that picture to a `.csv` or `.wav` file | yes |
| `record` | records all channels for some seconds, at most an hour | separate pictures, to `.csv` |
| `get_settings` | gives all settings, and which states are filled | no |
| `change_settings` | changes settings, also which screen is open | no |
| `save_state`, `load_state` | saves and loads the 8 states | no |
| `voltmeter` | mean and RMS voltage, with the lowest and highest | no |
| `spectrum` | the strongest frequencies, at most 8 per channel | no |
| `tuner` | the note, and how many cents it is off | no |
| `lissajous` | points of the Lissajous figure | no |

The tools with "no" need version 2. An early version 2, which calls itself v5.0, can change the settings of the
scope screen and record every sample, but not do the rest of these.

- It can change everything in the menu of the Scope, but not calibrate it or do a factory reset.
- It only replaces a file or a filled state when the assistant says explicitly that it has to.
- Files need a full path, such as `C:\Users\me\Desktop\take.wav`. [What is in them](command-line.md#the-files) is on
  the page of the command line.

## The guide

The guide tells an assistant how this board works: what is where on the Labor, the supply, the oscillator, the gate
and envelope, the steady voltage, the sound, which holes of the breadboard are connected, the lower board, the parts
of the kit, the Scope and its settings, how to measure, four first circuits, what to do when something does not work,
and safety.

It has been checked against the manuals and the schematic, but not by building the circuits.

You can also read it yourself: [guide.md](../rust/labor-scope/src/guide.md). Assistants that read MCP resources find it
as `labor-scope://guide`, and each topic as `labor-scope://guide/` with its name behind it.

## Good to know

- **It shares the Scope.** With version 2 of the firmware, the window, the terminal view and the plugin can stay open. With
  the original firmware, close the window and the terminal view first. The server only holds the port while it measures.
- **With the original firmware** tell the assistant the Range, Offset, Time and Scope Width that you see on the Scope.
  Or add them as arguments, such as `"args": ["mcp", "--range", "1V", "--time", "10"]`.
- **It waits for you.** If you start `labor-scope mcp` in a terminal, nothing happens: it waits for an assistant. Ctrl+C
  ends it.
