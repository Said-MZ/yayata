//! Drives the real App + renderer headlessly (ratatui `TestBackend`) with synthetic input.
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
        app: App::new(store, Config::default(), None),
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
    assert_eq!(h.app.view.offset, 3);
    for _ in 0..30 {
        h.mouse(MouseEventKind::ScrollDown, p);
    }
    assert_eq!(
        h.app.view.offset,
        41 - h.app.view.rows.height as usize,
        "stops with the add row last"
    );
    h.mouse(MouseEventKind::ScrollUp, p);
    assert_eq!(h.app.view.offset, 38 - h.app.view.rows.height as usize);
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

// ---- review round 1 regressions ----

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("yayata-ui-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn harness_saving(items: &[&str], path: std::path::PathBuf) -> H {
    let store = Store::new(vec![
        List {
            name: "Inbox".into(),
            items: items.iter().map(|s| todo(s)).collect(),
        },
        List {
            name: "Work".into(),
            items: vec![todo("w0"), todo("w1")],
        },
    ]);
    let mut h = H {
        app: App::new(store, Config::default(), Some(path)),
        term: Terminal::new(TestBackend::new(90, 20)).unwrap(),
    };
    h.draw();
    h
}

fn saved(path: &std::path::Path) -> Store {
    Store::load(path).unwrap()
}

#[test]
fn wheel_over_tab_during_edit_commits_to_original_list() {
    let mut h = harness_saving(&["a", "b", "c"], tmp("wheel").join("t.json"));
    h.click(Target::EditBtn(1));
    h.type_str("X");
    let p = h.at(Target::Tab(1));
    h.mouse(MouseEventKind::ScrollDown, p);
    assert_eq!(h.app.list, 1);
    assert!(h.app.edit.is_none());
    assert_eq!(h.app.store.lists[0].items[1].text, "bX");
    assert_eq!(
        h.app.store.lists[1].items[1].text, "w1",
        "other list untouched"
    );
}

#[test]
fn lost_mouse_up_does_not_block_saves_and_keys_end_the_drag() {
    let path = tmp("drag").join("t.json");
    let mut h = harness_saving(&["a", "b", "c"], path.clone());
    let from = h.at(Target::Handle(0));
    let to = h.at(Target::Handle(2));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), to); // mouse-up never arrives
    assert_eq!(
        saved(&path).lists[0].items[2].text,
        "a",
        "reorder is saved mid-drag"
    );
    h.key(KeyCode::Char('d'));
    assert!(!h.app.dragging());
    assert_eq!(
        saved(&path).lists[0].items.len(),
        2,
        "later changes still save"
    );
}

#[test]
fn failed_save_is_retried_on_the_next_event() {
    let dir = tmp("retry");
    std::fs::create_dir_all(&dir).unwrap();
    let blocker = dir.join("sub");
    std::fs::write(&blocker, "i am a file").unwrap(); // parent of the data file is a file: save fails
    let path = blocker.join("t.json");
    let mut h = harness_saving(&["a"], path.clone());
    h.click(Target::Check(0));
    assert!(h.screen().contains("save failed"));
    std::fs::remove_file(&blocker).unwrap();
    h.mouse(MouseEventKind::Moved, (0, 0)); // any event: no new change, but the save is still owed
    assert!(saved(&path).lists[0].items[0].done);
}

#[test]
fn quit_keeps_open_edit_and_saves() {
    let path = tmp("quit").join("t.json");
    let mut h = harness_saving(&["a"], path.clone());
    h.click(Target::AddRow);
    h.type_str("pending");
    h.click(Target::Btn(Button::Quit)); // blur commits first, then quit
    assert!(h.app.quit);
    assert_eq!(saved(&path).lists[0].items[1].text, "pending");

    let path = tmp("quit2").join("t.json");
    let mut h = harness_saving(&["a"], path.clone());
    h.click(Target::EditBtn(0));
    h.type_str("2");
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(h.app.quit);
    assert_eq!(saved(&path).lists[0].items[0].text, "a2");
}

#[test]
fn wheel_is_ignored_behind_help_overlay() {
    let items: Vec<String> = (0..40).map(|i| format!("i{i}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    h.key(KeyCode::Char('?'));
    h.mouse(MouseEventKind::ScrollDown, (5, 5));
    assert_eq!(h.app.view.offset, 0);
}

#[test]
fn click_in_edit_box_moves_cursor_instead_of_committing() {
    let mut h = harness(&["hello world"]);
    h.click(Target::EditBtn(0));
    let (x0, _) = h.app.edit_pos.unwrap();
    let y = h.at(Target::Text(0)).1;
    h.mouse(MouseEventKind::Down(MouseButton::Left), (x0 + 5, y));
    assert!(h.app.edit.is_some());
    assert_eq!(h.app.edit.as_ref().unwrap().cursor(), 5);
    h.type_str("!");
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["hello! world"]);
}

#[test]
fn drag_autoscrolls_on_timer_without_mouse_movement() {
    let items: Vec<String> = (0..40).map(|i| format!("i{i}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    let from = h.at(Target::Handle(0));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    let below = h.app.view.rows.bottom() + 1;
    h.mouse(MouseEventKind::Drag(MouseButton::Left), (from.0, below));
    let o = h.app.view.offset;
    h.app.tick();
    h.app.tick();
    assert!(h.app.view.offset > o, "timer ticks keep scrolling");
}

#[test]
fn paste_with_newline_stays_in_one_todo() {
    let mut h = harness(&["a"]);
    h.click(Target::AddRow);
    h.app.on_paste("line one\nline two");
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["a", "line one line two"]);
}

#[test]
fn undo_of_list_delete_returns_to_that_list() {
    let mut h = harness_saving(&["a"], tmp("undolist").join("t.json"));
    h.click(Target::Tab(1));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
    assert_eq!(h.app.store.lists.len(), 1);
    h.key(KeyCode::Char('u'));
    assert_eq!(h.app.store.lists.len(), 2);
    assert_eq!(h.app.list, 1);
}

#[test]
fn all_config_warnings_are_shown() {
    let cfg = Config::from_toml("theme='zz'\n[colors]\nbg='red'").unwrap();
    let app = App::new(Store::sample(), cfg, None);
    let m = &app.msg.as_ref().unwrap().text;
    assert!(
        m.contains("unknown theme") && m.contains("colors.bg"),
        "{m}"
    );
}
