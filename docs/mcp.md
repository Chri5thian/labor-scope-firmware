# The MCP server

MCP is a way to give an AI assistant extra tools. With this server an assistant on your computer can measure with
your Scope, change its settings and record. It also gets a guide to the Labor, so that it can help you to build
and connect circuits.

The assistant does not see your breadboard and cannot turn a knob of the Labor. It asks you, and it can be wrong.
Switch the Labor off before you change a circuit, and check the supply wires yourself.

## Add it to your assistant

You need an assistant that can start MCP servers on your own computer, and the program `labor-scope`: see
[Quick start](../README.md#quick-start). Put the program in a folder where it can stay.

Every assistant needs the same two things:

- the command: the full path of the program
- one argument: `mcp`

Add `--demo` as a second argument to try it without a Scope.

### Claude desktop app

1. Open Settings, then Developer, and choose Edit Config. That shows the file `claude_desktop_config.json`.
2. Put this in it, with your own path. On Windows write each `\` in the path twice.

   ```json
   {
     "mcpServers": {
       "labor-scope": {
         "command": "C:\\Programs\\labor-scope\\labor-scope.exe",
         "args": ["mcp"]
       }
     }
   }
   ```

   If there is something in the file already, keep it, and add only the part `"labor-scope": { ... }` under
   `mcpServers`.
3. Close the app completely and start it again.

### Claude Code

Type this in a terminal, with your own path:

    claude mcp add labor-scope -- C:\Programs\labor-scope\labor-scope.exe mcp

That is for the folder you are in. With `--scope user` before `labor-scope` it is for all your folders.

### Other assistants

Many use the same JSON as above, in a file of their own. Look for "MCP" and "stdio" or "local server" in their
manual.

## What you can ask

- "What is on channel 1? Is that what you expect?"
- "I am new to this. Explain where I connect the supply on the breadboard."
- "Help me to build a first circuit, one step at a time."
- "There is no sound. Help me to find out why."
- "Is my oscillator in tune? Tell me how to turn the knob."
- "Save these settings in state 2, and record 10 seconds to my Desktop."

Or choose the prompt **help-me-with-the-labor**, "Help me with the Labor". It gives the assistant the start of the
guide. You can fill in what you want to do, such as "build a filter". Where you find it depends on the assistant.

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
- It does not replace a file or a filled state unless the assistant asks for that explicitly.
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

- **It shares the Scope.** The server only holds the port while it measures, so the command line works in between.
  The window and the terminal view keep the port to themselves: close them first.
- **With the original firmware** tell the assistant the Range, Offset, Time and Scope Width that you see on the Scope.
  Or add them as arguments, such as `"args": ["mcp", "--range", "1V", "--time", "10"]`.
- **With `--demo`** every question starts anew. The assistant can change a setting or save a state, but the next
  question does not know that any more.
- **It waits for you.** If you start `labor-scope mcp` in a terminal, nothing happens: it waits for an assistant. Ctrl+C
  ends it.
