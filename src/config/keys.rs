//! Actions and the key bindings that trigger them.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Quit,
    Down,
    Up,
    Top,
    Bottom,
    Toggle,
    Add,
    Edit,
    Delete,
    Undo,
    Redo,
    MoveUp,
    MoveDown,
    MoveListLeft,
    MoveListRight,
    Indent,
    Outdent,
    Fold,
    Priority,
    ClearPriority,
    Sort,
    NextList,
    PrevList,
    NewList,
    RenameList,
    DeleteList,
    DueDate,
    DueView,
    Theme,
    Help,
}

impl Action {
    pub const ALL: [Action; 30] = [
        Action::Quit,
        Action::Down,
        Action::Up,
        Action::Top,
        Action::Bottom,
        Action::Toggle,
        Action::Add,
        Action::Edit,
        Action::Delete,
        Action::Undo,
        Action::Redo,
        Action::MoveUp,
        Action::MoveDown,
        Action::MoveListLeft,
        Action::MoveListRight,
        Action::Indent,
        Action::Outdent,
        Action::Fold,
        Action::Priority,
        Action::ClearPriority,
        Action::Sort,
        Action::NextList,
        Action::PrevList,
        Action::NewList,
        Action::RenameList,
        Action::DeleteList,
        Action::DueDate,
        Action::DueView,
        Action::Theme,
        Action::Help,
    ];

    /// Name used in the `[keys]` config table.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Action::Quit => "quit",
            Action::Down => "down",
            Action::Up => "up",
            Action::Top => "top",
            Action::Bottom => "bottom",
            Action::Toggle => "toggle",
            Action::Add => "add",
            Action::Edit => "edit",
            Action::Delete => "delete",
            Action::Undo => "undo",
            Action::Redo => "redo",
            Action::MoveUp => "move_up",
            Action::MoveDown => "move_down",
            Action::MoveListLeft => "move_list_left",
            Action::MoveListRight => "move_list_right",
            Action::Indent => "indent",
            Action::Outdent => "outdent",
            Action::Fold => "fold",
            Action::Priority => "priority",
            Action::ClearPriority => "clear_priority",
            Action::Sort => "sort",
            Action::NextList => "next_list",
            Action::PrevList => "prev_list",
            Action::NewList => "new_list",
            Action::RenameList => "rename_list",
            Action::DeleteList => "delete_list",
            Action::DueDate => "due_date",
            Action::DueView => "due_view",
            Action::Theme => "theme",
            Action::Help => "help",
        }
    }

    #[must_use]
    pub fn description(self) -> &'static str {
        match self {
            Action::Quit => "quit",
            Action::Down => "move down",
            Action::Up => "move up",
            Action::Top => "first todo",
            Action::Bottom => "last todo",
            Action::Toggle => "check / uncheck",
            Action::Add => "add todo",
            Action::Edit => "edit todo",
            Action::Delete => "delete todo",
            Action::Undo => "undo",
            Action::Redo => "redo",
            Action::MoveUp => "move todo up",
            Action::MoveDown => "move todo down",
            Action::MoveListLeft => "move list left",
            Action::MoveListRight => "move list right",
            Action::Indent => "nest under previous",
            Action::Outdent => "move out of parent",
            Action::Fold => "fold / unfold",
            Action::Priority => "set priority (then 0-7)",
            Action::ClearPriority => "clear priority",
            Action::Sort => "sort / keep sorted",
            Action::NextList => "next list",
            Action::PrevList => "previous list",
            Action::NewList => "new list",
            Action::RenameList => "rename list",
            Action::DeleteList => "delete list",
            Action::DueDate => "set due date",
            Action::DueView => "due: countdown / date",
            Action::Theme => "cycle theme",
            Action::Help => "toggle help",
        }
    }

    fn default_keys(self) -> &'static [&'static str] {
        match self {
            Action::Quit => &["q", "ctrl+c"],
            Action::Down => &["j", "down"],
            Action::Up => &["k", "up"],
            Action::Top => &["g", "home"],
            Action::Bottom => &["G", "end"],
            Action::Toggle => &["space", "x"],
            Action::Add => &["a", "o"],
            Action::Edit => &["e", "enter"],
            Action::Delete => &["d", "delete"],
            Action::Undo => &["u"],
            Action::Redo => &["ctrl+r"],
            Action::MoveUp => &["K", "alt+up"],
            Action::MoveDown => &["J", "alt+down"],
            Action::MoveListLeft => &["H", "alt+left"],
            Action::MoveListRight => &["L", "alt+right"],
            Action::Indent => &[">"],
            Action::Outdent => &["<"],
            Action::Fold => &["z"],
            Action::Priority => &["p"],
            Action::ClearPriority => &["P"],
            Action::Sort => &["s"],
            Action::NextList => &["tab", "l", "right"],
            Action::PrevList => &["backtab", "h", "left"],
            Action::NewList => &["n"],
            Action::RenameList => &["r"],
            Action::DeleteList => &["D"],
            Action::DueDate => &["w"], // "d" and "D" are taken by delete and delete list
            Action::DueView => &["T"],
            Action::Theme => &["t"],
            Action::Help => &["?"],
        }
    }

    fn from_name(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == name)
    }
}

/// A parsed key plus the text the user wrote (shown in the help screen).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub text: String,
    code: KeyCode,
    mods: KeyModifiers,
}

impl Binding {
    fn parse(text: &str) -> Option<Binding> {
        let (code, mods) = parse_key(text)?;
        Some(Binding {
            text: text.to_string(),
            code,
            mods,
        })
    }
}

#[derive(Clone, Debug)]
pub struct KeyMap {
    bindings: HashMap<Action, Vec<Binding>>,
}

impl KeyMap {
    /// Defaults, with each action listed in `overrides` replacing its default keys.
    /// Problems are appended to `warnings`; the affected defaults stay.
    pub fn new(overrides: &HashMap<String, Vec<String>>, warnings: &mut Vec<String>) -> KeyMap {
        for name in overrides.keys().filter(|n| Action::from_name(n).is_none()) {
            warnings.push(format!("unknown action '{name}' in [keys]"));
        }
        let bindings = Action::ALL
            .into_iter()
            .map(|action| {
                let sources: Vec<&str> = match overrides.get(action.name()) {
                    Some(list) => list.iter().map(String::as_str).collect(),
                    None => action.default_keys().to_vec(),
                };
                let parsed: Vec<Binding> = sources
                    .iter()
                    .filter_map(|text| {
                        let binding = Binding::parse(text);
                        if binding.is_none() {
                            warnings.push(format!("keys.{}: cannot parse '{text}'", action.name()));
                        }
                        binding
                    })
                    .collect();
                // An override whose keys are all invalid must not leave the action unreachable.
                // An explicitly empty list still unbinds on purpose.
                let parsed = if parsed.is_empty() && !sources.is_empty() {
                    warnings.push(format!(
                        "keys.{}: no valid key, using defaults",
                        action.name()
                    ));
                    action
                        .default_keys()
                        .iter()
                        .filter_map(|t| Binding::parse(t))
                        .collect()
                } else {
                    parsed
                };
                (action, parsed)
            })
            .collect();
        KeyMap::explicit_keys_win(bindings, overrides)
    }

    /// A key the user binds in `[keys]` must not also fire another action's default.
    fn explicit_keys_win(
        mut bindings: HashMap<Action, Vec<Binding>>,
        overrides: &HashMap<String, Vec<String>>,
    ) -> KeyMap {
        let is_override = |a: &Action| overrides.contains_key(a.name());
        let taken: Vec<(KeyCode, KeyModifiers)> = bindings
            .iter()
            .filter(|(a, _)| is_override(a))
            .flat_map(|(_, list)| list.iter().map(|b| (b.code, b.mods)))
            .collect();
        for list in bindings
            .iter_mut()
            .filter(|(a, _)| !is_override(a))
            .map(|(_, list)| list)
        {
            list.retain(|b| !taken.contains(&(b.code, b.mods)));
        }
        KeyMap { bindings }
    }

    #[must_use]
    pub fn bindings(&self, action: Action) -> &[Binding] {
        self.bindings.get(&action).map_or(&[], Vec::as_slice)
    }

    /// Which action (if any) does this key press trigger?
    #[must_use]
    pub fn action_for(&self, ev: &KeyEvent) -> Option<Action> {
        // Terminals send `G` as Char('G')+SHIFT and BackTab with SHIFT: ignore SHIFT there.
        let mods = match ev.code {
            KeyCode::Char(_) | KeyCode::BackTab => ev.modifiers - KeyModifiers::SHIFT,
            _ => ev.modifiers,
        };
        Action::ALL.into_iter().find(|a| {
            self.bindings(*a)
                .iter()
                .any(|b| b.code == ev.code && b.mods == mods)
        })
    }
}

/// Parse "ctrl+r", "G", "space", "alt+up" ...
#[must_use]
pub fn parse_key(text: &str) -> Option<(KeyCode, KeyModifiers)> {
    let mut mods = KeyModifiers::NONE;
    // "+" itself is a key: "+" and "ctrl++" split before the last char, not on it.
    let (prefix, last) = match text.strip_suffix('+') {
        Some(rest) if rest.is_empty() || rest.ends_with('+') => (rest.trim_end_matches('+'), "+"),
        _ => text.rsplit_once('+').unwrap_or(("", text)),
    };
    for part in prefix.split('+').filter(|p| !p.is_empty()) {
        mods |= match part.to_lowercase().as_str() {
            "ctrl" | "c" => KeyModifiers::CONTROL,
            "alt" | "a" => KeyModifiers::ALT,
            "shift" | "s" => KeyModifiers::SHIFT,
            _ => return None,
        };
    }
    let code = match last.to_lowercase().as_str() {
        "space" => KeyCode::Char(' '),
        "enter" | "return" => KeyCode::Enter,
        "esc" | "escape" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        _ => {
            let mut chars = last.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                return None;
            };
            // shift+j means J
            if mods.contains(KeyModifiers::SHIFT) {
                mods.remove(KeyModifiers::SHIFT);
                KeyCode::Char(ch.to_ascii_uppercase())
            } else {
                KeyCode::Char(ch)
            }
        }
    };
    Some((code, mods))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    fn map(overrides: &[(&str, &[&str])]) -> (KeyMap, Vec<String>) {
        let o = overrides
            .iter()
            .map(|(k, v)| {
                (
                    (*k).to_string(),
                    v.iter().map(|s| (*s).to_string()).collect(),
                )
            })
            .collect();
        let mut warnings = vec![];
        (KeyMap::new(&o, &mut warnings), warnings)
    }

    #[test]
    fn parses_keys() {
        assert_eq!(
            parse_key("ctrl+r"),
            Some((KeyCode::Char('r'), KeyModifiers::CONTROL))
        );
        assert_eq!(
            parse_key("shift+j"),
            Some((KeyCode::Char('J'), KeyModifiers::NONE))
        );
        assert_eq!(
            parse_key("G"),
            Some((KeyCode::Char('G'), KeyModifiers::NONE))
        );
        assert_eq!(
            parse_key("space"),
            Some((KeyCode::Char(' '), KeyModifiers::NONE))
        );
        assert_eq!(parse_key("alt+up"), Some((KeyCode::Up, KeyModifiers::ALT)));
        assert_eq!(
            parse_key("?"),
            Some((KeyCode::Char('?'), KeyModifiers::NONE))
        );
        assert_eq!(parse_key("bogus+x"), None);
        assert_eq!(parse_key("nokey"), None);
    }

    #[test]
    fn user_keys_replace_defaults() {
        let (keys, warnings) = map(&[("quit", &["Q"]), ("down", &["n", "bad+"]), ("nope", &["x"])]);
        assert_eq!(
            keys.action_for(&press(KeyCode::Char('Q'), KeyModifiers::SHIFT)),
            Some(Action::Quit)
        );
        assert_eq!(
            keys.action_for(&press(KeyCode::Char('q'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            keys.action_for(&press(KeyCode::Char('n'), KeyModifiers::NONE)),
            Some(Action::Down)
        );
        assert_eq!(
            keys.action_for(&press(KeyCode::Char('k'), KeyModifiers::NONE)),
            Some(Action::Up)
        );
        assert_eq!(warnings.len(), 2);
    }

    #[test]
    fn explicit_key_beats_another_actions_default() {
        let (keys, warnings) = map(&[("new_list", &["right"]), ("down", &["q"])]);
        assert!(warnings.is_empty(), "{warnings:?}");
        let right = press(KeyCode::Right, KeyModifiers::NONE);
        assert_eq!(keys.action_for(&right), Some(Action::NewList));
        let q = press(KeyCode::Char('q'), KeyModifiers::NONE);
        assert_eq!(keys.action_for(&q), Some(Action::Down));
        // the other defaults of the displaced actions stay
        let l = press(KeyCode::Char('l'), KeyModifiers::NONE);
        assert_eq!(keys.action_for(&l), Some(Action::NextList));
        let ctrl_c = press(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(keys.action_for(&ctrl_c), Some(Action::Quit));
        assert!(
            !keys
                .bindings(Action::NextList)
                .iter()
                .any(|b| b.text == "right")
        );
    }

    #[test]
    fn shifted_and_ctrl_keys_match() {
        let (keys, warnings) = map(&[]);
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            keys.action_for(&press(KeyCode::Char('G'), KeyModifiers::SHIFT)),
            Some(Action::Bottom)
        );
        assert_eq!(
            keys.action_for(&press(KeyCode::Char('r'), KeyModifiers::CONTROL)),
            Some(Action::Redo)
        );
        assert_eq!(
            keys.action_for(&press(KeyCode::BackTab, KeyModifiers::SHIFT)),
            Some(Action::PrevList)
        );
    }

    #[test]
    fn every_default_key_parses_and_names_are_unique() {
        let (keys, warnings) = map(&[]);
        assert!(warnings.is_empty(), "{warnings:?}");
        for action in Action::ALL {
            assert!(!keys.bindings(action).is_empty(), "{action:?}");
            assert_eq!(Action::from_name(action.name()), Some(action));
        }
    }

    #[test]
    fn every_named_key_parses() {
        for (name, code) in [
            ("esc", KeyCode::Esc),
            ("escape", KeyCode::Esc),
            ("enter", KeyCode::Enter),
            ("return", KeyCode::Enter),
            ("tab", KeyCode::Tab),
            ("backspace", KeyCode::Backspace),
            ("del", KeyCode::Delete),
            ("up", KeyCode::Up),
            ("down", KeyCode::Down),
            ("left", KeyCode::Left),
            ("right", KeyCode::Right),
            ("home", KeyCode::Home),
            ("end", KeyCode::End),
            ("pageup", KeyCode::PageUp),
            ("pagedown", KeyCode::PageDown),
        ] {
            assert_eq!(parse_key(name), Some((code, KeyModifiers::NONE)), "{name}");
        }
        assert_eq!(
            parse_key("s+a"),
            Some((KeyCode::Char('A'), KeyModifiers::NONE))
        );
        assert_eq!(
            parse_key("c+a"),
            Some((KeyCode::Char('a'), KeyModifiers::CONTROL))
        );
        assert_eq!(
            parse_key("+"),
            Some((KeyCode::Char('+'), KeyModifiers::NONE))
        );
    }

    #[test]
    fn unknown_action_and_unparsable_key_warn() {
        let (_, warnings) = map(&[("zzz", &["x"]), ("quit", &["q", "wat+"])]);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }
}
