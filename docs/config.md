# config.toml

`~/.config/cosmo-nerd-tui/config.toml` (`%APPDATA%\cosmo-nerd-tui\` on
Windows; `COSMO_NERD_TUI_HOME` moves the folder). Every key is optional.

The settings screen (`,` or `:settings`) changes most of these as you
watch, and writes them here: only the line it changes, so your comments
and order stay. The default agent, worktrees and how agents run are
Cosmo's own settings, shared with the desktop app; the screen saves those
in Cosmo's settings file as well.

```toml
theme = "sakura"                # a theme id (docs/themes.md); orbit if not set
layout = "mine"                 # instead of the theme's (docs/layouts.md)
prefix = "ctrl+\\"              # out of any pane (the chat, an agent's terminal, Neovim)
editor = "nvim"                 # the Neovim the Code tab runs
normal_mode_tabs = true         # in Neovim's Normal mode Tab and shift+Tab change tabs
cursor = "block"                # bar, underline, block-blink, bar-blink, underline-blink, program
agent = "claude_code"           # what new sessions start with (claude_code, codex, gemini …)
worktrees = true                # each new session in its own git worktree
mouse = true                    # click, drag, scroll
animations = true               # art and spinners move
art = true                      # the theme's art at all
fps = 12                        # frames a second while something moves
live_reload = true              # redraw when a theme or layout file is saved

[keys]
quit = ["ctrl+q"]               # replaces ctrl+c
themes = ["T"]
down = ["j", "down", "ctrl+n"]

[keys.diagram]
add = ["+", "a"]
delete = ["x", "delete", "backspace"]

[keys.menu]
close = ["esc", "q", "h"]

[keys.question]
yes = ["Y"]                     # the risky answer (the layoff): make it harder to hit

[hints]
sessions = ["new", "switch", "code", "quit"]
diagrams = ["add", "connect", "delete", "undo", "redo", "fit"]

[aliases]
ship = "standup"                # :ship
cc = "hire claude_code"         # :cc fix the tests  →  :hire claude_code fix the tests
```

`cosmo-nerd-tui keys` prints every action with its keys as they are now,
ready to copy into `config.toml`. Mistakes (an action that does not exist,
a key that is not a key) are said when the app starts, with what you
probably meant.

## `cursor`

The terminal cursor's shape: `block` (the default), `bar` or
`underline`, steady or blinking (`bar-blink`). `program` lets the
pane's program choose, as Neovim's bar while you type; Cosmo's own boxes
keep a block then. When the TUI closes, your terminal's own cursor comes
back.

## `[keys]`

Each action takes a key or a list of keys; what you set replaces the
default. A key is one character (`q`, `L`, `:`, `+`; a capital means
shift), or a name: `enter`, `esc`, `tab`, `space`, `backspace`, `delete`,
`insert`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`,
`pagedown`, `f1`…`f12`. `ctrl+`, `alt+` and `shift+` go in front:
`ctrl+n`, `alt+enter`, `shift+tab`.

| action | default | |
|---|---|---|
| `quit` | `ctrl+c` | leave: asks first, and `ctrl+c` again leaves. In an agent's terminal and in Neovim's Insert mode `ctrl+c` is the program's: come out of it first |
| `palette` | `ctrl+k` | the command palette, from anywhere (in a pane too): sessions, tabs, actions, worktrees, diagrams, screens, settings, themes, commands |
| `focus` | `enter` | into the tab's pane (the chat, an agent's terminal, Neovim), which then gets the keys; on the worktrees, the worktree's menu; Screens: open in the browser |
| `leave` | `esc` | out of the chat, and of Neovim in Normal mode (an agent's terminal keeps `esc`) |
| `leave_pane` | `shift+esc` | out of any pane, an agent's terminal and Neovim's Insert mode too; it never reaches the program. Terminals without the kitty keyboard protocol send it as `esc`: there the prefix (`ctrl+\`) does it |
| `panel_prev`, `panel_next` | `h` `left`, `l` `right` | Sessions, Code: the panel before, the next one (the sessions, the worktrees, the pane) |
| `menu` | `m` | the picked one's menu, the one a right click opens |
| `interrupt` | `s` | Sessions: stop the agent's turn (the session stays) |
| `command` | `:` | the command line |
| `help` | `?` | every command |
| `next_tab`, `prev_tab` | `tab`, `shift+tab` | the next tab, the one before |
| `tab1` … `tab5` | `1` … `5` | a tab, in the theme's order |
| `themes` | `t` | the theme picker |
| `settings` | `,` | the settings |
| `layout` | none | the settings, at the layout (give it a key to have one) |
| `new` | `n` | Sessions, Code: a new session: an agent (its chat opens), a terminal, a crew, a past conversation |
| `code` | `e` | Sessions: its code, in Neovim |
| `open_file` | `o` | Code: open a file |
| `down`, `up` | `j` `down`, `k` `up` | in the panel picked: the next session or worktree, the one before; Screens, Diagrams too |
| `open` | none | Screens: open in the browser (`enter` does it too) |
| `wt_down`, `wt_up` | `J`, `K` | the next worktree, the one before: the Code tab works in it, new agents start in it |
| `changes` | `g` | the checkout's changed files |
| `inbox` | `i` | questions and approvals agents wait on |
| `view` | `v` | Sessions: the chat or the agent's own terminal |

### `[keys.diagram]`

In the Diagrams tab these come first, so `t` there changes a box's type
and `e` renames it.

| action | default | |
|---|---|---|
| `add` | `a` | a new box |
| `connect` | `c` | a line from the picked box to the next one clicked |
| `rename` | `e` | rename the picked box |
| `type` | `t` | the picked box's next type |
| `delete` | `x` `delete` | delete what is picked |
| `arrange` | `L` | lay every box out again |
| `undo`, `redo` | `u`, `r` | |
| `save` | `s` | |
| `fit` | `f` | fit the diagram in view |
| `next_box`, `prev_box` | `n`, `N` | pick the next box, the one before |
| `left` `right` `up` `down` | arrows | move the picked box; with nothing picked, the view |
| `pan_left` `pan_right` `pan_up` `pan_down` | `shift`+arrows | move the view |
| `zoom_in`, `zoom_out` | `=`, `-` | zoom (`ctrl`+wheel zooms at the pointer) |

`enter` goes into the bar under the diagram, to ask an agent to change it.

### `[keys.ask]`

In the bar under a diagram, once you went in (`enter`, or a click). `esc`
(`leave`) comes out; `quit` and `palette` work there too. `ctrl+a`,
`ctrl+e`, `ctrl+w` and `ctrl+u` go to the start and the end, delete a
word and what is before the cursor.

| action | default | |
|---|---|---|
| `send` | `enter` | send the request where the bar sends |
| `target`, `target_back` | `tab`, `shift+tab` | where it goes: a quick change by the default agent, a new session, a session that runs (a click on it lists them) |

### `[keys.sheet]`

In the Project tab and the settings, which are a list on the left and
its page on the right.

| action | default | |
|---|---|---|
| `down`, `up` | `j` `down`, `k` `up` | the next row, the one before |
| `in`, `out` | `l` `right`, `h` `left` | into the page, back to the list; on a choice, the next or the one before |
| `back` | `esc` | back to the list; from the list, close the settings |
| `pick` | `enter` `space` | do what the row does: switch it, change it, open it |
| `add`, `edit`, `delete` | `a`, `e`, `d` `delete` | on pages that have them (requirements, notes, projects) |
| `make` | `g` | the agent makes what the page is about |

### `[keys.chat]`

In a session's chat, once you went in (`enter`, or a click), where the
keys go to the box you write in. `esc` (`leave`) comes out; `quit` and
`palette` work there too, and `next_tab`, `prev_tab` and `command` while
nothing is written.

| action | default | |
|---|---|---|
| `send` | `enter` | send the message (to a question waiting: your answer) |
| `newline` | `alt+enter` `shift+enter` `ctrl+j` | a new line (`shift+enter` only where the terminal reports it) |
| `older`, `newer` | `up`, `down` | with nothing written: what you sent before; in a message: the line above, below; with the `/` list open: in it |
| `scroll_up`, `scroll_down` | `pageup` `shift+up`, `pagedown` `shift+down` | scroll the chat |
| `allow`, `deny` | `y`, `n` | with nothing written: answer the card that waits |

`/` opens the agent's commands and skills: `tab` (or `send` on a word only
begun) puts the picked one in, `leave` closes the list. `/model`, `/effort`,
`/fork`, `/btw`, `/side` and `/exit` are done by Cosmo (see the README). An agent's
own command that opens a panel on its screen (`/status`) shows the
agent's terminal until the panel is closed and the agent is back at its
prompt.
`ctrl+c` asks whether to leave Cosmo, as everywhere (what is written stays);
`ctrl+w` and `ctrl+u` delete a word and the line, `ctrl+a` and `ctrl+e`
go to the line's start and end. Out of the chat, the main keys have
`view` (`v`): the chat or the agent's terminal, kept for each session,
and `interrupt` (`s`): stop the agent's turn.

### `[keys.menu]` and `[keys.question]`

| | action | default |
|---|---|---|
| menu | `down`, `up` | `j` `down`, `k` `up` |
| | `pick` | `enter` |
| | `close` | `esc` `q` |
| | `open`, `fold` | `l` `right`, `h` `left`: in a tree (the new-session one), open a branch or go into it; close it or go to the one it is in |
| question | `yes` | `y` |
| | `no` | `n` `esc` |

A menu item's own letter (shown beside it) picks it too.

## `[hints]`

The key hints in the status line, for each tab (`sessions`, `code`,
`diagrams`, `screens`, `project`) and, once you went into a pane, for it
(`chat`, `agent`, `editor`, and `ask`: the bar under a diagram), in order. They show the keys you set, and a
click on one does what its key does.

`focus`, `leave`, `leave_normal`, `leave_pane`, `panels`, `menu`, `palette`, `interrupt`,
`prefix`, `command`, `help`, `new`, `switch`, `view`, `send`, `newline`,
`empty_tab`, `next_tab`, `pick`, `tabs`, `code`,
`theme`, `layout`, `settings`, `quit`, `open_file`, `open`, `add`, `connect`,
`rename`, `type`, `delete`, `arrange`, `undo`, `redo`, `save`, `fit`, `ask`,
`ask_send`, `ask_to`.

What each hint says is the theme's: `[text.hint]` in a theme
(`quit = "abort"`), see [themes.md](themes.md#text).

## `[aliases]`

Commands of your own. An alias's text takes its place, and what you type
after it follows: `cc = "hire claude_code"` makes `:cc fix the tests`
run `:hire claude_code fix the tests`. An alias cannot hide one of the app's
commands. `?` lists yours with the rest.
