# Changelog

All notable changes to yayata are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0] - 2026-12-12

### Added

- Priority per todo, from P0 (highest) to P7. Press `p` then a digit `0`-`7` to set it. Press `P` to clear it. The row shows a dim tag such as `P1`.
- Sort menu. Press `s` to sort a list by priority, name, status or due date, once or kept sorted. A list kept sorted shows `locked: <key>` in its title and keeps its order after restart. Press `s` and pick Unlock to go back to manual order.
- Due date per todo. Press `w` to open a prompt, type a phrase such as `3d`, `tomorrow 9am` or `fri 18:00`, and press Enter to save. An empty prompt clears the date.
- Due dates on rows. Press `T` to switch between a countdown (`2mo`, `3w`, `3d`, `5h`, `12m`) and a date. Overdue todos show a red `!`.
- Config: `due_view` (`"countdown"` or `"date"`) and `due_format` (default `"%b %d %H:%M"`). The actions `priority`, `clear_priority`, `sort`, `due_date` and `due_view` can be rebound under `[keys]`.
- Command line: `yayata todo priority <id> <0-7|P0-P7|none>`. `todo ls --json` now has `priority` and `due` fields, and `list ls --json` has `sorted_by`.

### Changed

- `todo move`, `todo indent` and `todo outdent` fail with a clear message on a list that is kept sorted.

## [0.2.0] - 2026-12-12

### Added

- Nested todos to any depth. Drag a todo sideways to nest or outdent it, or press `>` and `<`. Press `z` to fold, and `K` and `J` to swap with a sibling.
- Command line for scripts and agents: `yayata list` and `yayata todo` with `--json` output, and `yayata skill install` to install an agent skill.
- Live reload. The app picks up changes made by the command line, and it never overwrites a file that changed on disk.
- Reorder lists by dragging their tabs, or with `H` and `L`.
- Left and Right arrows switch lists.
- Custom themes. Put `<name>.toml` in `~/.config/yayata/themes/` and set `theme = "<name>"`.
- Built-in theme `material-ocean`.

### Changed

- Deleting a todo or a list now asks first. Press Enter to confirm, or Esc to cancel.
- Debug builds keep their data in `yayata-dev`, apart from release builds.

## [0.1.0] - 2026-12-12

### Added

- First release: a mouse-first todo app for the terminal. Click to add, check, edit, delete, drag to reorder, scroll and switch lists.
- Vim-style keys as a second way to do the same things.
- Several built-in themes, icon presets (nerd, unicode, ascii) and a TOML config for colors, icons, layout and keys.
- Todos are stored as JSON, with undo and redo.

[0.3.0]: https://github.com/Said-MZ/yayata/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Said-MZ/yayata/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Said-MZ/yayata/releases/tag/v0.1.0
