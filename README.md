# cosmo-nerd-tui

[Cosmo](https://github.com/cosmoloom-ai/cosmo) in the terminal, for people
who like their tools with a bit of character.

Run coding agents in their own git worktrees, read and write the code in
Neovim (yours, with your config), watch the conflict radar, open the
workspace's screens in your browser, and draw and edit diagrams with the
mouse, all from a terminal. It works on the same `.cosmo/` folder
as the desktop app: what one starts, the other sees.

Everything on screen is themeable. A theme is a TOML file with a palette,
borders, icons, a spinner, a layout, and pixel art: a PNG, an animated GIF,
or a pixel map written right in the file. Four themes come built in:

| theme | layout | |
|---|---|---|
| `orbit` | orbit | the base: calm panels, Orbit the planet in the sidebar |
| `kosmos` | cockpit | space-race poster: red and gold, a beeping Sputnik |
| `arcade` | arcade | neon cabinet: player cards, a world map, press start |
| `phosphor` | zen | green screen: one pane, ASCII only |

Making your own is described in [docs/themes.md](docs/themes.md).

## Status

The core works (sessions, keys, worktrees and the radar through
`cosmo-core`; diagram editing with undo). The screens are layout templates
with made-up data while the look is being settled:

```sh
cargo run -- --preview orbit      # or cockpit, arcade, zen
```

In the preview, `Tab` switches tabs, `t` themes, `l` layouts, `j`/`k`
sessions. On the diagram, drag boxes with the mouse, scroll to zoom, `a`
adds a box, `c` then a click connects, `x` deletes, `L` lays it out, `u`
undoes.

## Keys and commands

Agent terminals and Neovim get every key. Cosmo's own keys come after a
prefix, `ctrl+\` (set `prefix` in `config.toml`); `ctrl+\` twice sends it
through. `:` opens a Vim-style command line, with completion:

| command | alias | |
|---|---|---|
| `:hire [agent] [message]` | `:new` | start an agent session |
| `:fire` | `:stop` | stop the selected agent; its session stays |
| `:layoff` | `:stop-all` | stop every running agent (asks first; sessions stay) |
| `:rehire` | `:reopen` | bring the selected session back |
| `:standup` | `:status` | what every agent is doing |
| `:e file[:line]` | `:edit`, `:nvim` | open a file in Neovim |
| `:radar` | `:conflicts` | where worktrees change the same code |
| `:theme id`, `:layout name` | | switch the look |
| `:q` | `:quit` | leave; agents keep running in Cosmo's background core |

## Code in Neovim

The Code tab runs `nvim` in a terminal pane, one per worktree, started in
that checkout so your language servers see the right files. The TUI talks
to it over its `--listen` socket: `:e` opens a file at its line, and
leaving warns about unsaved buffers. Set `editor` in `config.toml` for
another `nvim` than the one on PATH.

A Nerd Font in your terminal gets the icons; themes with `icons = "unicode"`
or `"ascii"` need none.

## Building

Rust (stable) and Zig 0.16 (Cosmo's terminal emulator is built with
it). `cargo build --release`.

## Licence

Apache-2.0.
