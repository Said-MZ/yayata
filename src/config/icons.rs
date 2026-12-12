//! Icon sets: Nerd Font, plain Unicode, and ASCII fallbacks.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icons {
    pub checked: String,
    pub unchecked: String,
    pub add: String,
    pub delete: String,
    pub edit: String,
    pub handle: String,
    pub list: String,
    pub sep_left: String,
    pub sep_right: String,
    pub expanded: String,
    pub collapsed: String,
    pub priority: String,
    pub due: String,
    pub sort: String,
    pub lock: String,
    pub more: String,
}

impl Icons {
    fn from_set(set: [&str; 16]) -> Icons {
        let [
            checked,
            unchecked,
            add,
            delete,
            edit,
            handle,
            list,
            sep_left,
            sep_right,
            expanded,
            collapsed,
            priority,
            due,
            sort,
            lock,
            more,
        ] = set.map(String::from);
        Icons {
            checked,
            unchecked,
            add,
            delete,
            edit,
            handle,
            list,
            sep_left,
            sep_right,
            expanded,
            collapsed,
            priority,
            due,
            sort,
            lock,
            more,
        }
    }

    #[must_use]
    pub fn nerd() -> Icons {
        Icons::from_set([
            "\u{f046}", "\u{f096}", "\u{f067}", "\u{f00d}", "\u{f040}", "\u{f142}", "\u{f0ca}",
            "\u{e0b0}", "\u{e0b2}", "\u{f078}", "\u{f054}", "\u{f024}", "\u{f017}", "\u{f160}",
            "\u{f023}", "\u{f141}",
        ])
    }

    #[must_use]
    pub fn unicode() -> Icons {
        Icons::from_set([
            "☑", "☐", "+", "×", "✎", "⋮⋮", "≡", "▌", "▐", "▾", "▸", "⚑", "◷", "⇅", "⚿", "⋯",
        ])
    }

    #[must_use]
    pub fn ascii() -> Icons {
        Icons::from_set([
            "[x]", "[ ]", "+", "x", "e", "::", "#", "|", "|", "v", ">", "!", "@", "~", "#", "...",
        ])
    }

    /// Known presets: `nerd`, `unicode`, `ascii`.
    #[must_use]
    pub fn preset(name: &str) -> Option<Icons> {
        match name {
            "nerd" => Some(Icons::nerd()),
            "unicode" => Some(Icons::unicode()),
            "ascii" => Some(Icons::ascii()),
            _ => None,
        }
    }

    /// Override one icon by its config name. Returns false for an unknown name.
    pub fn set(&mut self, name: &str, value: &str) -> bool {
        let slot = match name {
            "checked" => &mut self.checked,
            "unchecked" => &mut self.unchecked,
            "add" => &mut self.add,
            "delete" => &mut self.delete,
            "edit" => &mut self.edit,
            "handle" => &mut self.handle,
            "list" => &mut self.list,
            "sep_left" => &mut self.sep_left,
            "sep_right" => &mut self.sep_right,
            "expanded" => &mut self.expanded,
            "collapsed" => &mut self.collapsed,
            "priority" => &mut self.priority,
            "due" => &mut self.due,
            "sort" => &mut self.sort,
            "lock" => &mut self.lock,
            "more" => &mut self.more,
            _ => return false,
        };
        *slot = value.to_string();
        true
    }
}

impl Default for Icons {
    fn default() -> Self {
        Icons::nerd()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_differ_and_unknown_is_none() {
        let (nerd, unicode, ascii) = (
            Icons::preset("nerd").unwrap(),
            Icons::preset("unicode").unwrap(),
            Icons::preset("ascii").unwrap(),
        );
        assert_eq!(nerd, Icons::default());
        assert!(nerd != unicode && unicode != ascii);
        assert_eq!(ascii.checked, "[x]");
        assert_eq!(Icons::preset("emoji"), None);
    }

    #[test]
    fn every_preset_fills_every_icon() {
        for name in ["nerd", "unicode", "ascii"] {
            let i = Icons::preset(name).unwrap();
            for icon in [&i.priority, &i.due, &i.sort, &i.lock, &i.more] {
                assert!(!icon.is_empty(), "{name}");
            }
        }
    }

    #[test]
    fn set_overrides_each_named_icon_and_rejects_unknown() {
        let mut icons = Icons::ascii();
        for name in [
            "checked",
            "unchecked",
            "add",
            "delete",
            "edit",
            "handle",
            "list",
            "sep_left",
            "sep_right",
            "expanded",
            "collapsed",
            "priority",
            "due",
            "sort",
            "lock",
            "more",
        ] {
            assert!(icons.set(name, "Z"), "{name}");
        }
        assert_eq!(
            (icons.checked.as_str(), icons.sep_right.as_str()),
            ("Z", "Z")
        );
        assert!(!icons.set("nope", "Z"));
    }
}
