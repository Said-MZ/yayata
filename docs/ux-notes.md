# UX notes

I searched for TUI UX guidance before building (sources at the end). Most of it is practitioner advice, not a standard. This is what I took from it and where it shows up in yayata.

| Guidance | Applied as |
| --- | --- |
| Hover and click need visible feedback; keep hover and selection visually different | The row under the mouse gets a lighter background (`hover`). The selected row gets a darker background (`select`) plus an accent marker. Each icon (handle, checkbox, edit, delete) lights up on its own; delete turns red. Buttons invert on hover. |
| Clear click targets | Each action is an icon in its own 3-column slot (icon plus one space each side). Whole rows, tabs and the "Add todo" row are clickable. |
| Make mouse support discoverable | Every feature has a visible control, dim until set: a flag (priority), a clock (due) and a `⋯` menu on each row, a Sort pill and a countdown / date pill in the list header. A button bar (Add, Undo, Redo, Theme, Help, Quit) and a hint line that names the icons sit at the bottom. The sample first-run todos describe the gestures. `?` or the Help button opens a cheat sheet built from the live config. |
| Confirm deletes inline, and keep undo | Delete asks first with one inline row (Delete / Cancel, Enter / Esc) over the item, so a stray right-click cannot remove data. It is not a dialog: any other click cancels. Every change (also list changes and a whole drag) is one undo step. The status line says "deleted ... press u or click Undo". Undo and Redo are also buttons. |
| Drag needs a visible drop target and a way out | A tab drag shows a bold bar in the gap where the tab will land (hidden when the drop changes nothing) and underlines the lifted tab. The list moves only on release. Leaving the tab row hides the bar, and releasing there (or pressing any key) cancels. |
| Tree drag needs three distinct drop cues (above, below, inside) and horizontal control of the level | The todo moves live under the pointer. Rows are one line, so the pointer's row picks the position and its sideways travel picks the level (as in dnd-kit's sortable tree), clamped to the levels the neighbours allow. The lifted row turns solid accent, the todo it nests into is outlined and underlined, and the status line spells it out: `drop inside "x", above "y"` or `drop at top level, last`. A todo dragged across an open parent passes by at its own level, and only sideways travel nests it (a click or a sub-two-column wobble never moves or re-nests anything, and any key cancels the drag and puts the todo back). A folded parent unfolds when a todo lands inside it, so the todo never vanishes. Folding is an undo step, and a parent that loses its last child drops its fold flag. Children travel with the dragged todo, shown as one row. |
| Keyboard path for every action, mouse as an equal path | Every mouse action has a configurable vim-style key (see README). |
| Non-modal feedback in the status line | Messages (deleted, undo, theme, config warnings) show in the status line for 5 seconds. The delete prompt is the only thing that waits for an answer. |
| Blur-to-commit, Esc-to-cancel inline editing | Clicking elsewhere commits an edit. Esc cancels. Enter on a new todo adds it and keeps the box open for fast entry. Blank text is never saved. |
| Never lose data | Saves go to a temp file and are renamed. A corrupt data file stops the app with an error instead of being overwritten. |
| Fallbacks for terminals | Three icon presets (nerd, unicode, ascii). A "terminal too small" screen instead of a broken layout. |
| Mouse support varies by terminal | Documented in the README (tmux needs `set -g mouse on`). Truecolor is assumed for the themes. |

## Sources

- Tree drag-and-drop research: [DevExpress drop zones (before / after / child)](https://docs.devexpress.com/VCL/cxTL.TcxTreeListOptionsView.DropNodeIndicator), [Syncfusion: below-parent vs above-first-child ambiguity](https://www.syncfusion.com/feedback/62499/ui-improvement-for-row-drag-and-drop-in-treegrid), [Productboard drop indicator](https://design.productboard.com/latest/components/action/drop-indicator/usage-NSXjo6w7), [Blender tree-view drop into / before / after](https://projects.blender.org/blender/blender/issues/107742)
- [Terminal UX principles](https://freddie-portfolio.pages.dev/notes/terminal-ux-principles)
- [TUI design guidance (hover, selection, mouse hints)](https://tessl.io/registry/skills/github/administrakt0r/pro-skills-repo-administraktor/tui-design)
- [The Terminal Renaissance: designing beautiful TUIs](https://dev.to/hyperb1iss/the-terminal-renaissance-designing-beautiful-tuis-in-the-age-of-ai-24do)
- [Mouse support notes (terminal differences)](https://docs.page/Norbert515/nocterm~docs/interactivity/mouse)
- [UX patterns for CLI tools](https://lucasfcosta.com/2022/06/01/ux-patterns-cli-tools.html)
