//! Single-line text buffer for inline editing (pure, no UI or store access).
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    NewTodo,
    Todo(usize),
    NewList,
    RenameList(usize),
    /// The due-date prompt of a todo.
    Due(usize),
}

/// The visible slice of a buffer, scrolled so the cursor stays in view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub text: String,
    /// cursor column inside the window
    pub col: u16,
    /// index of the first visible char
    pub start: usize,
}

#[derive(Clone, Debug)]
pub struct Edit {
    pub kind: EditKind,
    buf: String,
    /// cursor as a char index
    cur: usize,
}

impl Edit {
    #[must_use]
    pub fn new(kind: EditKind, text: &str) -> Edit {
        Edit {
            kind,
            buf: text.to_string(),
            cur: text.chars().count(),
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.buf
    }

    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cur
    }

    fn len(&self) -> usize {
        self.buf.chars().count()
    }

    fn byte_at(&self, char_index: usize) -> usize {
        self.buf
            .char_indices()
            .nth(char_index)
            .map_or(self.buf.len(), |(b, _)| b)
    }

    pub fn set_cursor(&mut self, cur: usize) {
        self.cur = cur.min(self.len());
    }

    pub fn insert(&mut self, c: char) {
        self.buf.insert(self.byte_at(self.cur), c);
        self.cur += 1;
    }

    pub fn insert_str(&mut self, text: &str) {
        text.chars().for_each(|c| self.insert(c));
    }

    fn backspace(&mut self) {
        if self.cur > 0 {
            self.cur -= 1;
            self.buf.remove(self.byte_at(self.cur));
        }
    }

    fn delete(&mut self) {
        if self.cur < self.len() {
            self.buf.remove(self.byte_at(self.cur));
        }
    }

    /// Apply an editing key (not Enter/Esc, which the app handles). Returns false if ignored.
    pub fn apply(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('u') if ctrl => {
                self.buf.clear();
                self.cur = 0;
            }
            KeyCode::Char(c) if !ctrl => self.insert(c),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),
            KeyCode::Left => self.cur = self.cur.saturating_sub(1),
            KeyCode::Right => self.set_cursor(self.cur + 1),
            KeyCode::Home => self.cur = 0,
            KeyCode::End => self.cur = self.len(),
            _ => return false,
        }
        true
    }

    /// Visible part for a box `width` columns wide, scrolled so the cursor stays in view.
    /// Widths are terminal columns, so CJK and emoji never spill out of the box.
    #[must_use]
    pub fn window(&self, width: usize) -> Window {
        let chars: Vec<char> = self.buf.chars().collect();
        let cols = |range: &[char]| range.iter().map(|c| c.width().unwrap_or(0)).sum::<usize>();
        let mut start = 0;
        while start < self.cur && cols(&chars[start..self.cur]) + 1 > width {
            start += 1;
        }
        let mut used = 0;
        let text: String = chars[start..]
            .iter()
            .take_while(|c| {
                used += c.width().unwrap_or(0);
                used <= width
            })
            .collect();
        Window {
            text,
            col: u16::try_from(cols(&chars[start..self.cur])).unwrap_or(u16::MAX),
            start,
        }
    }

    /// Put the cursor at the char under screen column `col` of a window starting at char `first`.
    pub fn set_cursor_at_column(&mut self, first: usize, col: usize) {
        let mut used = 0;
        let mut cur = first;
        for c in self.buf.chars().skip(first) {
            used += c.width().unwrap_or(0);
            if used > col {
                break;
            }
            cur += 1;
        }
        self.set_cursor(cur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn typing_and_deleting_respect_the_cursor() {
        let mut e = Edit::new(EditKind::NewTodo, "ac");
        e.apply(key(KeyCode::Left));
        e.apply(key(KeyCode::Char('b')));
        assert_eq!((e.text(), e.cursor()), ("abc", 2));
        e.apply(key(KeyCode::Backspace));
        e.apply(key(KeyCode::Delete));
        assert_eq!((e.text(), e.cursor()), ("a", 1));
        e.apply(key(KeyCode::Backspace));
        e.apply(key(KeyCode::Backspace));
        assert_eq!((e.text(), e.cursor()), ("", 0));
    }

    #[test]
    fn multibyte_text_edits_on_char_boundaries() {
        let mut e = Edit::new(EditKind::NewTodo, "héé");
        e.apply(key(KeyCode::Left));
        e.apply(key(KeyCode::Backspace));
        assert_eq!(e.text(), "hé");
        e.set_cursor(99);
        assert_eq!(e.cursor(), 2);
    }

    #[test]
    fn ctrl_u_clears_and_other_ctrl_keys_are_ignored() {
        let mut e = Edit::new(EditKind::NewTodo, "abc");
        assert!(!e.apply(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL)));
        assert!(e.apply(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)));
        assert_eq!(e.text(), "");
    }

    #[test]
    fn window_keeps_cursor_visible() {
        let e = Edit::new(EditKind::NewTodo, "abcdefghij");
        let w = e.window(4);
        assert_eq!((w.text.as_str(), w.col, w.start), ("hij", 3, 7));
        let mut e = e;
        e.apply(key(KeyCode::Home));
        assert_eq!(
            e.window(4),
            Window {
                text: "abcd".into(),
                col: 0,
                start: 0
            }
        );
    }

    #[test]
    fn right_end_and_cursor_from_column() {
        let mut e = Edit::new(EditKind::NewTodo, "ab界c");
        e.apply(key(KeyCode::Home));
        e.apply(key(KeyCode::Right));
        assert_eq!(e.cursor(), 1);
        e.apply(key(KeyCode::End));
        assert_eq!(e.cursor(), 4);
        assert!(!e.apply(key(KeyCode::F(5))));
        // columns: a=0 b=1 界=2..3 c=4
        e.set_cursor_at_column(0, 3);
        assert_eq!(e.cursor(), 2, "inside a wide char stays before it");
        e.set_cursor_at_column(0, 4);
        assert_eq!(e.cursor(), 3);
        e.set_cursor_at_column(0, 99);
        assert_eq!(e.cursor(), 4);
    }

    #[test]
    fn window_never_exceeds_width_with_wide_chars() {
        let e = Edit::new(EditKind::NewTodo, "界界界界界");
        let w = e.window(6);
        assert!(
            unicode_width::UnicodeWidthStr::width(w.text.as_str()) <= 6,
            "{w:?}"
        );
        assert!(usize::from(w.col) < 6, "cursor column {} fits", w.col);
    }
}
