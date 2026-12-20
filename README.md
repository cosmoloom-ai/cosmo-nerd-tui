# cosmo-nerd-tui

[Cosmo](https://github.com/cosmoloom-ai/cosmo) in the terminal, for people
who like their tools with a bit of character.

Run coding agents in their own git worktrees, watch the conflict radar,
open the workspace's screens in your browser, and draw and edit diagrams
with the mouse, all from a terminal. It works on the same `.cosmo/` folder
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

A Nerd Font in your terminal gets the icons; themes with `icons = "unicode"`
or `"ascii"` need none.

## Building

Rust (stable) and Zig 0.16 (Cosmo's terminal emulator is built with
it). `cargo build --release`.

## Licence

Apache-2.0.
