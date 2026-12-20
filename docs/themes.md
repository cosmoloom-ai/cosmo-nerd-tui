# Themes

A theme is one TOML file. It sets the colours, the borders, the icon set,
the spinner, the layout, and pixel art for a few named places on screen.
A theme can inherit another one and change only what it wants.

The built-in themes are `orbit` (the base), `kosmos`, `arcade` and
`phosphor`. Their files are in [`themes/`](../themes) and are good starting
points.

## Where your themes go

```
~/.config/cosmo-nerd-tui/            (Linux, macOS; $XDG_CONFIG_HOME is honoured)
%APPDATA%\cosmo-nerd-tui\            (Windows)
├── config.toml                      theme = "sakura"
└── themes/
    ├── sakura/
    │   ├── theme.toml
    │   └── mascot.gif               pictures sit next to the theme
    └── night.toml                   a theme without pictures can be one file
```

`COSMO_NERD_TUI_HOME` moves the whole folder. A theme's id is its folder
or file name. A theme of yours with the id of a built-in one replaces it
and may inherit it (`inherits = "orbit"` inside `orbit.toml` works).

## A small theme

```toml
[meta]
name = "Sakura"
author = "you"
description = "Pink on plum, a cat in the corner."
inherits = "orbit"          # everything not set here comes from orbit

[palette]
bg = "#1a1020"
surface = "#22142a"
accent = "#ff7eb6"
accent2 = "#ffd6e8"
border_focus = "accent"     # a palette name instead of a colour

[style]
layout = "orbit"            # orbit, cockpit, arcade or zen
border = "rounded"
spinner = "moon"

[art.mascot]
image = "mascot.gif"        # PNG or GIF; a GIF animates
fit = "contain"
```

Anything that cannot be read is reported and skipped; the rest of the
theme still applies. A theme with no `inherits` starts from `orbit`.

## `[meta]`

| key | |
|---|---|
| `name` | Shown in the theme picker. |
| `author`, `description` | Shown in the theme picker. |
| `inherits` | Another theme's id. Up to 8 levels. |

## `[palette]`

Colours are `#rrggbb` (or `#rgb`), or the name of another palette entry.
You can add names of your own (for pixel art, say) next to these:

| name | used for |
|---|---|
| `bg` | the screen, terminals, the diagram canvas |
| `surface` | panels |
| `raised` | things on panels: picked items, cards |
| `fg`, `dim`, `faint` | text, quieter text, lines and hints |
| `accent`, `accent2` | focus, badges, banner letters, highlights |
| `ok`, `warn`, `err`, `info` | done, needs you, failed, branches and links |
| `border`, `border_focus` | panel frames, the focused panel's frame |
| `selection` | the selected row |

## `[ansi]`

The 16 colours agents print with in their terminals. Left out, they come
from the palette (red is `err`, green `ok`, yellow `warn`, blue `info`; the
bright ones a step lighter). Names: `black red green yellow blue magenta
cyan white`, and the same with `bright_` in front.

## `[style]`

| key | values |
|---|---|
| `layout` | `orbit`, `cockpit`, `arcade`, `zen` |
| `border` | `rounded`, `plain`, `double`, `thick`, `ascii`, `pixel`, `block`, `none` |
| `icons` | `nerd` (needs a [Nerd Font](https://www.nerdfonts.com)), `unicode`, `ascii` |
| `spinner` | `orbit`, `braille`, `dots`, `line`, `blocks`, `moon`, `star`, `pacman`, or a list of frames: `["◐", "◓", "◑", "◒"]` |
| `spinner_fps` | frames per second |
| `bar` | meter cells, full and empty: `["█", "░"]` |
| `titles` | `upper` or `normal` |
| `banner` | text drawn in the block font where a layout has a banner (A–Z, 0–9, Cyrillic) |

## `[glyphs]`

Replace any icon: `branch = ""`. Names:

`agent session terminal worktree branch folder diagram code neovim screen radar merge
ok warn err info queued working waiting waiting_agent idle done failed
stopped node edge arrow bullet sep_left sep_right cap_left cap_right clock
cpu mic search plus close star heart rocket planet help keyboard theme
browser dirty ahead`

## Art

`[art.<slot>]` puts a picture in a slot. The layouts use these slots:

| slot | where |
|---|---|
| `mascot` | orbit: top of the sidebar; cockpit: the orbit track; arcade: the world map |
| `banner` | cockpit and arcade headers (instead of the `banner` text) |
| `badge` | cockpit header, left of the banner |
| `splash` | shown when there is nothing to show yet |

A slot takes one of three kinds of art.

**A picture.** `image = "file.png"` or a GIF (animated GIFs play, up to 64
frames). Each pixel becomes half a cell: a 32 × 24 picture takes 32 columns
and 12 rows. Transparent pixels show the panel behind them. Pictures over
400 pixels a side are scaled down.

**A pixel map.** Rows of characters, each one a pixel, and a legend that
says which colour each character is. `.`, space and `_` are transparent.
Colours in the legend can be palette names, so a child theme that only
changes its palette recolours the parent's art too.

```toml
[art.badge]
legend = { r = "accent", y = "accent2" }
pixels = """
....r....
...rrr...
rrrrrrrrr
.rrryrrr.
..rr.rr..
.rr...rr.
"""
```

For an animation give `frames = ["""…""", """…"""]` instead of `pixels`.

**Text art.** `text = """…"""` (or `text_file = "art.txt"`) in one
`color`. A line of `---` starts the next frame.

Every kind takes:

| key | |
|---|---|
| `fps` | frames per second (0: the first frame only) |
| `fit` | `contain` (default; whole-number scaling keeps pixels crisp), `native`, `stretch` |
| `anchor` | `center` (default), `top`, `bottom`, `left`, `right` |
| `enabled` | `false` removes art the parent theme put in this slot |

Pixel art looks best in a terminal whose font draws block characters
(`▀ ▄ █`) edge to edge, which most do.

## Making pixel art

Any editor that saves PNG or GIF works: Aseprite, Piskel (free, in the
browser), LibreSprite. Keep it small: 24 to 40 pixels wide fits a sidebar.
Draw on a transparent background, and use only art you made or may share.
