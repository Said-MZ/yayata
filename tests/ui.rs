//! Drives the real App + renderer headlessly (ratatui TestBackend) with synthetic input.
use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
};
use yayata::{
    app::{App, Button, Target},
    config::Config,
    model::{List, Store, Todo},
    ui,
};

const CONFIG_EXAMPLE: &str = include_str!("../config.example.toml");

struct H {
    app: App,
    term: Terminal<TestBackend>,
}

fn todo(s: &str) -> Todo {
    Todo {
        text: s.into(),
        done: false,
    }
}

fn harness(items: &[&str]) -> H {
    let store = Store::new(vec![
        List {
            name: "Inbox".into(),
            items: items.iter().map(|s| todo(s)).collect(),
        },
        List {
            name: "Work".into(),
            items: vec![],
        },
    ]);
    let mut h = H {
        app: App::new(store, Config::default_config(), None),
        term: Terminal::new(TestBackend::new(90, 20)).unwrap(),
    };
    h.draw();
    h
}

impl H {
    fn draw(&mut self) {
        self.term.draw(|f| ui::draw(f, &mut self.app)).unwrap();
    }
    fn at(&self, t: Target) -> (u16, u16) {
        let (r, _) = self
            .app
            .hits
            .iter()
            .find(|(_, x)| *x == t)
            .unwrap_or_else(|| panic!("no hit for {t:?}"));
        (r.x + r.width / 2, r.y)
    }
    fn mouse(&mut self, kind: MouseEventKind, (column, row): (u16, u16)) {
        self.app.on_mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
        self.draw();
    }
    fn click(&mut self, t: Target) {
        let p = self.at(t);
        self.mouse(MouseEventKind::Down(MouseButton::Left), p);
        self.mouse(MouseEventKind::Up(MouseButton::Left), p);
    }
    fn key(&mut self, c: KeyCode) {
        self.app.on_key(KeyEvent::new(c, KeyModifiers::NONE));
        self.draw();
    }
    fn type_str(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c)));
    }
    fn texts(&self) -> Vec<String> {
        self.app.store.lists[self.app.list]
            .items
            .iter()
            .map(|t| t.text.clone())
            .collect()
    }
    fn screen(&self) -> String {
        let b = self.term.backend().buffer();
        (0..b.area.height)
            .map(|y| {
                (0..b.area.width)
                    .map(|x| b[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[test]
fn click_checkbox_toggles_and_undo_button_reverts() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::Check(1));
    assert!(h.app.store.lists[0].items[1].done);
    h.click(Target::Btn(Button::Undo));
    assert!(!h.app.store.lists[0].items[1].done);
    h.click(Target::Btn(Button::Redo));
    assert!(h.app.store.lists[0].items[1].done);
}

#[test]
fn click_delete_then_undo() {
    let mut h = harness(&["a", "b", "c"]);
    h.click(Target::Del(1));
    assert_eq!(h.texts(), ["a", "c"]);
    assert!(h.screen().contains("deleted \"b\""));
    h.key(KeyCode::Char('u'));
    assert_eq!(h.texts(), ["a", "b", "c"]);
}

#[test]
fn click_add_row_types_and_enter_keeps_adding() {
    let mut h = harness(&["a"]);
    h.click(Target::AddRow);
    h.type_str("milk");
    h.key(KeyCode::Enter);
    h.type_str("eggs");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Esc);
    assert_eq!(h.texts(), ["a", "milk", "eggs"]);
    assert!(h.app.edit.is_none());
}

#[test]
fn double_click_edits_inline_and_click_elsewhere_commits() {
    let mut h = harness(&["alpha", "beta"]);
    h.click(Target::Text(0));
    h.click(Target::Text(0));
    assert!(h.app.edit.is_some());
    h.key(KeyCode::Char('!'));
    h.click(Target::Check(1)); // blur commits, and the click still toggles
    assert_eq!(h.texts(), ["alpha!", "beta"]);
    assert!(h.app.store.lists[0].items[1].done);
}

#[test]
fn edit_button_and_escape_cancels() {
    let mut h = harness(&["alpha"]);
    h.click(Target::EditBtn(0));
    h.type_str("zzz");
    h.key(KeyCode::Esc);
    assert_eq!(h.texts(), ["alpha"]);
}

#[test]
fn drag_handle_reorders_as_one_undo_step() {
    let mut h = harness(&["a", "b", "c", "d"]);
    let from = h.at(Target::Handle(0));
    let to = h.at(Target::Handle(2));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        (from.0, from.1 + 1),
    );
    h.mouse(MouseEventKind::Drag(MouseButton::Left), to);
    h.mouse(MouseEventKind::Up(MouseButton::Left), to);
    assert_eq!(h.texts(), ["b", "c", "a", "d"]);
    assert_eq!(h.app.sel, 2);
    h.key(KeyCode::Char('u'));
    assert_eq!(h.texts(), ["a", "b", "c", "d"]);
}

#[test]
fn tabs_click_new_list_and_right_click_delete() {
    let mut h = harness(&["a"]);
    h.click(Target::Tab(1));
    assert_eq!(h.app.list, 1);
    h.click(Target::NewTab);
    h.type_str("Home");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.store.lists.len(), 3);
    assert_eq!(h.app.list, 2);
    let p = h.at(Target::Tab(2));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert_eq!(h.app.store.lists.len(), 2);
    assert!(h.app.list < 2);
}

#[test]
fn wheel_scrolls_long_list() {
    let items: Vec<String> = (0..40).map(|i| format!("item {i}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    let p = h.at(Target::Text(0));
    h.mouse(MouseEventKind::ScrollDown, p);
    assert_eq!(h.app.offset, 3);
    for _ in 0..30 {
        h.mouse(MouseEventKind::ScrollDown, p);
    }
    assert_eq!(
        h.app.offset,
        41 - h.app.rows.height as usize,
        "stops with the add row last"
    );
    h.mouse(MouseEventKind::ScrollUp, p);
    assert_eq!(h.app.offset, 38 - h.app.rows.height as usize);
}

#[test]
fn vim_keys_work_without_mouse() {
    let mut h = harness(&["a", "b", "c"]);
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Char(' '));
    assert!(h.app.store.lists[0].items[1].done);
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT));
    assert_eq!(h.texts(), ["b", "a", "c"]);
    h.key(KeyCode::Char('d'));
    assert_eq!(h.texts(), ["a", "c"]);
    h.key(KeyCode::Tab);
    assert_eq!(h.app.list, 1);
    h.key(KeyCode::Char('t'));
    assert_eq!(h.app.cfg.theme_name, "catppuccin");
    h.key(KeyCode::Char('?'));
    assert!(h.screen().contains("Keys & mouse"));
    h.key(KeyCode::Char('x'));
    h.key(KeyCode::Char('q'));
    assert!(h.app.quit);
}

#[test]
fn hover_highlights_and_status_line_renders() {
    let mut h = harness(&["a"]);
    let p = h.at(Target::Del(0));
    h.mouse(MouseEventKind::Moved, p);
    assert_eq!(h.app.hover, Some(Target::Del(0)));
    let s = h.screen();
    assert!(s.contains("NORMAL") && s.contains("0/1"), "{s}");
}

#[test]
fn tiny_terminal_does_not_panic() {
    let mut h = harness(&["a"]);
    for (w, hh) in [(10, 5), (1, 1), (30, 3)] {
        h.term = Terminal::new(TestBackend::new(w, hh)).unwrap();
        h.draw();
    }
}

#[test]
fn example_config_parses_clean() {
    let c = Config::from_toml(CONFIG_EXAMPLE).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
}
