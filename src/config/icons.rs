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
}

impl Icons {
    fn from_set(set: [&str; 9]) -> Icons {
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
        }
    }

    #[must_use]
    pub fn nerd() -> Icons {
        Icons::from_set([
            "\u{f046}", "\u{f096}", "\u{f067}", "\u{f00d}", "\u{f040}", "\u{f142}", "\u{f0ca}",
            "\u{e0b0}", "\u{e0b2}",
        ])
    }

    #[must_use]
    pub fn unicode() -> Icons {
        Icons::from_set(["☑", "☐", "+", "×", "✎", "⋮⋮", "≡", "▌", "▐"])
    }

    #[must_use]
    pub fn ascii() -> Icons {
        Icons::from_set(["[x]", "[ ]", "+", "x", "e", "::", "#", "|", "|"])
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
