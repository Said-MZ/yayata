---
name: yayata
description: Read and edit the user's yayata todo lists from the command line. Use when the user asks to add, check off, list, move, nest or delete todos or todo lists, or to plan work into their todo app. Safe to run while the yayata app is open.
---

# yayata

`yayata` is a terminal todo app. Its command line edits the same data as the app. The app reloads within about half a second of a change, so run these commands freely, even while the user has the app open.

Rules:

- Never edit the data file by hand. Use these commands; they take a lock.
- Todos have a stable numeric `id`. Read ids with `todo ls`, then pass them to other commands. Positions change while the app is open; ids do not. An id is never reused, so a stale id gives an error, not another todo.
- Add `--json` to any command for machine-readable output. Errors, including usage errors, then go to stderr as `{"error": "..."}` with a non-zero exit code.
- A list is named by its name (any case) or its 1-based position.
- A todo can have children (nesting has no depth limit). Moving, deleting, folding and indenting act on the todo together with its children.

## Commands

```sh
yayata list ls                          # lists with open/done counts
yayata list add "Groceries"
yayata list rename Inbox "Today"
yayata list move Today 1                # move to position 1
yayata list rm Groceries                # deletes its todos too; the last list stays

yayata todo ls [--list Inbox] [--open]  # ids, nesting, done state
yayata todo add "Buy milk" [--list Groceries] [--under 7]
yayata todo done 3 4                    # one or more ids
yayata todo undone 3
yayata todo edit 3 "Buy oat milk"
yayata todo rm 3 4                      # with their children
yayata todo move 3 --before 5           # or --after 5, --under 5, --list Later
yayata todo priority 3 P1             # P0 (highest) to P7, or "none" to clear
yayata todo indent 3                    # nest under the todo above
yayata todo outdent 3                   # out of its parent
```

A list the user keeps sorted (`list ls` shows `sorted_by`) refuses `move`, `indent` and `outdent`; new and edited todos land in their sorted place, so use ids, not positions. `--before`, `--after` and `--under` work inside one list. `--list` moves the todo to the end of another list, at top level.

## JSON shapes

- `list ls`, `list add|rename|rm|move`: `{"lists": [{"position", "name", "open", "done", "total", "sorted_by"}]}`
- `todo ls`, `todo done|undone`: `{"todos": [{"id", "text", "done", "list", "depth", "parent", "collapsed", "priority"}]}`; `parent` is the parent's id or `null`, `priority` is 0 to 7 or `null`
- `todo add|edit|priority|move|indent|outdent`: `{"todo": {...}}`
- `todo rm`: `{"deleted": [ids]}`

## Working well

1. Run `yayata todo ls --json` first and work from the ids it returns.
2. To plan a task, add a parent with `todo add`, read its `id` from the output, then add each step with `--under <id>`.
3. Prefer `todo done` over `todo rm` for finished work: the user can still see it.
4. Do not mass-delete or rewrite lists the user did not ask about.
5. `list rm` deletes a list and every todo in it at once, with no prompt. Ask the user first. If two lists differ only in case, name the one you mean by its position.
