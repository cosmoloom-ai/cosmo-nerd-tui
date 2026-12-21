# Layouts

A layout says what is on screen and where: which panels, how big, in what
order, and when each one shows. It is a small text file, one piece per
line, indented under the piece it sits in. The four built-in layouts are
files too, in [`layouts/`](../layouts):

| layout | |
|---|---|
| `orbit` | the base: a sidebar with Orbit, the sessions and the worktrees; the open tab beside it |
| `cockpit` | a mission-control desk: badge, banner and gauges on top; crew, channel and telemetry columns; a teletype |
| `arcade` | a cabinet: banner and scores, player cards, the stage, a world map |
| `zen` | one pane: a tab line, the open tab, a Vim-like status line |

## Make one in a minute

```sh
cosmo-nerd-tui layout new mine            # a copy of orbit to change
cosmo-nerd-tui layout new mine zen        # or of any other layout
```

That writes `~/.config/cosmo-nerd-tui/layouts/mine.layout`. Use it with
`layout = "mine"` in `config.toml`, `:layout mine` in the app (or the
settings, `,`, which go through every layout), or from a theme. Keep the app running
while you edit: every save redraws it. A file saved half-written keeps the
last good layout on screen and says which line is wrong.

| command | |
|---|---|
| `layout list` | every layout, built-in and yours |
| `layout show NAME` | its text |
| `layout new NAME [FROM]` | a layout of yours, starting from FROM (orbit if not given) |
| `layout check NAME` | what in it does nothing: unknown pieces and options, with what you probably meant |
| `layout pieces` | every piece and option |
| `layout path` | where your layouts go |

## What a line says

```
column
  line 1 bg=surface
    segments
    tabs align=center room=70
    stats align=end
  row
    column 38 if width >= 110 else 32 id=sidebar
      mascot 13 if height >= 34 and art mascot
      sessions
      worktrees 13 if height >= 26
    main
  status 1
```

Each line is a piece's name, then any of these, in any order:

- **a size**, along its container: `12` cells, `8+` at least eight,
  `30%`, `*` the rest, `2*` twice the share of `*`, `auto` as big as it
  needs. Without one, a piece takes what is left.
- **options**: `key=value`, or a bare word for "on" (`bold`, `numbers`).
  Values with spaces go in quotes: `title="Channel {n:02}"`.
- **a condition**: `if …` shows the piece only when it holds; `else SIZE`
  gives it another size instead of hiding it.

The first quoted word is a piece's text: `text "cosmo :: "`, and
`art badge` names an art slot. `#` starts a comment. Indent with spaces;
tabs are a mistake.

### Containers

| | |
|---|---|
| `column` | pieces one above the other |
| `row` | pieces side by side |
| `layers` | pieces over each other, each from the top, as tall as its size: a header with tabs drawn over it |
| `line` | one line of text pieces: in order from the left; `align=end` ones from the right; `align=center` in the middle |
| `switch` | the first piece whose `if` holds (the last one is the fallback) |

`gap=1` puts cells between the pieces of a column or row.

### Pieces

| piece | | own options |
|---|---|---|
| `main` | the open tab: the session's chat or terminal, Neovim, the diagram or the screens | `cursor`, `wrap`, `inspector` |
| `terminal` | the selected session: its chat, or the agent's own screen | `chat` (on; off: always the screen), `cursor` (on), `wrap` (off) |
| `editor` | Neovim, in the selected worktree | |
| `diagram` | the open diagram | `inspector` (on) |
| `screens` | the screens, opened in your browser | |
| `sessions` | every session, two lines each | |
| `crew` | sessions as numbered seats with a context gauge | |
| `cards` | sessions as player cards in a row | |
| `sessiontabs` | sessions as tabs on one line: `1:branch*` | |
| `worktrees` | worktrees, then the radar | `radar` (on) |
| `telemetry` | worktrees, then alerts | |
| `worldmap` | worktrees as levels on a map | `art` (on) |
| `radar` | where two worktrees change the same file | |
| `diagrams` | the diagrams, and a new one | |
| `tabs` | the tabs: a row, or a column when taller than one line | `numbers`, `icons`, `short`, `side` |
| `status` | the mode, the key hints and the context | `style` (bar, arcade, vim), `chips` (the mode and keys on a block of colour), `context` (on) |
| `mode` | where the keyboard goes: AGENT, NVIM … | `style` (plain, badge, vim) |
| `hints` | the key hints | `style` (bar, chips, arcade, vim) |
| `context` | the selected session's context, as a meter | `width` |
| `segments` | powerline segments | `show` (logo, workspace, branch) |
| `stats` | working, needing you, the clock | |
| `text` | your own text: `text "{workspace} on {branch}"` | `color`, `bold`, `italic`, `underline`, `caps` |
| `mission` | the workspace, the branch, the mission clock | |
| `scores` | 1UP, the stage, credits | |
| `gauges` | meters: working, needs you, live, radar | |
| `mascot` | the theme's mascot art and what it says | `bubble` (on), `slot` |
| `art` | any art slot of the theme: `art badge` | |
| `banner` | the theme's banner art, or its banner text in block letters | `text` |
| `ticker` | the notices, scrolling | `speed` |
| `rule` | a line across | `notice`, `char` |
| `blank` | empty space | |

`main` holds one piece for each tab (`terminal`, `editor`, `diagram`,
`screens`, `project`) and passes its options to them. To set up a tab
yourself, use a `switch` instead:

```
switch
  terminal if tab == sessions frame=off wrap
  editor if tab == code
  diagram if tab == diagrams inspector=off
  project if tab == project
  screens
```

Pieces that fit in a `line`: `tabs`, `mode`, `hints`, `context`,
`segments`, `stats`, `text`, `mission`, `scores`, `sessiontabs`, `blank`.

### Options every piece takes

| | |
|---|---|
| `id=sidebar` | a name, for a theme's `[panels.sidebar]` |
| `hidden` | not drawn: its place goes to the others |
| `pad=1` | space inside: `1`; `1,2` (top and bottom, sides); `1,2,3,4` (top, right, bottom, left) |
| `bg=surface` | fills it with a colour first |
| `frame=panel` | `panel`: the theme's border and a title. `box`: a plain border. `off`: none |
| `title="…"` | the frame's title, with placeholders (below) |
| `icon=rocket` | the glyph before the title, a `[glyphs]` name; `icon=""` for none |
| `focus` | always drawn as the focused panel (`focus=false`: never). Without it, on the Sessions and Code tabs the panel that has the keys is (`h`/`l` move between the sessions, the worktrees and the pane; `enter` goes into the pane) |
| `border=double` | its frame's border: `rounded`, `plain`, `double`, `thick`, `ascii`, `pixel`, `block`, `none` |
| `titles=upper` | `upper` or `normal`, inside it |
| `align=end` | `start`, `center`, `end`: in a line, and for its text |
| `room=70` | in a line: drawn only when this many more columns are free |
| `optional` | in a line: left out when it would cover what comes before it |
| `colors.accent="#ff00aa"` | a palette colour, inside this piece only |

### Conditions

After `if`: compare `width`, `height` (of the container), `cols`, `rows`
(of the screen), `tab` (`sessions`, `code`, `diagrams`, `screens`),
`sessions`, `working`, `needs`, `worktrees`, `radar`, `diagrams`,
`screens` (how many) with `==`, `!=`, `<`, `<=`, `>`, `>=`. Join with
`and`, `or`, `not` and parentheses. `art mascot` holds when the theme has
that art.

```
crew 34 if width >= 120 else 28
cards 7 if tab == sessions and sessions > 0
rule 1 notice if needs > 0 or radar > 0
```

### Placeholders

Titles and `text` fill in `{name}`: `workspace`, `branch`, `clock`,
`secs`, `mode`, `count`, `sessions`, `working`, `needs`, `live`,
`worktrees`, `radar`, `conflicts`, and, for the selected session, `n`,
`agent`, `title`, `state`, `last`, `session_branch`. The Code tab has
`file` and `code_branch`; the diagram `diagram` and `kind`; the screens
`screen`. `{n:02}` pads with zeros, `{title:<20}` with spaces (`>` and
`^` too). A title whose placeholder has no value is left out.

## From a theme

A theme picks a layout in `[style]`, and can change any piece of it in
`[panels]`, by the piece's name (every one of that kind) or by its `id`:

```toml
[style]
layout = "cockpit"          # a built-in one, one of yours, or a file
                            # next to the theme: "neo.layout"

[panels.sessions]
title = "Crew {count}"
icon = "rocket"
border = "double"

[panels.sidebar]            # the piece with id=sidebar
size = "30"                 # size, if and else change its place too
"colors.border" = "#ff2e88"

[panels.worktrees]
hidden = true
```

Or it can carry its own layout, written in the theme:

```toml
[layout]
tree = """
column
  line 1
    tabs
    stats align=end
  main
  status 1 style=vim
"""
```

`theme check` names `[panels]` that match nothing in the theme's layout,
and options that do nothing.
