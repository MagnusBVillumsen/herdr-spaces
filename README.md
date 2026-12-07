# herdr-spaces

Lists each space's agents in Herdr's sidebar, under the space they run in,
most urgent first: blocked, done, working, idle. Within a status, the agent
that changed last comes first. Pinned agents stay at the top of their space.

```
● scratchpad
  ▲ #1 Waiting for approval
  ◐ #1/parser Refactor the parser
  ○ #2 Update README
```

Each row says where the agent runs: `#1` is tab 1 (a named tab shows its
name), and `/parser` is the pane's name when you have named it.

## How it works

On every agent status change, when panes close, exit or move, and when
tabs are renamed, moved or closed, the plugin
reads `herdr api snapshot` and writes the rows as workspace metadata tokens
`$a1`…`$a8`, plus `$more` (`+N more`) when a space has more agents. Each row
starts with a status glyph, so sidebar rules can color it:

| Glyph | Status  |
|-------|---------|
| `▲`   | blocked |
| `●`   | done    |
| `◐`   | working |
| `○`   | idle    |

A row shows the agent's terminal title (Claude names its conversation), or
the agent's name when it has none.

## Setup

```sh
herdr plugin link /path/to/herdr-spaces
```

Then add the rows to `[ui.sidebar.spaces]` in `config.toml`:

```toml
[ui.sidebar.spaces]
rows = [
  ["state_icon", "workspace"],
  [{ token = "$a1", rules = [
    { starts_with = "▲", fg = "#f7768e", bold = true },
    { starts_with = "●", fg = "#9ece6a" },
    { starts_with = "◐", fg = "#e0af68" },
    { starts_with = "○", fg = "#9ece6a", dim = true },
  ] }],
  # … the same for $a2 to $a8
  [{ token = "$more", dim = true }],
]
```

And a key to pin the focused agent:

```toml
[[keys.command]]
key = "prefix+shift+p"
type = "plugin_action"
command = "herdr-spaces.pin"
description = "pin the agent to the top of its space"
```

## Commands

- `herdr-spaces sync` writes the tokens for every space.
- `herdr-spaces pin` pins or unpins the focused agent.
- `herdr-spaces print` prints the order, for debugging.

Pins live in the plugin's state directory and are dropped when their pane
closes.

## Limits

Herdr does not send title changes to plugins, so a new title shows up at the
agent's next status change. Token values are trimmed, so rows cannot be
indented.

## License

MIT or Apache-2.0.
