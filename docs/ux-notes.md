# UX notes

I searched for TUI UX guidance before building (sources at the end). Most of it is practitioner advice, not a standard. This is what I took from it and where it shows up in yayata.

| Guidance | Applied as |
| --- | --- |
| Hover and click need visible feedback; keep hover and selection visually different | The row under the mouse gets a lighter background (`hover`). The selected row gets a darker background (`select`) plus an accent marker. Each icon (handle, checkbox, edit, delete) lights up on its own; delete turns red. Buttons invert on hover. |
| Clear click targets | Each action is an icon in its own 3-column slot (icon plus one space each side). Whole rows, tabs and the "Add todo" row are clickable. |
| Make mouse support discoverable | A button bar (Add, Undo, Redo, Theme, Help, Quit) and a hint line sit at the bottom. The sample first-run todos describe the gestures. `?` or the Help button opens a cheat sheet built from the live config. |
| Confirm deletes inline, and keep undo | Delete asks first with one inline row (Delete / Cancel, Enter / Esc) over the item, so a stray right-click cannot remove data. It is not a dialog: any other click cancels. Every change (also list changes and a whole drag) is one undo step. The status line says "deleted ... press u or click Undo". Undo and Redo are also buttons. |
| Drag needs a visible drop target and a way out | A tab drag shows a bold bar in the gap where the tab will land (hidden when the drop changes nothing) and underlines the lifted tab. The list moves only on release. Leaving the tab row hides the bar, and releasing there (or pressing any key) cancels. |
| Keyboard path for every action, mouse as an equal path | Every mouse action has a configurable vim-style key (see README). |
| Non-modal feedback in the status line | Messages (deleted, undo, theme, config warnings) show in the status line for 5 seconds. The delete prompt is the only thing that waits for an answer. |
| Blur-to-commit, Esc-to-cancel inline editing | Clicking elsewhere commits an edit. Esc cancels. Enter on a new todo adds it and keeps the box open for fast entry. Blank text is never saved. |
| Never lose data | Saves go to a temp file and are renamed. A corrupt data file stops the app with an error instead of being overwritten. |
| Fallbacks for terminals | Three icon presets (nerd, unicode, ascii). A "terminal too small" screen instead of a broken layout. |
| Mouse support varies by terminal | Documented in the README (tmux needs `set -g mouse on`). Truecolor is assumed for the themes. |

## Sources

- [Terminal UX principles](https://freddie-portfolio.pages.dev/notes/terminal-ux-principles)
- [TUI design guidance (hover, selection, mouse hints)](https://tessl.io/registry/skills/github/administrakt0r/pro-skills-repo-administraktor/tui-design)
- [The Terminal Renaissance: designing beautiful TUIs](https://dev.to/hyperb1iss/the-terminal-renaissance-designing-beautiful-tuis-in-the-age-of-ai-24do)
- [Mouse support notes (terminal differences)](https://docs.page/Norbert515/nocterm~docs/interactivity/mouse)
- [UX patterns for CLI tools](https://lucasfcosta.com/2022/06/01/ux-patterns-cli-tools.html)
