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
prefix = "ctrl+\\"              # the key before Cosmo's own while an agent or Neovim has the keyboard
editor = "nvim"                 # the Neovim the Code tab runs
normal_mode_tabs = true         # in Neovim's Normal mode Tab and shift+Tab change tabs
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

## `[keys]`

Each action takes a key or a list of keys; what you set replaces the
default. A key is one character (`q`, `L`, `:`, `+`; a capital means
shift), or a name: `enter`, `esc`, `tab`, `space`, `backspace`, `delete`,
`insert`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`,
`pagedown`, `f1`…`f12`. `ctrl+`, `alt+` and `shift+` go in front:
`ctrl+n`, `alt+enter`, `shift+tab`.

| action | default | |
|---|---|---|
| `quit` | `ctrl+c` | leave: asks first, and `ctrl+c` again leaves. In an agent's terminal and in Neovim's Insert mode `ctrl+c` is the program's: there the prefix comes first (in Neovim's Normal mode it is not needed) |
| `command` | `:` | the command line |
| `help` | `?` | every command |
| `next_tab`, `prev_tab` | `tab`, `shift+tab` | the next tab, the one before |
| `tab1` … `tab5` | `1` … `5` | a tab, in the theme's order |
| `themes` | `t` | the theme picker |
| `settings` | `,` | the settings |
| `layout` | none | the settings, at the layout (give it a key to have one) |
| `new` | `n` | Sessions: hire an agent |
| `code` | `e` | Sessions: its code, in Neovim |
| `open_file` | `o` | Code: open a file |
| `down`, `up` | `j` `down`, `k` `up` | Sessions, Screens: the next one, the one before |
| `open` | `enter` | Screens: open in the browser |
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
| `left` `right` `up` `down` | arrows | move the picked box |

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

In a session's chat, where the keys go to the box you write in. Cosmo's
other keys come after the prefix; `next_tab`, `prev_tab` and `command`
work without it while nothing is written.

| action | default | |
|---|---|---|
| `send` | `enter` | send the message (to a question waiting: your answer) |
| `newline` | `alt+enter` `shift+enter` `ctrl+j` | a new line (`shift+enter` only where the terminal reports it) |
| `interrupt` | `esc` | stop the agent's turn |
| `older`, `newer` | `up`, `down` | with nothing written: what you sent before; in a message: the line above, below |
| `scroll_up`, `scroll_down` | `pageup` `shift+up`, `pagedown` `shift+down` | scroll the chat |
| `allow`, `deny` | `y`, `n` | with nothing written: answer the card that waits |

`ctrl+c` asks whether to leave Cosmo, as everywhere (what is written stays);
`ctrl+w` and `ctrl+u` delete a word and the line, `ctrl+a` and `ctrl+e`
go to the line's start and end. The main keys have `view` (`v`): the
chat or the agent's terminal, kept for each session.

### `[keys.menu]` and `[keys.question]`

| | action | default |
|---|---|---|
| menu | `down`, `up` | `j` `down`, `k` `up` |
| | `pick` | `enter` |
| | `close` | `esc` `q` |
| question | `yes` | `y` |
| | `no` | `n` `esc` |

A menu item's own letter (shown beside it) picks it too.

## `[hints]`

The key hints in the status line, for each tab (`sessions`, `code`,
`diagrams`, `screens`, `project`) and for a session's chat (`chat`), in order. They show the keys you set, and a click
on one does what its key does.

`prefix`, `command`, `help`, `new`, `switch`, `view`, `send`, `newline`,
`interrupt`, `empty_tab`, `next_tab`, `pick`, `tabs`, `code`,
`theme`, `layout`, `settings`, `quit`, `open_file`, `open`, `add`, `connect`,
`rename`, `type`, `delete`, `arrange`, `undo`, `redo`, `save`, `fit`.

What each hint says is the theme's: `[text.hint]` in a theme
(`quit = "abort"`), see [themes.md](themes.md#text).

## `[aliases]`

Commands of your own. An alias's text takes its place, and what you type
after it follows: `cc = "hire claude_code"` makes `:cc fix the tests`
run `:hire claude_code fix the tests`. An alias cannot hide one of the app's
commands. `?` lists yours with the rest.
