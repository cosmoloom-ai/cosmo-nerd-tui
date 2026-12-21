# Themes

A theme is one TOML file. It sets the colours, the borders, the icon set,
the spinner, the layout and any panel in it, every word on screen, and
pixel art for a few named places. A theme can inherit another one and
change only what it wants.

The built-in themes are `orbit` (the base), `kosmos`, `arcade` and
`phosphor`. Their files are in [`themes/`](../themes) and are good starting
points.

## Make one in a minute

```sh
cosmo-nerd-tui theme new mine            # starts from orbit
cosmo-nerd-tui theme new mine kosmos     # or from any other theme
cosmo-nerd-tui --theme mine              # use it
```

`theme new` writes `themes/mine/theme.toml` with every colour and setting
of the theme it starts from, each one commented out. Take the `#` off a
line, change the value and save: a running cosmo-nerd-tui redraws with
it at once. A file saved half-written keeps the last good look on screen
and says which line is wrong.

Inside the app, `t` (or `:theme`) opens the theme picker: moving through
it shows each theme on the spot, Enter or a click keeps it, Esc goes back.
`:theme new mine` makes a new one from the theme on screen.

| command | |
|---|---|
| `theme list` | every theme, built-in and yours |
| `theme new ID [FROM]` | a theme of yours, starting from FROM (orbit if not given) |
| `theme copy BUILTIN [ID]` | a built-in theme written out whole, to change anything |
| `theme check ID` | what in the file does nothing: unknown keys (with what you probably meant), colours that are not colours, missing pictures, `[panels]` that match nothing |
| `theme texts [ID]` | every text on screen, with the theme's words: copy what you want into `[text]` |
| `theme path` | where your themes go |

Two examples to copy into your themes folder:
[`examples/themes/neo-tokyo`](../examples/themes/neo-tokyo) sets every part
of a theme, each line explained, with its pixel art written in the file;
[`examples/themes/sakura`](../examples/themes/sakura) uses a picture: swap
its `mascot.gif` for your own pixel art.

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
| `layout` | `orbit`, `cockpit`, `arcade`, `zen`, a layout of yours, or a file next to the theme: `"neo.layout"` ([layouts.md](layouts.md)) |
| `border` | `rounded`, `plain`, `double`, `thick`, `ascii`, `pixel`, `block`, `none` |
| `icons` | `nerd` (needs a [Nerd Font](https://www.nerdfonts.com)), `unicode`, `ascii` |
| `spinner` | `orbit`, `braille`, `dots`, `line`, `blocks`, `moon`, `star`, `pacman`, or a list of frames: `["◐", "◓", "◑", "◒"]` |
| `spinner_fps` | frames per second |
| `bar` | meter cells, full and empty: `["█", "░"]` |
| `titles` | `upper` or `normal` |
| `banner` | text drawn in the block font where a layout has a banner (A–Z, 0–9, Cyrillic) |

## `[tabs]`

Where the five tabs (`sessions`, `code`, `diagrams`, `screens`, `project`) go, in
what order, and what they are called.

```toml
[tabs]
position = "left"                 # layout, top, bottom, left, right, hidden
align = "start"                   # start, center, end
style = "underline"               # block, underline, brackets
icons = true
numbers = false
order = ["code", "sessions", "diagrams"]
labels = { sessions = "Crew", code = "Source" }
```

| key | |
|---|---|
| `position` | `layout` (default): where the layout puts them. `top` or `bottom`: a row of their own across the screen. `left` or `right`: a column, like an activity bar. `hidden`: no tab bar; keys and commands still switch tabs |
| `align` | where along their bar: `start`, `center`, `end` (default: centred on a row, from the top in a column) |
| `style` | how the open tab stands out: `block` (filled with `accent`), `underline` (accent text; a bar on the outer edge in a column), `brackets` (`[Code]`) |
| `icons` | an icon before each name (default: as the layout likes) |
| `numbers` | `1:` `2:` … before each name: the keys that open them |
| `order` | the tabs in the order they show; `1`-`4` and Tab follow it. A tab left out is hidden from the bar (commands such as `:e` still open it) |
| `labels` | other names for tabs, by id |

## `[layout]` and `[panels]`

The layout is what is on screen and where: see [layouts.md](layouts.md).
A theme can bring its own, written in the file:

```toml
[layout]
tree = """
column
  line 1
    tabs numbers
    stats align=end
  row
    sessions 30
    main
  status 1 style=vim
"""
```

and change any piece of the layout it uses, by the piece's name (all of
that kind) or by its `id`, with the options of [layouts.md](layouts.md#options-every-piece-takes):

```toml
[panels.sessions]
title = "Crew {count}"            # {placeholders} work
icon = "rocket"
border = "double"
colors.border = "#ff2e88"         # this panel only

[panels.worktrees]
hidden = true

[panels.sidebar]                  # the piece with id=sidebar
size = "30"                       # size, if, else move it too
```

## `[text]`

Every word the TUI draws is the theme's to change: the mascot's lines,
the states of a session, the modes, the key hints, the titles, the
menus, the layoff question. `cosmo-nerd-tui theme texts` prints them all,
grouped, ready to copy:

```toml
[text.state]
working = "on it"
needs_you = "HELP"

[text.mode]
sessions = "CREW"

[text.hint]
quit = "abort"

[text.mascot]
needs = "{needs} sessions need you!"
needs_one = "One session needs you!"   # _one: when the number is 1
```

`{name}` is filled in (`{needs:02}` pads with zeros, `{title:<20}` with
spaces). A text that is not one the TUI draws is named by `theme check`.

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
