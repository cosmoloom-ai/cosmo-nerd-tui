# cosmo-nerd-tui

[Cosmo](https://github.com/cosmoloom-ai/cosmo) in the terminal, for people
who like their tools with a bit of character.

Run coding agents in their own git worktrees, read and write the code in
Neovim (yours, with your config), watch the conflict radar, open the
workspace's screens in your browser, draw and edit diagrams with the
mouse, and plan the project (its rules, intent, requirements, design and
tasks), all from a terminal. It works on the same `.cosmo/` folder
as the desktop app: what one starts, the other sees.

Everything on screen can be changed. A theme is a TOML file with a
palette, borders, icons, a spinner, a layout, its own words for every
text, and pixel art: a PNG, an animated GIF, or a pixel map written right
in the file. Four themes come built in:

| theme | layout | |
|---|---|---|
| `orbit` | orbit | the base: calm panels, Orbit the planet in the sidebar |
| `kosmos` | cockpit | space-race poster: red and gold, a beeping Sputnik |
| `arcade` | arcade | neon cabinet: player cards, a world map, press start |
| `phosphor` | zen | green screen: one pane, ASCII only |

A theme can also move the tab bar (top, bottom, a column on the left or
right, or hidden), reorder the tabs and rename them. Make your own from
any of them and watch it change as you save:

```sh
cosmo-nerd-tui theme new mine kosmos     # ~/.config/cosmo-nerd-tui/themes/mine/theme.toml
cosmo-nerd-tui --theme mine
```

[`examples/themes/neo-tokyo`](examples/themes/neo-tokyo) uses every
setting, each one explained; [`examples/themes/sakura`](examples/themes/sakura)
has an animated pixel-art picture. Everything a theme can set is in
[docs/themes.md](docs/themes.md).

The layouts are files too: which panels, how big, where, and when each
shows, one piece per line. Copy one and move things around; the running
app redraws on every save. A theme can bring its own, or change any panel
of one: its title, icon, border, colours, size, or hide it.

```sh
cosmo-nerd-tui layout new mine zen       # ~/.config/cosmo-nerd-tui/layouts/mine.layout
cosmo-nerd-tui layout pieces             # every piece and option
```

See [docs/layouts.md](docs/layouts.md). Keys, the hints in the status
line and commands of your own are in `config.toml`
([docs/config.md](docs/config.md)); `cosmo-nerd-tui keys` prints them all.

## Running it

```sh
cargo install --path .
cosmo-nerd-tui                    # the workspace in this folder
cosmo-nerd-tui ~/code/project     # or another one
```

It opens the folder as a Cosmo workspace, the same one the desktop app
uses. The first agent you hire asks whether the folder is trusted (agents
run commands in it). The Code tab runs your Neovim in the selected
worktree; the Screens tab opens a screen in your default browser.

`n` on the Sessions or Code tab opens a tree of every session there is to
start. **Agents** lists the ones installed (the rest are under Not
installed): `1`…`9` or `enter` starts one and opens its chat to write in,
and `l` opens it to pick the **model** and the **effort** its sessions
get (kept until the TUI ends; `:hire` uses them too), where the agent
takes them. The effort levels are the picked model's: Codex and OpenCode
list each model's own (a model without levels has no Effort; another
model may lack the level picked, which then goes back to the model's
own), other agents with an effort take every level. The models and their
levels come from each agent's own listing, which the TUI asks for in the
background, as the desktop app does, when it is a day old or lacks the
levels. Each level shows
what the agent gets (`--effort high`, `-c model_reasoning_effort=max`,
`provider/model#high`). **Crews** lists
yours (picking one asks what it should do, then starts it) and **New
crew** (`n`): a blank one or one from a template, set up in the
settings' Crews page. Then a **terminal** (`s`) and **past sessions**
(`r`): a Claude Code or Codex conversation to resume. `l` and `h` (or the
arrows, or a click on the ▸ mark) open and close a branch; `h` on a node
goes to the branch it is in.

Crews are made in the settings' Crews page (`:crew` goes there while
there are none, and its list has a New crew item): a blank one or one
from a template (TDD pair, coder + reviewer …), then its name, where it
works (the same checkout, or a worktree each), how many members work at
once, and each seat: the leader and every member, with its role, agent,
model, effort, what it may do and its standing instructions. They are
kept in the workspace, where the desktop app finds them too.

A session opens as a chat, as in the desktop app: what you sent, the
agent's answers (Markdown, code in boxes), its tool calls folded into
steps, the changes it made, its plan, and what it waits on as a card.
`enter` goes into the chat (a session you just hired is gone into by
itself) and `esc` comes out of it. In it, `enter` sends (while it works the
message waits in a queue), `alt+enter` adds a line, `up` brings back what
you sent. With nothing written, `y` / `n` answer the card that waits and a
number picks one of a question's options; `tab` goes to the next tab and
`:` opens the command line, so neither leaves while you type. Out of the
chat, `s` stops the agent's turn and `v` shows the agent's own terminal
instead (and back);
agents Cosmo cannot read a record of (`:shell`, some CLIs) open in their
terminal, and a terminal comes forward by itself while the agent asks
something on its own screen.

`/` in the chat lists the agent's slash commands and skills, as the
desktop app does: its own (`/compact`, `/clear`, `/review` …), your
commands (`.claude/commands`, Codex's prompts) with their descriptions
and arguments, and the skills it can use. Letters narrow the list, the
arrows move in it, `tab` (or `enter` on a word only begun) puts the
command in. Some are Cosmo's: `/model` lists the agent's models and the
one picked takes over (at once when the agent can switch while it runs,
else from its next start; `/model NAME` does it directly), `/effort` lists
the reasoning levels the session's model takes, the same way (Claude Code
gets `/effort`, Codex its effort keys, also on its default model, read
from its footer; `/effort high` directly; a model without levels has none
to pick), `/fork` opens
a copy of the chat from the latest answer, `/btw question` asks beside
the chat in a fork, `/exit` stops the agent. The rest go to the agent.
Those that open something on the agent's own screen (Claude Code's
`/status`, `/config` …) show its terminal, so you see the panel and your
keys go to it; once it is closed (`esc`) and the agent is back at its
prompt, the chat comes back. Until then nothing you write is lost in it.
The model and effort the session runs with show over the box to write
in; a click on one lists the others (as `/model` and `/effort`).

The Project tab (`5`) is the desktop app's Project section. Its Plan goes
step by step: the Manifest (the rules agents follow, by the kind of
project, for the whole workspace or one project in it), the intent (the
default agent asks a few questions, then writes it), the requirements,
the optional design steps (architecture, database, API, UI, documents)
and the tasks, each made by the default agent and marked when its
sources changed since. Next to the Plan: the diagrams, the API contracts
(OpenAPI and AsyncAPI, read), the screens, memory, skills and notes.
`j`/`k` and the arrows move, `l` or `enter` goes in, `h` or `esc` comes
back, `g` has the agent make what the page is about; the keys of each page
are at its foot.

`,` opens the settings: the theme and layout, animations, the default
agent and how agents run, crews, the editor, every key, and the connections
(accounts, MCP servers, skills, plugins, Linear and Jira, machines). What
you change is saved as you change it: this TUI's part in `config.toml`
(its comments stay), Cosmo's in the settings file the desktop app reads.

`ctrl+c` leaves, after asking (`ctrl+c` again or `y` leaves, `n` stays);
`q` does not. In an agent's terminal and while you type in Neovim it is
the program's own `ctrl+c`: come out first (`shift+esc` or `ctrl+\`, or
`esc` in Neovim's Normal mode).

`ctrl+k` opens the command palette, from anywhere, as Mod+K in the
desktop app: type to find a session (those that need you come first), a
tab, any action with its key, a worktree, a diagram, a screen, a settings
page, a theme or a command, and `enter` goes there. (On macOS, `cmd+k`
belongs to the terminal itself; set `palette` in `[keys]` to use another key.)

When you quit, agents keep running in Cosmo's background core, and the
next start (of the TUI or the desktop app) finds them. `:lights-out` stops
them all and leaves.

Agents reach Cosmo through the `cosmo` command (Claude's hooks, messages,
tasks, questions): it comes with the desktop app, or
`cargo install --git https://github.com/cosmoloom-ai/cosmo cosmo-cli`. The
TUI finds it on PATH, in the desktop app (`Cosmo.app` on macOS,
`%LOCALAPPDATA%\Cosmo` on Windows, `/usr/bin` from the .deb) or in
`~/.cargo/bin`, and says so on start when it is nowhere (`COSMO_CLI_DIR`
names another folder).

While it runs, the TUI answers the `cosmo` command's calls about the
workspace and its agents (`cosmo agent list`, `agent read`, `agent
prompt`, `file open`, `notification show`, `automation run` …); tabs,
panes and layouts are the desktop app's.

Plain terminals (`:shell`) are listed after the agents and, like them,
keep running in the background core when you leave. Scheduled automations
of the open workspace run while the TUI runs, the way the desktop app
runs them (a workspace is open in one Cosmo at a time). Linear and Jira
tokens go to the system keychain; the token prompt shows dots.

Long lists (history, pull requests, changes) narrow as you type. Logs,
diffs and notes open in Neovim.

To try themes and layouts without a workspace, the preview uses made-up
data:

```sh
cosmo-nerd-tui --preview orbit    # or cockpit, arcade, zen
```

In the preview, `Tab` or `1`-`5` switches tabs, `t` opens the theme
picker, `,` the settings (the layout is picked there, or with `:layout`),
Everything has a key, and the mouse works everywhere too. On the
Sessions and Code tabs, `h`/`l` (or the arrows) move between the
sessions list, the worktrees and the pane, the one that has the keys drawn
in the accent; `j`/`k` move in it. `m` opens the picked one's menu, the one
a right click opens: a session's, a worktree's (`enter` on a worktree
does too), a screen's, a diagram box's. `:` opens the command line. On the
diagram, drag boxes, right-click a box for its menu, `a` adds a box, `c`
then a click connects, `x` deletes, `L` lays it out, `u` undoes. As in
the app, dragging an empty place (or with the middle button) and the
wheel move the view (`shift` with the wheel: sideways), `ctrl` with the
wheel zooms at the pointer; the arrows move the view too while nothing
is picked, `shift`+arrows always, and `=` and `-` zoom.

Under the diagram is the bar for asking an agent to change it, as in the
app: `enter` (or a click) goes into it, `enter` sends, `tab` picks where
it goes, `esc` comes out. A **quick change** has the default agent
change the drawing at once: it lands as one step `u` takes back. **A new
session** gets the request in an agent session of its own, in the
checkout, and **a session that runs** gets it as a message; they edit
the file, and the canvas reads it again when it changes (as it does for
any change to the file while the diagram has no edits of its own to
save). With a box or a line picked, the request is about it.
`:ask <request>` sends from the command line.

A diagram is drawn the way the desktop app draws it, in cells: the same
shapes (databases, queues, people, classes with their compartments, tables
with their keys, decisions, notes, frames), the technology logos and icons
in their colours, and the edges along the desktop's routes with their
labels, arrowheads and cardinalities. Straight lines are box-drawing lines
that join where they meet; slants and curves are braille dots. A box shows
as many of its lines as it has room for, and `…` says some are left out:
zoom in (`ctrl`+wheel or `=`) to read them all. The view opens at a size you can read,
at the top left of a large diagram.

## Keys and commands

Moving between the tabs, every key is Cosmo's. `enter` goes into the
tab's pane (the chat, an agent's terminal, Neovim) and it gets the keys;
`esc` comes out of the chat and of Neovim in Normal mode; `shift+esc`
comes out of anything, an agent's terminal and Neovim's Insert mode too,
and never reaches the program (`esc` stays the program's there). Where
the terminal cannot tell `shift+esc` from `esc` (one without the kitty
keyboard protocol, as macOS Terminal), `ctrl+\` does the same (set
`prefix` in `config.toml`). A click in a pane goes in.
In Neovim's Normal mode, `Tab` and `shift+Tab` go to the next tab and the
one before; while you type (Insert mode, the command line) they stay
Neovim's (`normal_mode_tabs = false` turns this off). `ctrl+k` (the
palette) works from anywhere; `ctrl+c` (asks first) too, but in an
agent's terminal and Neovim's Insert mode, where it is the program's. Every key can be changed in `config.toml`
([docs/config.md](docs/config.md)). `:` opens a Vim-style command line,
with completion, and takes aliases of your own:

| command | alias | |
|---|---|---|
| `:hire [agent] [message]` | `:new` | start an agent session |
| `:fire` | `:stop` | stop the selected agent; its session stays |
| `:layoff` | `:stop-all` | stop every running agent (asks first; sessions stay) |
| `:rehire` | `:reopen` | bring the selected session back |
| `:standup` | `:status` | what every agent is doing |
| `:rename title` | `:title` | give the selected session another title |
| `:remove` | `:forget` | forget a stopped session (its worktree stays) |
| `:e file[:line]` | `:edit`, `:nvim` | open a file in Neovim |
| `:radar` | `:conflicts` | where worktrees change the same code |
| `:diagram [kind] [title]` | `:d` | a new diagram (no kind: pick one) |
| `:label text` | `:box` | rename the picked box of the diagram |
| `:screen name` | `:open` | open a screen in your browser |
| `:trust` | | let agents run in this folder |
| `:theme [id]` | `:colorscheme` | the theme picker, or switch to one |
| `:theme new id [from]` | | a theme of your own, then edit its file |
| `:layout name` | | orbit, cockpit, arcade, zen, or one of yours |
| `:memo text` | `:send` | send the selected agent a message |
| `:all-hands text` | `:broadcast` | send every running agent a message |
| `:handoff agent` | | another agent continues the selected session |
| `:restart`, `:model m`, `:access a` | | restart it; its model; what it may do unasked |
| `:inbox` | `:mail` | questions and approvals agents wait on (`i`) |
| `:history [words]` | `:archive` | past Claude Code and Codex conversations, to resume |
| `:tasks`, `:crew [name]` | | start a task, or a crew |
| `:worktree [name\|#pr]` | `:wt` | a new worktree (`J`/`K` pick one; new agents start in it) |
| `:drop-worktree` | `:wt-rm` | delete the picked worktree (asks) |
| `:changes` | `:git` | changed files: open, diff, stage, discard (`g`) |
| `:commit msg`, `:push`, `:pull` | | in the Code tab's checkout |
| `:prs`, `:issues`, `:ci` | | GitHub; an issue or a failed run can go to an agent |
| `:usage`, `:ports`, `:doctor` | | plan limits; servers listening; a checkup |
| `:notes` | | notes for agents |
| `:settings` | `,` | the settings: appearance, agents, crews, editor, keys, connections |
| `:shell` | `:sh`, `:term` | a plain terminal in the checkout (`:fire` closes it) |
| `:automations` | `:cron` | scheduled runs: run now, pause, past runs, delete |
| `:automate when prompt` | `:schedule` | `daily 09:00 …`, `weekly fri 17:00 …`, `hourly :15 …`, `"0 9 * * 1-5" …` |
| `:mcp [add …]` | | MCP servers: on or off here, add (a command, URL or JSON), remove |
| `:skills` | | skills agents read; install Cosmo's for every agent |
| `:plugins [add …]` | | plugins: their actions and panes, on or off, update, log, remove; install from `owner/repo` or a folder |
| `:sources [words]` | `:linear`, `:jira` | Linear and Jira issues; hand one to an agent |
| `:connect linear`, `:connect jira site email` | | connect (asks for the token), `:disconnect` forgets |
| `:machines [add user@host]` | `:ssh` | saved SSH and WSL machines; open a folder on one |
| `:accounts` | `:login` | which account each agent runs as; add one and sign in |
| `:workspaces`, `:cd folder` | `:recent` | open another folder here |
| `:q` | `:quit` | leave; agents keep running in Cosmo's background core |
| `:lights-out` | `:shutdown` | leave and stop every agent |

## Mouse

Everything you see can be clicked: tabs, sessions, worktrees, radar lines
(they open the file in Neovim), diagrams, screens, the key hints at the
bottom and the answers of a question. What is under the pointer lights up,
and in terminals that can, the pointer becomes a hand. A right click opens
a menu (a session: open its code, fire, rehire; a diagram box: connect,
change type, delete). Double-click a session to show it, a worktree to
open its code, a screen to open it in the browser. The wheel moves through
lists and zooms diagrams. In an agent's terminal or in Neovim the mouse
goes to the program. `mouse = false` in `config.toml` turns it off.

## Code in Neovim

The Code tab runs `nvim` in a terminal pane, one per worktree, started in
that checkout so your language servers see the right files. The TUI talks
to it over its `--listen` socket: `:e` opens a file at its line, and
leaving warns about unsaved buffers. Set `editor` in `config.toml` for
another `nvim` than the one on PATH.

A Nerd Font in your terminal gets the icons and the diagrams' logos;
themes with `icons = "unicode"` or `"ascii"` need none (their diagrams
leave the logos out).

## Building

Rust (stable) and Zig 0.16 (Cosmo's terminal emulator is built with
it). `cargo build --release`.

## Licence

Apache-2.0.
