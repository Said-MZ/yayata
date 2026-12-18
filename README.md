# yayata

Yet another yata: a todo app for the terminal. Mouse first, vim keys second. Written in Rust with [ratatui](https://ratatui.rs).

![yayata demo: add, nest, fold, priority, due dates, sort, mouse clicks](docs/demo.gif)

![yayata with the tokyonight theme](docs/screenshot.svg)

<sub>Rendered from the real UI by `cargo run --example screenshot`. A [gruvbox](docs/screenshot-gruvbox.svg) version is in `docs/`.</sub>

## Install and run

Homebrew (macOS arm64 and Intel, Linux x86_64 and arm64):

```sh
brew install Said-MZ/tap/yayata
yayata
```

From source (needs Rust 1.89+):

```sh
cargo install --path .
```

Use a [Nerd Font](https://www.nerdfonts.com) for the default icons, or set `icons.preset = "unicode"` or `"ascii"`. Themes use truecolor. In tmux, enable the mouse with `set -g mouse on`.

## Mouse

| Do this | To get this |
| --- | --- |
| Click the checkbox | Check or uncheck |
| Click `+ Add todo` (or the Add button) | Add. Enter adds and keeps the box open. Esc stops. |
| Double-click the text, or click the pencil | Edit inline. Enter or a click elsewhere saves. Esc cancels. |
| Click the flag (or the `P1` chip) on a row | Pick the priority: a row of chips `none`, `P0` ... `P7` replaces the row. Click one, or press `0`-`7` (`-` clears). Click elsewhere or press Esc to leave it. Chips are colored from P0 red to P5 blue; P6 and P7 are dim. |
| Click the clock (or the due date) on a row | Set the due date. Click one of `Today` (18:00), `Tomorrow` (09:00), `Next week` (Monday 09:00) or `Clear`, or type a date (`3d`, `fri 18:00`) and press Enter. Clicking away from an empty prompt keeps the old date. |
| Click `Sort` (or the lock) in the list header | Open the sort menu, then click a row: sort once, keep sorted, or Unlock. Esc or a click outside closes it. |
| Click `countdown` / `date` in the list header | Switch how due dates show on the rows. Only shown while the list has a due date. |
| Click the cross | Ask to delete (with its children) (the prompt keys are fixed to Enter and Esc, not the key map). Click Delete or press Enter to confirm; click Cancel, click elsewhere or press Esc to keep it. Undo with `u` or the Undo button. |
| Click `⋯` on a row, or right-click a todo | Row menu: Indent, Outdent, Move up, Move down, Move to list, Priority, Due date, Delete (still asks first). Click a line; Esc or a click outside closes it. |
| Drag the handle or the text | Reorder (one undo step). Drag sideways too (a few columns, so a wobble does nothing): right nests under the todo above, left moves out of the parent. A todo dragged past an open parent stays at its own level; pull it sideways to nest it. Any key cancels a drag. Children travel with their parent. The lifted row turns solid, the new parent is outlined, and the status line says where it lands. |
| Click the chevron | Fold or unfold a todo's children (undo reverts it) |
| Mouse wheel | Scroll. Over the tabs it switches list. |
| Click a tab, `+` tab | Switch list, new list |
| Drag a tab | Reorder lists. A bar between tabs shows where it lands. Release to drop. Releasing off the tab row, or any key, cancels. |
| Double-click a tab / right-click a tab | Rename / delete the list (asks first) |
| Bottom buttons | Add, Undo, Redo, Theme, Help, Quit |

## Keyboard (defaults)

`j`/`k` move, `g`/`G` first/last, `space` or `x` toggle, `a` add, `e` or `enter` edit, `d` delete, `u` undo, `ctrl+r` redo, `K`/`J` swap the todo with its previous/next sibling, `>`/`<` nest it under the todo above / move it out of its parent, `s` opens the sort menu (`j`/`k`, `enter`, `esc`), `z` folds (a child folds its parent), `p` opens the priority picker (then a digit `0`-`7`, P0 is highest; any other key closes it) and `P` clears it, `H`/`L` move the list left/right, `tab`/`l`/`→` and `backtab`/`h`/`←` switch list (wraps around), `n` new list, `r` rename list, `D` delete list, `t` cycle theme, `?` help, `q` quit. While editing: `enter`, `esc`, arrows, `home`/`end`, `ctrl+u` clears.

## Command line and agent skill

`yayata` with no command opens the app. With a command it edits the same data and exits. It is safe to run while the app is open: every change takes a file lock, and the app reloads within about half a second.

```sh
yayata list ls
yayata todo add "Buy milk" --list Groceries     # prints the new todo and its id
yayata todo ls --open --json
yayata todo done 3
yayata todo move 5 --under 2                    # also --before, --after, --list
yayata todo indent 4
```

Commands are `list` and `todo` plus a verb (`ls add rename rm move` for lists; `ls add done undone edit priority rm move indent outdent` for todos). Todos are addressed by a stable `id` (shown by `todo ls`), not by position. `--json` prints JSON, and errors go to stderr as `{"error": "..."}` with exit code 1. Run `yayata todo --help` for the details.

To teach an AI agent (Claude Code, or any tool that reads `~/.agents/skills`) to use it, run one line:

```sh
yayata skill install     # copies skills/yayata/SKILL.md to ~/.claude/skills/yayata and ~/.agents/skills/yayata
```

## Data

Todos are stored as JSON in `~/.local/share/yayata/todos.json` (`$XDG_DATA_HOME` is honored, or set `$YAYATA_DATA`). Debug builds (`cargo run`) use `~/.local/share/yayata-dev/todos.json` instead, so development never touches your real todos; `--help` prints the active path in debug builds. `$YAYATA_DATA` overrides both. The file is saved after every change. Undo history lives only in memory.

Todos nest to any depth. Each todo in the file is flat, in outline order, with an `"id"` and an optional `"depth"` (0 when absent) and `"collapsed"`. Files written before nesting or ids have none of these: they load as top-level todos, get ids in order, and keep everything else. The app and the command line write the file under `<file>.lock`; the app never overwrites a file that changed since it last read it. A list kept sorted has `"sort": "priority"`, `"name"` or `"status"`. An older yayata that reads a nested file shows the todos flat and loses nothing, but it drops `depth` the next time it saves.

## Config

File: `~/.config/yayata/config.toml` (`$XDG_CONFIG_HOME` is honored, or set `$YAYATA_CONFIG`). All keys are optional. See the full commented [config.example.toml](config.example.toml). A syntax error stops the app with a message. A bad value (unknown theme, bad color, unparsable key) is shown as a warning in the status line and the default is used.

```toml
theme = "catppuccin"          # tokyonight | catppuccin | gruvbox | nord | dracula | rosepine | material-ocean

[colors]                      # override any color of the theme, as #rrggbb
accent = "#ff9e64"

[icons]
preset = "unicode"            # nerd | unicode | ascii
delete = "󰆴"                  # override single icons

[layout]
border = "double"             # rounded | plain | double | thick
show_buttons = true
padding = 2
sibling_gap = 1               # blank rows between top-level todos (0-20, default 1)
nest_gap = 0                  # blank rows around and inside nested groups (0-20, default 0)
separator = "line"            # line | none: a thin line in the blank rows between top-level todos
separator_opacity = 4         # how strongly the line shows, in percent (0-100, default 4)

[keys]                        # an entry replaces the default keys of that action
quit = ["q", "ctrl+q"]
down = ["j", "down", "n"]
```

Spacing: `sibling_gap` is the number of blank rows before every top-level todo, so it separates top-level todos and ends a nested group. `nest_gap` is the number of blank rows before every nested todo, so it sets the space between a parent and its children and between the children. Values above 20 are cut to 20, a negative value becomes 0, and a value that is not a whole number keeps the default, each with a warning in the status line. `separator` fills the blank rows between top-level todos with a thin solid line (`line`, the default), or leaves them blank (`none`). The line color is the theme's `bg` blended toward its `fg` by `separator_opacity` percent (0 to 100, default 4; 0 hides the line, larger values show it more), so it works on every theme, built-in or your own. A terminal without truecolor (`COLORTERM` not `truecolor` or `24bit`) gets the nearest of the 256 colors that differs from the background. With a gap of more than one row the line goes in the middle one. Rows between nested todos stay blank. Mouse clicks only hit the todo rows, never the blank rows or the line. There is no settings screen in the app, so these keys live in the config file only.

Custom themes: drop a file such as `~/.config/yayata/themes/mytheme.toml` (or `$YAYATA_THEMES`) with the twelve color keys below, each as `"#rrggbb"` (and optionally `p0` ... `p7` for the priority chips), then set `theme = "mytheme"`. Copy one of the [built-in themes](themes) as a start. A missing or bad key shows a warning naming the file and key. The `t` key cycles the built-in themes only.

Colors: `bg fg dim accent accent2 done select hover border danger success bar`, and the optional priority colors `p0 p1 p2 p3 p4 p5 p6 p7` (defaults from red to blue, darker on a light background; `p6` and `p7` default to `dim`). Icons: `checked unchecked add delete edit handle list sep_left sep_right expanded collapsed priority due sort lock more`. Actions: `quit down up top bottom toggle add edit delete undo redo move_up move_down move_list_left move_list_right indent outdent fold priority clear_priority next_list prev_list new_list rename_list delete_list due_date due_view theme help`. Key syntax: a character (`j`, `G`, `?`), a name (`space enter esc tab backtab backspace delete up down left right home end`), and optional `ctrl+`, `alt+`, `shift+` prefixes.

## Develop

Debug builds keep their data in the `yayata-dev` directory, release builds in `yayata`. Existing todos are not copied, so a first `cargo run` starts empty (copy `todos.json` over by hand if you want it). Config is shared in both, so a dev build uses your real theme and keys.

```sh
cargo test                                          # model, config, headless UI/mouse tests, CLI tests
cargo llvm-cov --fail-under-lines 90                # coverage gate used in CI (needs cargo-llvm-cov)
cargo run --example screenshot -- gruvbox out.svg   # render a theme to SVG
# re-record the demo GIF (real binary, scripted mouse clicks, throwaway data; needs python3 and agg):
python3 docs/demo/record.py target/release/yayata docs/demo/demo.cast
agg --font-size 16 --fps-cap 15 --last-frame-duration 3 docs/demo/demo.cast docs/demo.gif
```

Layout: `model` (todos, undo, JSON and locking, no UI), `cli` (the `list`/`todo`/`skill` commands), `config/` (theme, icons, key map), `app/` (state, mouse, keys, inline editor), `ui/` (drawing only). The lint set is `clippy::pedantic` (see `Cargo.toml`); CI runs it with `-D warnings`.

Releases are built by [cargo-dist](https://opensource.axo.dev/cargo-dist/) when a version tag is pushed. Maintainer steps: [docs/releasing.md](docs/releasing.md).

Design notes on the UX choices: [docs/ux-notes.md](docs/ux-notes.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
