# Connect an AI assistant

MCP is a way to give an AI assistant extra tools. With the MCP server of `labor-scope` an assistant can read, set and
record the Labor Scope, and it gets a guide to the Labor. It runs on your own computer, and the assistant starts it by
itself: you only tell it once which command that is. [The MCP server](mcp.md) has the list of what it can do.

What the assistant measures goes to the company behind it, like everything else you show it.

## Before you start

1. [Install the program](install.md), and open a new terminal.
2. Connect the Scope, and check that `labor-scope measure` shows numbers.
3. With version 2 of the firmware, the window or the terminal view can stay open: you see there what the assistant
   does. With the original firmware, close them first: then only one program at a time can use the Scope.

If an assistant cannot find `labor-scope`, give it the whole path. `where.exe labor-scope` (Windows) or
`which labor-scope` (macOS, Linux) shows it. An app that you start from the desktop often does not know the
folder `~/.local/bin`. On a Mac with the app it is `/Applications/Labor Scope.app/Contents/MacOS/labor-scope`.
In a JSON file on Windows, write each `\` twice.

To try it without a Scope, put `--demo` after `mcp`. Then every question starts anew: a setting that the assistant
changed, or a state that it saved, is forgotten at the next one.

## With one command

These work the same on Windows, macOS and Linux, and count for all your projects:

| Assistant | Command |
|---|---|
| Claude Code | `claude mcp add --scope user labor-scope -- labor-scope mcp` |
| Codex, and the ChatGPT desktop app | `codex mcp add labor-scope -- labor-scope mcp` |
| Gemini CLI | `gemini mcp add --scope user labor-scope labor-scope mcp` |
| Antigravity | `agy mcp add labor-scope labor-scope mcp` |
| Mistral Vibe | `vibe mcp add labor-scope --transport stdio --command labor-scope --arg mcp` |
| GitHub Copilot CLI | `copilot mcp add labor-scope -- labor-scope mcp` |

The name comes first, then the command, which is why some of them say `labor-scope` twice. Start the assistant
again after that. In most of them `/mcp` then shows whether it is connected.

## In an app

### Claude desktop app

Open the settings, then Developer, then Edit Config. In newer versions that is under Desktop app, at
Extensions. Or open the file yourself:

- Windows: `%APPDATA%\Claude\claude_desktop_config.json`
- macOS: `~/Library/Application Support/Claude/claude_desktop_config.json`

Put this in it. If it already has `mcpServers`, only add the `labor-scope` part to that.

```json
{
  "mcpServers": {
    "labor-scope": {
      "command": "labor-scope",
      "args": ["mcp"]
    }
  }
}
```

Quit the app completely and open it again. The Code tab of the app uses the same file.

### ChatGPT

- **Desktop app:** Settings, MCP servers, Add server. The name is `labor-scope`, the type STDIO, the command
  `labor-scope` and the argument `mcp`. Save, and choose Restart. It shares this with Codex, so the command
  above does the same. It is for chats that run on your computer, not in the cloud.
- **On the web and on a phone:** this does not work directly. ChatGPT there only reaches servers on the
  internet, and this one is on your computer.

### Antigravity

The command above, or open the list of MCP servers, choose to see the raw config, and add the JSON that is under
"Claude desktop app". The file is `~/.gemini/config/mcp_config.json`.

### Mistral

Mistral Vibe works with the command above. Le Chat, on the web, only reaches servers on the internet.

### Something else

Nearly every assistant with MCP can do it: Cursor, VS Code, LM Studio and others. Look for "MCP servers" in its
settings. It is a local server, also called "stdio", with the command `labor-scope` and the argument `mcp`.
Most take the JSON that is under "Claude desktop app".

For Codex and Vibe there is also a file, for instance to allow longer recordings: both stop a tool after 60
seconds if you say nothing.

```toml
# ~/.codex/config.toml
[mcp_servers.labor-scope]
command = "labor-scope"
args = ["mcp"]
tool_timeout_sec = 600
```

```toml
# ~/.vibe/config.toml
[[mcp_servers]]
name = "labor-scope"
transport = "stdio"
command = "labor-scope"
args = ["mcp"]
tool_timeout_sec = 600
```

## How the assistant knows what to do

You need not explain anything. When it connects, the server tells the assistant what it can do, which settings
there are, and that there is a guide. The assistant reads the parts of the guide that it needs, with the tool
`guide`: where everything is on the Labor, the parts, the lower board, circuits, safety and measuring.

Some assistants only look at a server when your question seems to ask for it. Then name it: "use the Labor
Scope". Or, in a project about your synthesizer, put this in the file that your assistant always reads,
`CLAUDE.md` for Claude Code, `GEMINI.md` for Gemini CLI and `AGENTS.md` for most others:

```text
I build circuits on an Erica Synths EDU DIY Labor with a Labor Scope. Use the MCP server "labor-scope" to
measure and to change the settings of the Scope. Read its guide first (the tool "guide") before you help me with
wiring, and ask me what is connected.
```

## Try it

- "Is my Labor Scope connected, and what is on channel 1?"
- "I am new to the Labor. What is everything on the board for?"
- "Help me build a low-pass filter on the breadboard, and measure whether it works."
- "My potentiometer on the lower board does nothing. What can be wrong?"
- "Which note does my oscillator play, and is it in tune?"
- "Save these settings in state 2, and record 10 seconds to my Desktop."

In assistants that show the prompts of a server, as `/` in Claude Code, `help-me-with-the-labor` starts such a
talk. You can fill in what you want to do, such as "build a filter".

An assistant does not see your breadboard, cannot turn a knob of the Labor, and can be wrong. Switch the Labor off before
you change a circuit, and check the wiring yourself before you switch it on, above all with +12 V and -12 V.

## If it does not work

- **Not connected, or "command not found":** use the whole path, as above, and start the assistant again.
- **"No Labor Scope found", or the port is in use:** is the USB cable in? And does
  [another program](troubleshooting.md#cannot-open-the-port) use the port?
- **It says that version 2 is needed:** with the original firmware an assistant can only read the scope screen, and you
  have to [tell it how the Scope is set](mcp.md#good-to-know).

This page follows what the makers wrote at the end of 2026. The commands were tried with Claude Code, Codex,
Gemini CLI, Antigravity, Vibe and Copilot on Windows; the apps were not.
