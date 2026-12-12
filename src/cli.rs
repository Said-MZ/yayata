//! The command line for scripts and agents: `yayata list ...`, `yayata todo ...`,
//! `yayata skill install`. Every change runs under the data file's lock and re-reads the
//! file first, so it is safe while the app is open (the app reloads when the file changes).
//! Todos are addressed by their stable id, never by position.
use crate::model::{List, MAX_PRIORITY, SortKey, Store, Undo};
use anyhow::{Context, Result, anyhow, bail};
use clap::{ArgGroup, CommandFactory, FromArgMatches, Parser, Subcommand};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const HELP: &str = "Without a command, yayata opens the app.\n\n\
    config: $YAYATA_CONFIG or ~/.config/yayata/config.toml\n\
    data:   $YAYATA_DATA, else the default file named below\n\
    keys:   press ? inside the app";

const SKILL: &str = include_str!("../skills/yayata/SKILL.md");

#[derive(Parser, Debug)]
#[command(
    version,
    about = "A mouse-first todo app for the terminal",
    after_help = HELP
)]
pub struct Cli {
    /// Print JSON (errors go to stderr as {"error": "..."})
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Lists (the tabs)
    #[command(subcommand)]
    List(ListCmd),
    /// Todos
    #[command(subcommand)]
    Todo(TodoCmd),
    /// The agent skill that teaches an AI agent this command line
    #[command(subcommand)]
    Skill(SkillCmd),
}

#[derive(Subcommand, Debug)]
pub enum ListCmd {
    /// Show the lists with their counts
    Ls,
    /// Add a list
    Add { name: String },
    /// Rename a list (by name or 1-based position)
    Rename { list: String, name: String },
    /// Delete a list and its todos (the last list cannot be deleted)
    Rm { list: String },
    /// Move a list to a 1-based position
    Move { list: String, position: usize },
}

#[derive(Subcommand, Debug)]
pub enum TodoCmd {
    /// Show todos, with the id other commands take
    Ls {
        /// Only this list (name or 1-based position)
        #[arg(long)]
        list: Option<String>,
        /// Hide done todos
        #[arg(long)]
        open: bool,
    },
    /// Add a todo at the end of a list (default: the first list)
    Add {
        text: String,
        #[arg(long)]
        list: Option<String>,
        /// Nest it as the last child of this todo (same list)
        #[arg(long, conflicts_with = "list")]
        under: Option<u64>,
    },
    /// Check todos
    Done {
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Uncheck todos
    Undone {
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Set a todo's priority: 0 (highest) to 7, or "none" to clear it
    Priority {
        id: u64,
        #[arg(value_parser = parse_priority)]
        level: Level,
    },
    /// Change a todo's text
    Edit { id: u64, text: String },
    /// Delete todos and their children
    Rm {
        #[arg(required = true)]
        ids: Vec<u64>,
    },
    /// Move a todo (with its children) next to another, into it, or to another list
    #[command(group(ArgGroup::new("place").required(true).args(["before", "after", "under", "list"])))]
    Move {
        id: u64,
        /// Put it just before this todo, at its level
        #[arg(long)]
        before: Option<u64>,
        /// Put it just after this todo (and its children), at its level
        #[arg(long)]
        after: Option<u64>,
        /// Nest it as the last child of this todo
        #[arg(long)]
        under: Option<u64>,
        /// Move it to the end of another list, at top level
        #[arg(long)]
        list: Option<String>,
    },
    /// Nest a todo under the todo before it
    Indent { id: u64 },
    /// Move a todo out of its parent, to just after the parent
    Outdent { id: u64 },
}

/// A priority argument; a newtype so clap does not read the Option as an optional argument.
#[derive(Clone, Copy, Debug)]
pub struct Level(Option<u8>);

fn parse_priority(s: &str) -> Result<Level, String> {
    if s.eq_ignore_ascii_case("none") {
        return Ok(Level(None));
    }
    let level = s.strip_prefix(['p', 'P']).unwrap_or(s);
    match level.parse::<u8>() {
        Ok(p) if p <= MAX_PRIORITY && level.bytes().all(|b| b.is_ascii_digit()) => {
            Ok(Level(Some(p)))
        }
        _ => Err(format!("priority is 0 to {MAX_PRIORITY} or \"none\"")),
    }
}

#[derive(Subcommand, Debug)]
pub enum SkillCmd {
    /// Copy SKILL.md to ~/.claude/skills/yayata and ~/.agents/skills/yayata
    Install {
        /// Install under DIR/yayata instead of the two default places
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

impl Cli {
    /// Parse the process arguments; `--help` also names the data file in use. With `--json`,
    /// a usage error is printed as `{"error": ...}` on stderr, like every other error.
    #[must_use]
    pub fn from_env(data: Option<&Path>) -> Cli {
        let active = data.map_or_else(|| "none (sample data)".into(), |p| p.display().to_string());
        let command = Cli::command().after_help(format!("{HELP}\n\nactive data file: {active}"));
        let args: Vec<_> = std::env::args_os().collect();
        let parsed = command
            .try_get_matches_from(&args)
            .and_then(|m| Cli::from_arg_matches(&m));
        parsed.unwrap_or_else(|e| {
            if e.use_stderr() && args.iter().any(|a| a == "--json") {
                eprintln!("{}", usage_error(&e));
                std::process::exit(e.exit_code());
            }
            e.exit()
        })
    }
}

/// A clap usage error as the JSON line scripts expect.
fn usage_error(e: &clap::Error) -> serde_json::Value {
    let message = e.render().to_string();
    // everything before the "Usage:" block, on one line
    let head = message.split("\n\n").next().unwrap_or_default();
    let words: Vec<_> = head
        .trim_start_matches("error: ")
        .split_whitespace()
        .collect();
    serde_json::json!({ "error": words.join(" ") })
}

/// Where a command reads and writes.
pub struct Env<'a> {
    pub data: &'a Path,
    pub home: Option<PathBuf>,
    pub json: bool,
}

#[derive(Serialize)]
struct ListView {
    position: usize,
    name: String,
    open: usize,
    done: usize,
    total: usize,
    /// The key the list is kept sorted by, or null.
    sorted_by: Option<&'static str>,
}

#[derive(Serialize)]
struct TodoView {
    id: u64,
    text: String,
    done: bool,
    list: String,
    depth: usize,
    parent: Option<u64>,
    collapsed: bool,
    priority: Option<u8>,
    /// Due date in unix seconds, null when none.
    due: Option<i64>,
}

fn view(list: &List, i: usize) -> TodoView {
    let todo = &list.items[i];
    TodoView {
        id: todo.id,
        text: todo.text.clone(),
        done: todo.done,
        list: list.name.clone(),
        depth: todo.depth,
        parent: list.parent(i).map(|p| list.items[p].id),
        collapsed: todo.collapsed,
        priority: todo.priority,
        due: todo.due,
    }
}

fn todo_views(store: &Store, only: Option<usize>) -> Vec<TodoView> {
    let lists = store.lists.iter().enumerate();
    let lists = lists.filter(|(l, _)| only.is_none_or(|o| o == *l));
    lists
        .flat_map(|(_, list)| (0..list.items.len()).map(|i| view(list, i)))
        .collect()
}

fn view_of(store: &Store, id: u64) -> Result<TodoView> {
    let (l, i) = store.locate(id).ok_or_else(|| missing(id))?;
    Ok(view(&store.lists[l], i))
}

fn missing(id: u64) -> anyhow::Error {
    anyhow!("no todo with id {id}")
}

/// A list by name (exact case first, else any case, which must be unambiguous), else by
/// 1-based position.
fn find_list(store: &Store, key: &str) -> Result<usize> {
    let named = |same: fn(&str, &str) -> bool| -> Vec<usize> {
        let all = store.lists.iter().enumerate();
        all.filter(|(_, l)| same(&l.name, key))
            .map(|(i, _)| i)
            .collect()
    };
    let exact = named(|a, b| a == b);
    let loose = named(str::eq_ignore_ascii_case);
    match (exact.as_slice(), loose.as_slice()) {
        ([i], _) | ([], [i]) => Ok(*i),
        ([], []) => key
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .filter(|&i| i < store.lists.len())
            .ok_or_else(|| anyhow!("no list \"{key}\"")),
        _ => bail!("several lists match \"{key}\"; use its 1-based position"),
    }
}

fn find_todo(store: &Store, id: u64) -> Result<(usize, usize)> {
    store.locate(id).ok_or_else(|| missing(id))
}

/// The line a human sees for one todo: id, indent, box, text.
fn human_todo(t: &TodoView) -> String {
    let mark = if t.done { "x" } else { " " };
    let fold = if t.collapsed { " (folded)" } else { "" };
    let priority = t.priority.map_or(String::new(), |p| format!(" P{p}"));
    format!(
        "{:>4} {}[{mark}] {}{priority}{fold}",
        t.id,
        "  ".repeat(t.depth),
        t.text
    )
}

fn print<T: Serialize>(out: &mut impl Write, env: &Env, value: &T, human: &str) -> Result<()> {
    if env.json {
        serde_json::to_writer_pretty(&mut *out, value)?;
        writeln!(out)?;
    } else if !human.is_empty() {
        writeln!(out, "{human}")?;
    }
    Ok(())
}

#[derive(Serialize)]
struct Lists {
    lists: Vec<ListView>,
}
#[derive(Serialize)]
struct Todos {
    todos: Vec<TodoView>,
}
#[derive(Serialize)]
struct One<'a> {
    todo: &'a TodoView,
}
#[derive(Serialize)]
struct Deleted {
    deleted: Vec<u64>,
}
#[derive(Serialize)]
struct Paths {
    installed: Vec<PathBuf>,
}

/// Run one command.
///
/// # Errors
/// Fails with a message for an unknown list or id, an impossible move, or an unreadable
/// or locked data file.
pub fn run(command: &Command, env: &Env, out: &mut impl Write) -> Result<()> {
    match command {
        Command::List(cmd) => list(cmd, env, out),
        Command::Todo(cmd) => todo(cmd, env, out),
        Command::Skill(SkillCmd::Install { dir }) => install(dir.as_deref(), env, out),
    }
}

fn list(cmd: &ListCmd, env: &Env, out: &mut impl Write) -> Result<()> {
    let summary = |store: &Store| Lists {
        lists: store
            .lists
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let (done, total) = store.counts(i);
                ListView {
                    position: i + 1,
                    name: l.name.clone(),
                    open: total - done,
                    done,
                    total,
                    sorted_by: l.sort.map(SortKey::label),
                }
            })
            .collect(),
    };
    let human = |lists: &Lists| {
        let rows: Vec<String> = lists
            .lists
            .iter()
            .map(|l| {
                format!(
                    "{:>2}  {}  ({} open, {} done)",
                    l.position, l.name, l.open, l.done
                )
            })
            .collect();
        rows.join("\n")
    };
    if matches!(cmd, ListCmd::Ls) {
        let lists = summary(&Store::load_or_empty(env.data)?);
        return print(out, env, &lists, &human(&lists));
    }
    let lists = Store::update(env.data, |store| -> Result<Lists> {
        match cmd {
            ListCmd::Ls => {}
            ListCmd::Add { name } => {
                store.add_list(name).context("a list needs a name")?;
            }
            ListCmd::Rename { list, name } => {
                let i = find_list(store, list)?;
                if name.trim().is_empty() {
                    bail!("a list needs a name");
                }
                store.rename_list(i, name);
            }
            ListCmd::Rm { list } => {
                let i = find_list(store, list)?;
                if !store.delete_list(i) {
                    bail!("cannot delete the last list");
                }
            }
            ListCmd::Move { list, position } => {
                let from = find_list(store, list)?;
                let to = position
                    .checked_sub(1)
                    .filter(|&p| p < store.lists.len())
                    .ok_or_else(|| anyhow!("position must be 1 to {}", store.lists.len()))?;
                store.move_list(from, to);
            }
        }
        Ok(summary(store))
    })?;
    print(out, env, &lists, &human(&lists))
}

fn todo(cmd: &TodoCmd, env: &Env, out: &mut impl Write) -> Result<()> {
    if let TodoCmd::Ls { list, open } = cmd {
        let store = Store::load_or_empty(env.data)?;
        let only = list
            .as_deref()
            .map(|key| find_list(&store, key))
            .transpose()?;
        let mut todos = todo_views(&store, only);
        todos.retain(|t| !(*open && t.done));
        let mut human = vec![];
        let mut last = None;
        for t in &todos {
            if last != Some(&t.list) {
                human.push(format!("# {}", t.list));
                last = Some(&t.list);
            }
            human.push(human_todo(t));
        }
        return print(out, env, &Todos { todos }, &human.join("\n"));
    }
    match Store::update(env.data, |store| change_todos(cmd, store))? {
        Reply::One(todo) => print(out, env, &One { todo: &todo }, &human_todo(&todo)),
        Reply::Many(todos) => {
            let human = todos.iter().map(human_todo).collect::<Vec<_>>().join("\n");
            print(out, env, &Todos { todos }, &human)
        }
        Reply::Deleted { ids, removed } => print(
            out,
            env,
            &Deleted { deleted: ids },
            &format!("deleted {removed}"),
        ),
    }
}

/// What a todo-changing command answers with.
enum Reply {
    One(TodoView),
    Many(Vec<TodoView>),
    /// The ids asked for (without repeats) and how many todos went, children included.
    Deleted {
        ids: Vec<u64>,
        removed: usize,
    },
}

/// Apply a todo-changing command.
fn change_todos(cmd: &TodoCmd, store: &mut Store) -> Result<Reply> {
    let one = |store: &Store, id| view_of(store, id).map(Reply::One);
    match cmd {
        TodoCmd::Ls { .. } => unreachable!("read-only, handled before locking"),
        TodoCmd::Add { text, list, under } => {
            let list = match (list, under) {
                (Some(key), _) => find_list(store, key)?,
                (None, Some(parent)) => find_todo(store, *parent)?.0,
                (None, None) => 0,
            };
            let i = store.add(list, text).context("a todo needs text")?;
            let id = store.lists[list].items[i].id;
            if let Some(parent) = under {
                place(store, id, Place::Under(*parent))?;
            }
            one(store, id)
        }
        TodoCmd::Done { ids } | TodoCmd::Undone { ids } => {
            let done = matches!(cmd, TodoCmd::Done { .. });
            for &id in ids {
                find_todo(store, id)?; // every id must exist before anything changes
            }
            for &id in ids {
                // look up again each time: a kept-sorted list reorders after every change
                let (l, i) = find_todo(store, id)?;
                store.set_done(l, i, done);
            }
            let views = ids.iter().map(|&id| view_of(store, id));
            Ok(Reply::Many(views.collect::<Result<_>>()?))
        }
        TodoCmd::Priority { id, level } => {
            let (l, i) = find_todo(store, *id)?;
            store.set_priority(l, i, level.0);
            one(store, *id)
        }
        TodoCmd::Edit { id, text } => {
            let (l, i) = find_todo(store, *id)?;
            if text.trim().is_empty() {
                bail!("a todo needs text");
            }
            store.edit(l, i, text);
            one(store, *id)
        }
        TodoCmd::Rm { ids } => {
            let mut ids = ids.clone();
            let mut seen = HashSet::new();
            ids.retain(|id| seen.insert(*id)); // `rm 2 2` must not also take the next sibling
            let mut found: Vec<_> = ids
                .iter()
                .map(|&id| find_todo(store, id))
                .collect::<Result<_>>()?;
            let count = |s: &Store| s.lists.iter().map(|l| l.items.len()).sum::<usize>();
            let before = count(store);
            // delete from the back so earlier indexes stay valid; a child of a deleted parent is gone already
            found.sort_unstable();
            for &(l, i) in found.iter().rev() {
                store.delete(l, i);
            }
            let removed = before - count(store);
            Ok(Reply::Deleted { ids, removed })
        }
        TodoCmd::Move {
            id,
            before,
            after,
            under,
            list,
        } => {
            if let Some(key) = list {
                let (from, i) = find_todo(store, *id)?;
                let to = find_list(store, key)?;
                if !store.move_to_list(from, i, to) {
                    bail!("the todo is already in that list");
                }
            } else {
                let target = match (before, after, under) {
                    (Some(t), ..) => Place::Before(*t),
                    (None, Some(t), _) => Place::After(*t),
                    (None, None, Some(t)) => Place::Under(*t),
                    (None, None, None) => bail!("say where: --before, --after, --under or --list"),
                };
                let (l, _) = find_todo(store, *id)?;
                unlocked(store, l)?;
                place(store, *id, target)?;
            }
            one(store, *id)
        }
        TodoCmd::Indent { id } => {
            let (l, i) = find_todo(store, *id)?;
            unlocked(store, l)?;
            if !store.indent(l, i) {
                bail!("nothing above to nest under");
            }
            one(store, *id)
        }
        TodoCmd::Outdent { id } => {
            let (l, i) = find_todo(store, *id)?;
            unlocked(store, l)?;
            store.outdent(l, i).context("already at top level")?;
            one(store, *id)
        }
    }
}

#[derive(Clone, Copy)]
enum Place {
    Before(u64),
    After(u64),
    Under(u64),
}

/// Manual order is refused on a list the app keeps sorted.
fn unlocked(store: &Store, list: usize) -> Result<()> {
    match store.locked(list) {
        Some(key) => bail!(
            "list \"{}\" is kept sorted by {}; unlock it in the app (s) to reorder",
            store.lists[list].name,
            key.label()
        ),
        None => Ok(()),
    }
}

/// Move todo `id` (with its children) next to or into another todo of the same list.
fn place(store: &mut Store, id: u64, place: Place) -> Result<()> {
    let (list, from) = find_todo(store, id)?;
    let target_id = match place {
        Place::Before(t) | Place::After(t) | Place::Under(t) => t,
    };
    let (target_list, target) = find_todo(store, target_id)?;
    if target_list != list {
        bail!("todo {target_id} is in another list (use --list to move between lists)");
    }
    let todos = &store.lists[list];
    let end = todos.subtree_end(from);
    if (from..end).contains(&target) {
        bail!("cannot move a todo into itself");
    }
    let depth = todos.items[target].depth;
    let (at, depth) = match place {
        Place::Before(_) => (target, depth),
        Place::After(_) => (todos.subtree_end(target), depth),
        Place::Under(_) => (todos.subtree_end(target), depth + 1),
    };
    let gap = if at > from { at - (end - from) } else { at };
    store.move_subtree_free(list, from, gap, depth, Undo::New); // None: it is already there
    store.resort(list); // `add --under` on a kept-sorted list
    Ok(())
}

fn install(dir: Option<&Path>, env: &Env, out: &mut impl Write) -> Result<()> {
    let roots = match (dir, &env.home) {
        (Some(dir), _) => vec![dir.to_path_buf()],
        (None, Some(home)) => vec![home.join(".claude/skills"), home.join(".agents/skills")],
        (None, None) => bail!("cannot find your home directory; pass --dir"),
    };
    let (mut installed, mut human) = (vec![], vec![]);
    for root in roots {
        let folder = root.join("yayata");
        fs::create_dir_all(&folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
        let file = folder.join("SKILL.md");
        let what = match fs::read_to_string(&file) {
            Ok(old) if old == SKILL => "unchanged",
            Ok(_) => "replaced (it differed)",
            Err(_) => "installed",
        };
        fs::write(&file, SKILL).with_context(|| format!("cannot write {}", file.display()))?;
        human.push(format!("{what} {}", file.display()));
        installed.push(file);
    }
    let human = human.join("\n");
    print(out, env, &Paths { installed }, &human)
}
