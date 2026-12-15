//! Drives the real App + renderer headlessly (ratatui `TestBackend`) with synthetic input.
use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
};
use yayata::{
    app::{App, Button, EditKind, MenuEntry, Pending, SortRow, Target},
    config::Config,
    due::Preset,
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
        ..Todo::default()
    }
}

#[test]
fn arrows_in_edit_mode_move_the_cursor_not_the_list() {
    let mut h = harness(&["a"]);
    h.key(KeyCode::Char('e'));
    assert!(h.app.edit.is_some());
    h.key(KeyCode::Left);
    assert_eq!(h.app.list, 0, "left");
    h.key(KeyCode::Right);
    assert_eq!(h.app.list, 0, "right");
    assert!(h.app.edit.is_some(), "still editing");
}

/// The default config with no blank rows, so most tests can count on adjacent rows.
fn flat() -> Config {
    Config::from_toml("[layout]\nsibling_gap = 0").unwrap()
}

fn harness(items: &[&str]) -> H {
    harness_cfg(items, flat())
}

fn harness_cfg(items: &[&str], cfg: Config) -> H {
    let store = Store::new(vec![
        List {
            name: "Inbox".into(),
            items: items.iter().map(|s| todo(s)).collect(),
            ..List::default()
        },
        List {
            name: "Work".into(),
            items: vec![],
            ..List::default()
        },
    ]);
    let mut h = H {
        app: App::new(store, cfg, None),
        term: Terminal::new(TestBackend::new(90, 20)).unwrap(),
    };
    h.draw();
    h
}

impl H {
    fn draw(&mut self) {
        ui::render(&mut self.term, &mut self.app).unwrap();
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
    assert_eq!(h.texts(), ["a", "b", "c"], "nothing goes before the answer");
    h.click(Target::ConfirmDelete);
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
    assert_eq!(h.app.store.lists.len(), 3, "asks first");
    h.click(Target::ConfirmDelete);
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
    h.key(KeyCode::Enter);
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
            ..List::default()
        },
        List {
            name: "Work".into(),
            items: vec![todo("w0"), todo("w1")],
            ..List::default()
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
    h.key(KeyCode::Enter);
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
    h.key(KeyCode::Enter);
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

// ---- review round 2 and coverage ----

use ratatui::crossterm::event::{Event, KeyEventKind};

fn many(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("item {i}")).collect()
}

fn harness_with(items: &[&str], config: &str) -> H {
    let store = Store::new(vec![
        List {
            name: "Inbox".into(),
            items: items.iter().map(|s| todo(s)).collect(),
            ..List::default()
        },
        List {
            name: "Work".into(),
            items: vec![],
            ..List::default()
        },
    ]);
    let cfg = Config::from_toml(config).unwrap();
    let mut h = H {
        app: App::new(store, cfg, None),
        term: Terminal::new(TestBackend::new(90, 20)).unwrap(),
    };
    h.draw();
    h
}

#[test]
fn plain_click_then_tick_does_not_reorder() {
    let mut h = harness(&["a", "b", "c", "d"]);
    let p = h.at(Target::Text(2));
    h.mouse(MouseEventKind::Down(MouseButton::Left), p);
    h.app.tick(); // the loop ticks while the button is held
    h.mouse(MouseEventKind::Up(MouseButton::Left), p);
    assert_eq!(h.texts(), ["a", "b", "c", "d"]);
}

#[test]
fn quit_with_failed_save_stays_open_then_second_quit_discards() {
    let dir = tmp("quitfail");
    std::fs::create_dir_all(&dir).unwrap();
    let blocker = dir.join("sub");
    std::fs::write(&blocker, "file").unwrap();
    let mut h = harness_saving(&["a"], blocker.join("t.json"));
    h.click(Target::Check(0));
    assert_eq!(h.app.exit_notice(), Some("unsaved changes were discarded"));
    h.key(KeyCode::Char('q'));
    assert!(!h.app.quit, "first quit keeps the app open");
    assert!(
        h.app
            .msg
            .as_ref()
            .unwrap()
            .text
            .contains("quit again to discard")
    );
    h.key(KeyCode::Char('q'));
    assert!(h.app.quit);
}

#[test]
fn right_click_on_earlier_tab_keeps_the_current_list() {
    let mut h = harness(&["a"]);
    h.click(Target::Tab(1)); // on "Work"
    let p = h.at(Target::Tab(0));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    h.click(Target::ConfirmDelete);
    assert_eq!(h.app.store.lists.len(), 1);
    assert_eq!(h.app.store.lists[h.app.list].name, "Work");
}

#[test]
fn right_click_on_the_last_list_is_refused_and_closes_help() {
    let mut h = harness(&["a"]);
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
    h.key(KeyCode::Enter);
    assert_eq!(h.app.store.lists.len(), 1);
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
    h.draw();
    assert!(h.screen().contains("cannot delete the last list"));
    h.key(KeyCode::Char('?'));
    let p = h.at(Target::Btn(Button::Help));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert!(!h.app.show_help);
}

#[test]
fn add_button_scrolls_the_add_row_into_view() {
    let items = many(40);
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    assert_eq!(h.app.view.offset, 0);
    h.click(Target::Btn(Button::Add));
    assert!(h.app.view.offset > 0, "the editor is on screen");
    h.type_str("typed");
    assert!(h.screen().contains("typed"));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('a'));
    assert!(h.screen().contains("new todo") || h.app.view.offset > 0);
}

#[test]
fn every_keyboard_action_works() {
    let mut h = harness(&["a", "b", "c"]);
    h.key(KeyCode::Char('G'));
    assert_eq!(h.app.sel, 2);
    h.key(KeyCode::Char('g'));
    assert_eq!(h.app.sel, 0);
    h.key(KeyCode::Down);
    h.key(KeyCode::Up);
    assert_eq!(h.app.sel, 0);
    h.key(KeyCode::Char('J'));
    assert_eq!(h.texts(), ["b", "a", "c"]);
    h.key(KeyCode::Char('K'));
    assert_eq!(h.texts(), ["a", "b", "c"]);
    h.key(KeyCode::Char('K')); // already at the top: nothing happens
    assert_eq!(h.app.sel, 0);
    h.key(KeyCode::Char('x'));
    h.key(KeyCode::Char('u'));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(
        h.app.store.lists[0].items[0].done,
        "redo re-applies the toggle"
    );
    h.key(KeyCode::Char('l'));
    assert_eq!(h.app.list, 1);
    h.key(KeyCode::Char('l'));
    assert_eq!(h.app.list, 0, "next list wraps");
    h.key(KeyCode::BackTab);
    assert_eq!(h.app.list, 1, "previous list wraps");
    h.key(KeyCode::Left);
    assert_eq!(h.app.list, 0, "left arrow is previous list");
    h.key(KeyCode::Right);
    assert_eq!(h.app.list, 1, "right arrow is next list");
    h.key(KeyCode::Char('n'));
    h.type_str("Home");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.list, 2);
    h.key(KeyCode::Char('r'));
    h.type_str("2");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.store.lists[2].name, "Home2");
    h.key(KeyCode::Char('?'));
    assert!(h.app.show_help);
    h.key(KeyCode::Esc);
    assert!(!h.app.show_help);
}

#[test]
fn esc_clears_the_status_message_and_empty_undo_redo_say_so() {
    let mut h = harness(&["a"]);
    h.key(KeyCode::Char('u'));
    assert!(h.screen().contains("nothing to undo"));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    h.draw();
    assert!(h.screen().contains("nothing to redo"));
    h.key(KeyCode::Esc);
    assert!(h.app.msg.is_none());
}

#[test]
fn blank_edit_is_ignored_with_a_hint() {
    let mut h = harness(&["a"]);
    h.click(Target::EditBtn(0));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)); // clear the box
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["a"]);
    assert!(h.screen().contains("empty text ignored"));
}

#[test]
fn double_click_renames_a_tab_inline() {
    let mut h = harness(&["a"]);
    h.click(Target::Tab(1));
    h.click(Target::Tab(1));
    assert!(h.app.edit.is_some());
    assert!(h.screen().contains("INSERT"));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    h.type_str("Chores");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.store.lists[1].name, "Chores");
}

#[test]
fn theme_key_from_a_user_theme_restarts_at_the_first_builtin() {
    let mut h = harness(&["a"]);
    h.app.cfg.theme_name = "mine".into();
    h.key(KeyCode::Char('t'));
    assert_eq!(h.app.cfg.theme_name, "tokyonight");
}

#[test]
fn theme_and_help_buttons_and_wheel_up_over_tabs() {
    let mut h = harness(&["a"]);
    h.click(Target::Btn(Button::Theme));
    assert_eq!(h.app.cfg.theme_name, "catppuccin");
    h.click(Target::Btn(Button::Help));
    assert!(h.app.show_help);
    h.click(Target::Tab(0)); // any click closes help
    assert!(!h.app.show_help);
    h.click(Target::Tab(1));
    let p = h.at(Target::Tab(1));
    h.mouse(MouseEventKind::ScrollUp, p);
    assert_eq!(h.app.list, 0);
    h.mouse(MouseEventKind::Moved, h.at(Target::Tab(1)));
    assert_eq!(h.app.hover, Some(Target::Tab(1)));
    h.mouse(MouseEventKind::Moved, h.at(Target::NewTab));
    assert_eq!(h.app.hover, Some(Target::NewTab));
}

#[test]
fn click_on_empty_space_only_ends_an_edit() {
    let mut h = harness(&["a"]);
    h.click(Target::EditBtn(0));
    h.type_str("!");
    h.mouse(MouseEventKind::Down(MouseButton::Left), (0, 0));
    assert_eq!(h.texts(), ["a!"]);
    h.mouse(MouseEventKind::Down(MouseButton::Middle), (0, 0)); // unhandled buttons are ignored
    assert_eq!(h.texts(), ["a!"]);
}

#[test]
fn events_are_routed_and_key_releases_ignored() {
    let mut h = harness(&["a"]);
    let release = KeyEvent::new_with_kind(
        KeyCode::Char('x'),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    );
    h.app.on_event(Event::Key(release));
    assert!(!h.app.store.lists[0].items[0].done);
    h.app.on_event(Event::Key(KeyEvent::new(
        KeyCode::Char('x'),
        KeyModifiers::NONE,
    )));
    assert!(h.app.store.lists[0].items[0].done);
    h.app.on_event(Event::Resize(80, 24)); // ignored
    h.click(Target::AddRow);
    h.app.on_event(Event::Paste("pasted\ntext".into()));
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["a", "pasted text"]);
}

#[test]
fn paste_outside_an_edit_is_ignored() {
    let mut h = harness(&["a"]);
    h.app.on_paste("nope");
    assert_eq!(h.texts(), ["a"]);
}

#[test]
fn wide_text_is_cut_by_display_width() {
    let mut h = harness_with(
        &["界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界界"],
        "[icons]\npreset='unicode'",
    );
    let screen = h.screen();
    let row = screen.lines().find(|l| l.contains('界')).unwrap();
    assert!(row.contains('…') && row.contains('×'), "{row}");
    h.click(Target::EditBtn(0));
    h.key(KeyCode::Home);
    h.key(KeyCode::Right);
    assert!(h.screen().contains('界'));
}

#[test]
fn oversized_icons_and_tiny_widths_do_not_panic() {
    let long = "x".repeat(40);
    let mut h = harness_with(
        &["a"],
        &format!("[icons]\ndelete='{long}'\nedit='{long}'\nhandle='{long}'\nchecked='{long}'"),
    );
    for width in [30, 31, 40] {
        h.term = Terminal::new(TestBackend::new(width, 12)).unwrap();
        h.draw();
    }
}

#[test]
fn many_tabs_overflow_but_a_new_list_box_stays_visible() {
    let mut h = harness(&["a"]);
    for i in 0..12 {
        h.click(Target::NewTab);
        h.type_str(&format!("a-long-list-name-{i}"));
        h.key(KeyCode::Enter);
    }
    assert_eq!(h.app.store.lists.len(), 14);
    h.term = Terminal::new(TestBackend::new(60, 14)).unwrap();
    h.draw();
    h.key(KeyCode::Char('n'));
    h.type_str("visible");
    assert!(h.screen().contains("visible"), "{}", h.screen());
}

#[test]
fn narrow_terminal_drops_buttons_and_hint_gracefully() {
    let mut h = harness(&["a"]);
    h.term = Terminal::new(TestBackend::new(32, 12)).unwrap();
    h.draw();
    assert!(h.screen().contains("Add"));
    let mut h = harness_with(&["a"], "[layout]\nshow_buttons=false");
    assert!(!h.screen().contains("Quit"));
    h.key(KeyCode::Char('q'));
    assert!(h.app.quit);
}

#[test]
fn disabled_buttons_do_not_look_active_and_config_warnings_show() {
    let h = harness_with(&["a"], "theme='nope'");
    assert!(h.screen().contains("unknown theme"), "{}", h.screen());
}

#[test]
fn zero_lists_store_still_gets_one_list() {
    let store = Store::new(vec![]);
    assert_eq!(store.lists.len(), 1);
}

#[test]
fn quit_warning_comes_back_after_any_other_event() {
    let dir = tmp("stale");
    std::fs::create_dir_all(&dir).unwrap();
    let blocker = dir.join("sub");
    std::fs::write(&blocker, "file").unwrap();
    let mut h = harness_saving(&["a", "b"], blocker.join("t.json"));
    h.click(Target::Check(0));
    h.key(KeyCode::Char('q'));
    assert!(!h.app.quit, "first quit warns");
    h.click(Target::Check(1)); // more unsaved work after the warning
    h.key(KeyCode::Char('q'));
    assert!(
        !h.app.quit,
        "the old warning must not count for a later quit"
    );
    assert!(
        h.app
            .msg
            .as_ref()
            .unwrap()
            .text
            .contains("quit again to discard")
    );
    h.key(KeyCode::Char('q'));
    assert!(h.app.quit, "two quits in a row still discard");
}

#[test]
fn exit_notice_is_none_when_everything_is_saved() {
    let mut h = harness_saving(&["a"], tmp("clean").join("t.json"));
    h.click(Target::Check(0));
    assert_eq!(h.app.exit_notice(), None);
}

#[test]
fn delete_prompt_shows_next_to_the_todo_and_enter_deletes() {
    let mut h = harness(&["a", "b", "c"]);
    h.click(Target::Text(1));
    h.key(KeyCode::Char('d'));
    assert!(h.screen().contains("Delete \"b\"?"));
    assert!(h.screen().contains("CONFIRM"));
    let (_, y) = h.at(Target::ConfirmDelete);
    assert_eq!(y, h.app.view.rows.y + 1, "on the row of the todo");
    h.key(KeyCode::Char('j')); // other keys are ignored while asking
    assert_eq!(h.texts(), ["a", "b", "c"]);
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["a", "c"]);
    assert!(h.app.confirm.is_none());
    h.key(KeyCode::Char('u'));
    assert_eq!(h.texts(), ["a", "b", "c"], "undo still works");
}

#[test]
fn escape_cancel_button_and_outside_click_keep_the_todo() {
    let mut h = harness(&["a", "b"]);
    h.key(KeyCode::Char('d'));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('d'));
    h.click(Target::ConfirmCancel);
    let p = h.at(Target::Text(1));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.sel, 0, "cancel does not move the selection");
    h.mouse(MouseEventKind::Up(MouseButton::Right), p);
    h.key(KeyCode::Char('d'));
    h.click(Target::Btn(Button::Help)); // a click elsewhere only cancels
    assert!(!h.app.show_help);
    assert!(h.app.confirm.is_none());
    h.key(KeyCode::Char('d'));
    let p = h.at(Target::Text(1));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert!(h.app.confirm.is_none(), "right-click cancels too");
    assert_eq!(h.texts(), ["a", "b"]);
}

#[test]
fn right_click_on_a_todo_asks_then_deletes() {
    let mut h = harness(&["a", "b"]);
    let p = h.at(Target::Text(1));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert_eq!(h.texts(), ["a", "b"]);
    pick_last_menu_line(&mut h); // Delete
    assert!(h.app.confirm.is_some(), "the menu still asks first");
    h.click(Target::ConfirmDelete);
    assert_eq!(h.texts(), ["a"]);
}

/// Click the last line of the open row menu, which is Delete.
fn pick_last_menu_line(h: &mut H) {
    let last = h.app.menu_entries().len() - 1;
    h.click(Target::MenuItem(last));
}

#[test]
fn list_prompt_names_the_list_and_hover_lights_the_button() {
    let mut h = harness(&["a", "b"]);
    let p = h.at(Target::Tab(0));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert!(h.screen().contains("Delete list \"Inbox\" (2 todos)?"));
    let p = h.at(Target::ConfirmDelete);
    h.mouse(MouseEventKind::Moved, p);
    assert_eq!(h.app.hover, Some(Target::ConfirmDelete));
    h.mouse(MouseEventKind::ScrollDown, h.at(Target::Tab(0)));
    assert_eq!(
        h.app.list, 0,
        "the wheel cannot switch list under the prompt"
    );
    let (_, y) = h.at(Target::ConfirmDelete);
    assert_eq!(y, 1, "the list prompt sits on the tab row");
    h.key(KeyCode::Esc);
    assert_eq!(h.app.store.lists.len(), 2);
    h.click(Target::Tab(1));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
    h.draw();
    assert!(h.screen().contains("(0 todos)"));
}

#[test]
fn ctrl_c_quits_from_the_prompt() {
    let mut h = harness(&["a"]);
    h.key(KeyCode::Char('d'));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(h.app.quit);
}

#[test]
fn prompt_fits_the_narrowest_terminal() {
    let store = Store::new(vec![
        List {
            name: "A very long list name indeed".into(),
            items: vec![todo("a todo with a rather long text to be cut")],
            ..List::default()
        },
        List {
            name: "Two".into(),
            items: vec![],
            ..List::default()
        },
    ]);
    let mut h = H {
        app: App::new(store, Config::default(), None),
        term: Terminal::new(TestBackend::new(30, 9)).unwrap(),
    };
    h.draw();
    h.key(KeyCode::Char('d'));
    let (delete, _) = h.at(Target::ConfirmDelete);
    let (cancel, _) = h.at(Target::ConfirmCancel);
    // centers of two 8-column buttons with one column between them
    assert_eq!(cancel - delete, 9);
    assert!(cancel + 4 < 30, "on screen");
    assert!(h.screen().contains("Delete"));
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('D'));
    assert!(h.screen().contains("Cancel"));
    h.click(Target::ConfirmDelete);
    assert_eq!(h.app.store.lists.len(), 1);
}

#[test]
fn opening_the_prompt_cancels_a_held_drag() {
    let mut h = harness(&["a", "b", "c"]);
    let from = h.at(Target::Handle(0));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from); // mouse-up never arrives
    let p = h.at(Target::Text(1));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert!(h.app.row_menu.is_some());
    assert!(!h.app.dragging());
    let to = h.at(Target::Handle(2));
    h.mouse(MouseEventKind::Drag(MouseButton::Left), to);
    h.app.tick();
    assert_eq!(
        h.texts(),
        ["a", "b", "c"],
        "nothing moves behind the prompt"
    );
}

#[test]
fn right_click_on_a_todo_while_naming_a_list_asks_about_that_todo() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::NewTab);
    h.type_str("Home");
    let p = h.at(Target::Text(1));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert_eq!(h.app.store.lists.len(), 3, "the new list is still created");
    assert_eq!(h.app.list, 0, "the clicked list stays shown");
    assert_eq!(h.app.row_menu.as_ref().map(|m| m.todo), Some(1));
    h.key(KeyCode::Esc);
    assert_eq!(h.app.sel, 0, "cancel keeps the selection");
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    pick_last_menu_line(&mut h);
    assert_eq!(h.app.confirm, Some(Pending::Todo(1)));
    h.click(Target::ConfirmDelete);
    assert_eq!(h.texts(), ["a"]);
}

fn list_names(h: &H) -> Vec<String> {
    h.app.store.lists.iter().map(|l| l.name.clone()).collect()
}

fn three_lists() -> H {
    let mut h = harness(&["a"]);
    h.app.store.add_list("Home");
    h.draw();
    h
}

#[test]
fn drag_tab_shows_a_drop_bar_and_moves_the_list_on_release() {
    let mut h = three_lists();
    let from = h.at(Target::Tab(0));
    let last = h.at(Target::Tab(2));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    assert!(!h.screen().contains('┃'), "no bar before the pointer moves");
    h.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        (last.0 + 5, last.1),
    );
    assert!(h.screen().contains('┃'), "bar marks the landing gap");
    assert_eq!(list_names(&h), ["Inbox", "Work", "Home"], "not moved yet");
    h.mouse(MouseEventKind::Up(MouseButton::Left), (last.0 + 5, last.1));
    assert_eq!(list_names(&h), ["Work", "Home", "Inbox"]);
    assert_eq!(h.app.list, 2, "the dragged list stays active");
    assert!(!h.screen().contains('┃'));
    h.key(KeyCode::Char('u'));
    assert_eq!(list_names(&h), ["Inbox", "Work", "Home"]);
}

#[test]
fn drag_tab_backwards_and_onto_itself() {
    let mut h = three_lists();
    let from = h.at(Target::Tab(2));
    let first = h.at(Target::Tab(0));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        (first.0 - 3, first.1),
    );
    h.mouse(
        MouseEventKind::Up(MouseButton::Left),
        (first.0 - 3, first.1),
    );
    assert_eq!(list_names(&h), ["Home", "Inbox", "Work"]);
    // dropping on its own place changes nothing and shows no bar
    let own = h.at(Target::Tab(0));
    h.mouse(MouseEventKind::Down(MouseButton::Left), own);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), (own.0 + 1, own.1));
    assert!(!h.screen().contains('┃'));
    h.mouse(MouseEventKind::Up(MouseButton::Left), own);
    assert_eq!(list_names(&h), ["Home", "Inbox", "Work"]);
}

#[test]
fn a_key_cancels_a_tab_drag() {
    let mut h = three_lists();
    let from = h.at(Target::Tab(0));
    let last = h.at(Target::Tab(2));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), last);
    h.key(KeyCode::Esc);
    h.mouse(MouseEventKind::Up(MouseButton::Left), last);
    assert_eq!(list_names(&h), ["Inbox", "Work", "Home"]);
}

#[test]
fn shift_h_and_l_move_the_active_list() {
    let mut h = three_lists();
    let shift = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT);
    h.app.on_key(shift('L'));
    assert_eq!(list_names(&h), ["Work", "Inbox", "Home"]);
    assert_eq!(h.app.list, 1);
    h.app.on_key(shift('H'));
    h.app.on_key(shift('H'));
    assert_eq!(
        list_names(&h),
        ["Inbox", "Work", "Home"],
        "H stops at the left end"
    );
    assert_eq!(h.app.list, 0);
}

#[test]
fn a_new_press_discards_a_tab_drag_whose_release_was_lost() {
    let mut h = three_lists();
    let (first, work) = (h.at(Target::Tab(0)), h.at(Target::Tab(1)));
    let right_of_work = (work.0 + 4, work.1);
    h.mouse(MouseEventKind::Down(MouseButton::Left), first);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), right_of_work);
    // the release never arrives; the user right-clicks the last tab instead
    let home = h.at(Target::Tab(2));
    h.mouse(MouseEventKind::Down(MouseButton::Right), home);
    h.mouse(MouseEventKind::Up(MouseButton::Left), right_of_work);
    assert_eq!(list_names(&h), ["Inbox", "Work", "Home"], "no stale drop");
}

#[test]
fn clicking_a_tab_right_after_a_tab_drag_is_not_a_double_click() {
    let mut h = three_lists();
    let (first, last) = (h.at(Target::Tab(0)), h.at(Target::Tab(2)));
    h.mouse(MouseEventKind::Down(MouseButton::Left), first);
    h.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        (last.0 + 5, last.1),
    );
    h.mouse(MouseEventKind::Up(MouseButton::Left), (last.0 + 5, last.1));
    assert_eq!(list_names(&h), ["Work", "Home", "Inbox"]);
    h.click(Target::Tab(0)); // the tab now at the pressed index, within 400 ms
    assert!(h.app.edit.is_none(), "selects instead of renaming");
    assert_eq!(h.app.list, 0);
}

#[test]
fn releasing_a_tab_drag_off_the_tab_row_cancels_it() {
    let mut h = three_lists();
    let (first, last) = (h.at(Target::Tab(0)), h.at(Target::Tab(2)));
    let end = (last.0 + 5, last.1);
    let below = (end.0, end.1 + 6);
    // drag to a drop gap, then away from the tabs: the bar goes and the release does nothing
    h.mouse(MouseEventKind::Down(MouseButton::Left), first);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), end);
    assert!(h.screen().contains('┃'));
    h.mouse(MouseEventKind::Drag(MouseButton::Left), below);
    assert!(!h.screen().contains('┃'), "no drop target off the tab row");
    h.mouse(MouseEventKind::Up(MouseButton::Left), below);
    assert_eq!(list_names(&h), ["Inbox", "Work", "Home"]);
    assert_eq!(h.app.list, 0);
    // a release off the row with no drag event on the way is a cancel too
    h.mouse(MouseEventKind::Down(MouseButton::Left), first);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), end);
    h.mouse(MouseEventKind::Up(MouseButton::Left), below);
    assert_eq!(list_names(&h), ["Inbox", "Work", "Home"]);
    // and coming back onto the row brings the bar back and drops
    h.mouse(MouseEventKind::Down(MouseButton::Left), first);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), below);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), end);
    assert!(h.screen().contains('┃'));
    h.mouse(MouseEventKind::Up(MouseButton::Left), end);
    assert_eq!(list_names(&h), ["Work", "Home", "Inbox"]);
}

fn tree_harness(spec: &[&str]) -> H {
    let mut h = harness(&[]);
    h.app.store.lists[0].items = spec
        .iter()
        .map(|s| {
            let (text, depth) = s.split_once(':').unwrap();
            Todo {
                text: text.into(),
                depth: depth.parse().unwrap(),
                ..Todo::default()
            }
        })
        .collect();
    h.draw();
    h
}

fn shape(h: &H) -> Vec<String> {
    h.app.store.lists[0]
        .items
        .iter()
        .map(|t| format!("{}:{}", t.text, t.depth))
        .collect()
}

#[test]
fn dragging_sideways_nests_and_outdents_with_a_visible_drop_target() {
    let theme = Config::default().theme;
    let mut h = tree_harness(&["a:0", "b:0", "c:0"]);
    let from = h.at(Target::Handle(1));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        (from.0 + 4, from.1),
    );
    assert_eq!(shape(&h), ["a:0", "b:1", "c:0"]);
    assert!(
        h.screen().contains("drop inside \"a\", last"),
        "{}",
        h.screen()
    );
    let buf = h.term.backend().buffer();
    assert_eq!(buf[(from.0 + 8, from.1)].bg, theme.accent, "lifted row");
    let parent = h.at(Target::Text(0));
    let buf = h.term.backend().buffer();
    assert!(
        buf[parent]
            .modifier
            .contains(ratatui::style::Modifier::UNDERLINED),
        "the new parent is outlined"
    );
    h.mouse(MouseEventKind::Up(MouseButton::Left), from);
    assert!(!h.screen().contains("drop inside"));

    let from = h.at(Target::Handle(1));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        (from.0 - 4, from.1),
    );
    assert!(h.screen().contains("drop at top level, above \"c\""));
    h.mouse(MouseEventKind::Up(MouseButton::Left), from);
    assert_eq!(shape(&h), ["a:0", "b:0", "c:0"]);
    h.key(KeyCode::Char('u'));
    assert_eq!(shape(&h), ["a:0", "b:1", "c:0"], "the outdent was one step");
    h.key(KeyCode::Char('u'));
    assert_eq!(shape(&h), ["a:0", "b:0", "c:0"], "so was the nest");
}

fn drag(h: &mut H, from: (u16, u16), to: (u16, u16)) {
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), to);
    h.mouse(MouseEventKind::Up(MouseButton::Left), to);
}

#[test]
fn a_click_or_a_wobble_never_moves_a_todo() {
    let mut h = tree_harness(&["a:0", "b:0", "c:0"]);
    let rev = h.app.store.rev();
    let p = h.at(Target::Handle(1));
    h.click(Target::Handle(1));
    drag(&mut h, p, (p.0 + 3, p.1)); // inside the dead zone and on the same row
    drag(&mut h, p, (p.0 - 3, p.1));
    assert_eq!(shape(&h), ["a:0", "b:0", "c:0"]);
    assert_eq!(h.app.store.rev(), rev, "nothing changed, nothing to save");
    assert!(!h.app.store.can_undo());
    drag(&mut h, p, (p.0 + 4, p.1)); // past it: one level
    assert_eq!(shape(&h), ["a:0", "b:1", "c:0"]);
}

#[test]
fn a_todo_dragged_past_an_open_parent_keeps_its_level() {
    let mut h = tree_harness(&["x:0", "a:0", "b:1", "c:1", "d:0"]);
    let (top, parent) = (h.at(Target::Handle(0)), h.at(Target::Handle(1)));
    drag(&mut h, top, parent);
    assert_eq!(shape(&h), ["a:0", "b:1", "c:1", "x:0", "d:0"]);
    h.key(KeyCode::Char('u'));
    // pulled sideways while over the parent: that asks to nest
    drag(&mut h, top, (parent.0 + 4, parent.1));
    assert_eq!(shape(&h), ["a:0", "x:1", "b:1", "c:1", "d:0"]);
    h.key(KeyCode::Char('u'));
    // upward: d over c lands above a, not between the children
    let (last, child) = (h.at(Target::Handle(4)), h.at(Target::Handle(3)));
    drag(&mut h, last, child);
    assert_eq!(shape(&h), ["x:0", "d:0", "a:0", "b:1", "c:1"]);
}

#[test]
fn folded_parents_drag_whole_and_accept_drops() {
    let mut h = tree_harness(&["a:0", "b:1", "c:0", "d:0"]);
    h.click(Target::Fold(0));
    let (a, d) = (h.at(Target::Handle(0)), h.at(Target::Handle(3)));
    drag(&mut h, a, d);
    assert_eq!(shape(&h), ["c:0", "d:0", "a:0", "b:1"]);
    assert!(h.app.store.lists[0].items[2].collapsed, "stays folded");

    let mut h = tree_harness(&["x:0", "a:0", "b:1", "c:0"]);
    h.app.sel = 1;
    h.click(Target::Fold(1));
    let (x, a) = (h.at(Target::Handle(0)), h.at(Target::Handle(1)));
    drag(&mut h, x, (a.0 + 4, a.1));
    assert_eq!(shape(&h), ["a:0", "b:1", "x:1", "c:0"]);
    assert!(!h.app.store.lists[0].items[0].collapsed, "opens to show it");
}

#[test]
fn a_parent_dragged_over_its_own_child_stays_put() {
    let mut h = tree_harness(&["a:0", "b:1", "c:0"]);
    let (a, b) = (h.at(Target::Handle(0)), h.at(Target::Handle(1)));
    drag(&mut h, a, b);
    assert_eq!(shape(&h), ["a:0", "b:1", "c:0"]);
    assert!(!h.app.store.can_undo());
}

#[test]
fn a_key_cancels_a_todo_drag_and_puts_it_back() {
    let mut h = tree_harness(&["a:0", "b:0", "c:0"]);
    let (a, c) = (h.at(Target::Handle(0)), h.at(Target::Handle(2)));
    h.mouse(MouseEventKind::Down(MouseButton::Left), a);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), c);
    assert_eq!(shape(&h), ["b:0", "c:0", "a:0"]);
    h.key(KeyCode::Esc);
    assert_eq!(shape(&h), ["a:0", "b:0", "c:0"]);
    assert_eq!(h.app.sel, 0);
    h.mouse(MouseEventKind::Up(MouseButton::Left), c);
    assert_eq!(shape(&h), ["a:0", "b:0", "c:0"]);
}

#[test]
fn fold_is_undoable() {
    let mut h = tree_harness(&["a:0", "b:1"]);
    h.click(Target::Fold(0));
    assert!(h.app.store.lists[0].items[0].collapsed);
    h.key(KeyCode::Char('u'));
    assert!(!h.app.store.lists[0].items[0].collapsed);
}

#[test]
fn nested_drag_autoscrolls_and_carries_children() {
    let mut spec = vec!["p:0".to_string(), "q:1".into()];
    spec.extend((0..40).map(|i| format!("i{i}:0")));
    let refs: Vec<&str> = spec.iter().map(String::as_str).collect();
    let mut h = tree_harness(&refs);
    let from = h.at(Target::Handle(0));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    let below = h.app.view.rows.bottom() + 1;
    h.mouse(MouseEventKind::Drag(MouseButton::Left), (from.0, below));
    h.app.tick();
    h.app.tick();
    assert!(h.app.view.offset > 0, "scrolled while dragging a parent");
    h.mouse(MouseEventKind::Up(MouseButton::Left), (from.0, below));
    let s = shape(&h);
    let p = s.iter().position(|t| t == "p:0").unwrap();
    assert_eq!(s[p + 1], "q:1", "the child came along");
}

#[test]
fn shift_j_and_k_move_a_parent_with_its_children() {
    let mut h = tree_harness(&["a:0", "b:1", "c:0", "d:0"]);
    let shift = |h: &mut H, c| {
        h.app
            .on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT));
        h.draw();
    };
    shift(&mut h, 'J');
    assert_eq!(shape(&h), ["c:0", "a:0", "b:1", "d:0"]);
    shift(&mut h, 'K');
    assert_eq!(shape(&h), ["a:0", "b:1", "c:0", "d:0"]);
}

#[test]
fn dragging_a_parent_up_and_down_carries_its_children() {
    let mut h = tree_harness(&["a:0", "b:1", "c:0", "d:0"]);
    let (c, a) = (h.at(Target::Handle(2)), h.at(Target::Handle(0)));
    h.mouse(MouseEventKind::Down(MouseButton::Left), c);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), a);
    h.mouse(MouseEventKind::Up(MouseButton::Left), a);
    assert_eq!(shape(&h), ["c:0", "a:0", "b:1", "d:0"]);

    let a = h.at(Target::Handle(1));
    let last = h.at(Target::Handle(3));
    h.mouse(MouseEventKind::Down(MouseButton::Left), a);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), last);
    h.mouse(MouseEventKind::Up(MouseButton::Left), last);
    assert_eq!(shape(&h), ["c:0", "d:0", "a:0", "b:1"]);
    assert_eq!(h.app.sel, 2);
}

#[test]
fn chevron_and_z_fold_and_selection_moves_to_the_parent() {
    let mut h = tree_harness(&["a:0", "b:1", "c:1", "d:0"]);
    h.app.sel = 2;
    h.click(Target::Fold(0));
    assert!(h.app.store.lists[0].items[0].collapsed);
    assert_eq!(h.app.sel, 0, "the hidden todo selects its parent");
    assert!(
        h.screen().contains("a +2"),
        "a folded todo counts what it hides"
    );
    assert!(!h.screen().contains(" b "));
    h.key(KeyCode::Char('j'));
    assert_eq!(h.app.sel, 3, "j skips hidden todos");
    h.key(KeyCode::Char('k'));
    h.key(KeyCode::Char('z'));
    assert!(!h.app.store.lists[0].items[0].collapsed);
    h.app.sel = 2;
    h.key(KeyCode::Char('z')); // a child folds its parent
    assert!(h.app.store.lists[0].items[0].collapsed);
    assert_eq!(h.app.sel, 0);
    h.key(KeyCode::Char('G'));
    assert_eq!(h.app.sel, 3);
    h.key(KeyCode::Char('g'));
    assert_eq!(h.app.sel, 0);
}

#[test]
fn indent_outdent_and_sibling_moves_by_key_are_saved() {
    let path = tmp("nest").join("t.json");
    let mut h = harness_saving(&["a", "b", "c"], path.clone());
    let key = |h: &mut H, c, m| {
        h.app.on_key(KeyEvent::new(KeyCode::Char(c), m));
        h.draw();
    };
    h.key(KeyCode::Char('j'));
    key(&mut h, '>', KeyModifiers::SHIFT);
    assert_eq!(saved(&path).lists[0].items[1].depth, 1);
    key(&mut h, '<', KeyModifiers::SHIFT);
    assert_eq!(saved(&path).lists[0].items[1].depth, 0);
    key(&mut h, 'K', KeyModifiers::SHIFT);
    assert_eq!(h.texts(), ["b", "a", "c"]);
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Char('z')); // nothing to fold: no change
    assert!(!saved(&path).lists[0].items[1].collapsed);
}

#[test]
fn p_then_a_digit_sets_the_priority_chip_and_capital_p_clears_it() {
    let path = tmp("prio").join("t.json");
    let mut h = harness_saving(&["a", "b"], path.clone());
    assert!(!h.screen().contains(" P0"), "{}", h.screen());
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('3'));
    assert!(h.screen().contains(" P3 "), "{}", h.screen());
    assert_eq!(saved(&path).lists[0].items[0].priority, Some(3));
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Esc); // cancels
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('9')); // not a level: cancels
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Backspace);
    assert_eq!(saved(&path).lists[0].items[0].priority, Some(3));
    h.key(KeyCode::Char('p'));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::CONTROL));
    assert_eq!(
        saved(&path).lists[0].items[0].priority,
        Some(3),
        "ctrl+3 cancels"
    );
    h.key(KeyCode::Char('p'));
    h.click(Target::Text(1)); // a click disarms it
    h.key(KeyCode::Char('4'));
    assert_eq!(saved(&path).lists[0].items[1].priority, None);
    h.key(KeyCode::Char('k'));
    h.key(KeyCode::Char('j')); // the cancelled key must not leave p armed
    assert_eq!(h.app.sel, 1);
    h.key(KeyCode::Char('k'));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::SHIFT));
    h.draw();
    assert_eq!(saved(&path).lists[0].items[0].priority, None);
    assert!(!h.screen().contains(" P3 "), "{}", h.screen());
    h.key(KeyCode::Char('u'));
    assert_eq!(
        saved(&path).lists[0].items[0].priority,
        Some(3),
        "undo brings it back"
    );
}

fn pick_sort(h: &mut H, downs: usize) {
    h.key(KeyCode::Char('s'));
    for _ in 0..downs {
        h.key(KeyCode::Char('j'));
    }
    h.key(KeyCode::Enter);
}

#[test]
fn sort_menu_sorts_once_then_keeps_sorted_with_a_lock_indicator_and_hint() {
    let path = tmp("sort").join("t.json");
    let mut h = harness_saving(&["pear", "apple", "fig"], path.clone());
    h.key(KeyCode::Char('s'));
    assert!(h.screen().contains("Keep sorted by Name"), "{}", h.screen());
    h.key(KeyCode::Esc);
    pick_sort(&mut h, 1); // Sort once by Name
    assert_eq!(h.texts(), ["apple", "fig", "pear"]);
    let lock = h.app.cfg.icons.lock.clone();
    assert!(!h.screen().contains(&lock), "sort once does not lock");
    assert_eq!(h.app.sel, 2, "the selection stays on pear");
    h.key(KeyCode::Char('g'));
    h.key(KeyCode::Char('K')); // manual order works afterwards
    assert_eq!(
        h.texts(),
        ["apple", "fig", "pear"],
        "apple is already first"
    );
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Char('K'));
    assert_eq!(h.texts(), ["fig", "apple", "pear"]);

    pick_sort(&mut h, 5); // Keep sorted by Name
    assert!(
        h.screen().contains(&format!("{lock} Name")),
        "{}",
        h.screen()
    );
    assert_eq!(
        saved(&path).lists[0].sort,
        Some(yayata::model::SortKey::Name)
    );
    h.key(KeyCode::Char('K'));
    assert!(h.screen().contains("kept sorted by Name"), "{}", h.screen());
    assert_eq!(h.texts(), ["apple", "fig", "pear"]);
    h.key(KeyCode::Char('>'));
    assert_eq!(saved(&path).lists[0].items[1].depth, 0);

    h.key(KeyCode::Char('a')); // a new todo goes to its sorted place, and is selected
    h.type_str("banana");
    h.key(KeyCode::Enter);
    h.key(KeyCode::Esc); // adding stays open for the next todo
    assert_eq!(h.texts(), ["apple", "banana", "fig", "pear"]);
    assert_eq!(h.app.sel, 1);
    h.key(KeyCode::Char('e')); // an edit moves it, and the selection follows
    h.key(KeyCode::Home);
    h.type_str("z");
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["apple", "fig", "pear", "zbanana"]);
    assert_eq!(h.app.sel, 3);

    h.key(KeyCode::Char('s'));
    for _ in 0..8 {
        h.key(KeyCode::Char('j'));
    }
    h.key(KeyCode::Enter); // Unlock
    assert!(!h.screen().contains(&lock), "{}", h.screen());
    assert_eq!(saved(&path).lists[0].sort, None);
    h.key(KeyCode::Char('u'));
    assert!(
        h.screen().contains(&format!("{lock} Name")),
        "undo brings the lock back"
    );
}

#[test]
fn undo_follows_the_todo_and_the_sort_menu_ignores_the_wheel() {
    let mut h = harness(&["b", "a", "c"]);
    pick_sort(&mut h, 4); // Keep sorted by Priority (all tied: order stays)
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('0')); // b gets P0 and stays first
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Char('j')); // on c
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('0')); // c jumps to second place
    assert_eq!(
        (h.texts(), h.app.sel),
        (["b", "c", "a"].map(String::from).to_vec(), 1)
    );
    h.key(KeyCode::Char('u'));
    assert_eq!(h.texts(), ["b", "a", "c"]);
    assert_eq!(h.app.sel, 2, "undo keeps the selection on c");
    h.key(KeyCode::Char('s'));
    let p = h.at(Target::Tab(1));
    h.mouse(MouseEventKind::ScrollDown, p);
    assert_eq!(
        h.app.list, 0,
        "the wheel does not switch list behind the menu"
    );
    h.key(KeyCode::Esc);
}

#[test]
fn a_locked_list_refuses_dragging() {
    let mut h = harness(&["b", "a"]);
    pick_sort(&mut h, 5); // Keep sorted by Name
    let from = h.at(Target::Handle(0));
    let to = (from.0, from.1 + 1);
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    h.mouse(MouseEventKind::Drag(MouseButton::Left), to);
    h.mouse(MouseEventKind::Up(MouseButton::Left), to);
    assert_eq!(h.texts(), ["a", "b"]);
    assert!(h.screen().contains("kept sorted by Name"), "{}", h.screen());
}

#[test]
fn deleting_a_parent_deletes_its_children_and_undo_restores_them() {
    let mut h = tree_harness(&["a:0", "b:1", "c:1", "d:0"]);
    h.click(Target::Del(0));
    assert!(
        h.screen().contains("Delete \"a\" and 2 nested?"),
        "{}",
        h.screen()
    );
    h.click(Target::ConfirmDelete);
    assert_eq!(shape(&h), ["d:0"]);
    assert!(h.screen().contains("and 2 nested"), "{}", h.screen());
    h.key(KeyCode::Char('u'));
    assert_eq!(shape(&h), ["a:0", "b:1", "c:1", "d:0"]);
}

#[test]
fn nested_rows_indent_and_stay_editable() {
    let mut h = tree_harness(&["a:0", "b:1", "c:2"]);
    let xs: Vec<u16> = [0, 1, 2].map(|i| h.at(Target::Check(i)).0).into();
    assert!(xs[0] < xs[1] && xs[1] < xs[2], "{xs:?}");
    h.click(Target::EditBtn(2));
    h.type_str("!");
    h.key(KeyCode::Enter);
    assert_eq!(h.app.store.lists[0].items[2].text, "c!");
}

#[test]
fn the_delete_prompt_sits_on_the_todos_row_when_a_fold_shifts_the_rows() {
    let mut h = tree_harness(&["a:0", "b:1", "c:0"]);
    h.click(Target::Fold(0));
    let row = h.at(Target::Del(2)).1;
    h.click(Target::Del(2));
    let line = h
        .screen()
        .lines()
        .nth(usize::from(row))
        .unwrap()
        .to_string();
    assert!(line.contains("Delete \"c\"?"), "{line}");
}

fn started_with_a_file(name: &str) -> (H, std::path::PathBuf) {
    let path = tmp(name).join("t.json");
    let mut h = harness_saving(&["a"], path.clone());
    h.click(Target::Check(0)); // the first save creates the file
    assert!(path.exists());
    (h, path)
}

fn cli_adds(path: &std::path::Path, text: &str) {
    Store::update(path, |s| Ok::<_, yayata::model::StoreError>(s.add(0, text))).unwrap();
}

#[test]
fn the_app_reloads_when_another_process_changes_the_file() {
    let (mut h, path) = started_with_a_file("reload");
    cli_adds(&path, "from the cli");
    h.app.tick();
    h.draw();
    assert_eq!(h.texts(), ["a", "from the cli"]);
    assert!(h.screen().contains("reloaded"));
    assert!(
        h.app.store.lists[0].items[0].done,
        "the app's own earlier change is in the file"
    );
    h.click(Target::Check(1));
    assert!(
        saved(&path).lists[0].items[1].done,
        "and the app saves on top of the reloaded data"
    );
}

#[test]
fn an_edit_open_while_another_process_writes_is_merged_not_lost() {
    let (mut h, path) = started_with_a_file("reload-edit");
    h.click(Target::AddRow);
    h.type_str("mine");
    cli_adds(&path, "theirs");
    h.app.tick();
    assert!(h.app.edit.is_some(), "typing is not interrupted");
    assert_eq!(h.texts(), ["a"]);
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["a", "theirs", "mine"], "both survive");
    let on_disk: Vec<_> = saved(&path).lists[0]
        .items
        .iter()
        .map(|t| t.text.clone())
        .collect();
    assert_eq!(on_disk, ["a", "theirs", "mine"]);
}

#[test]
fn an_edit_of_a_todo_follows_it_when_the_file_changes_underneath() {
    let (mut h, path) = started_with_a_file("reload-edit2");
    h.app.store.add(0, "b");
    h.draw();
    h.click(Target::Check(1)); // saves b
    h.click(Target::EditBtn(1));
    h.type_str("!");
    Store::update(&path, |s| {
        s.add(0, "z");
        s.move_subtree(0, 2, 0, 0, yayata::model::Undo::New); // z to the front: b is now at 2
        Ok::<_, yayata::model::StoreError>(())
    })
    .unwrap();
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), ["z", "a", "b!"]);
    assert_eq!(saved(&path).lists[0].items[2].text, "b!");
}

#[test]
fn an_edit_of_a_todo_deleted_elsewhere_is_refused_with_its_text_shown() {
    let (mut h, path) = started_with_a_file("reload-edit3");
    h.click(Target::EditBtn(0));
    h.type_str("typed");
    Store::update(&path, |s| {
        s.delete(0, 0);
        Ok::<_, yayata::model::StoreError>(())
    })
    .unwrap();
    h.key(KeyCode::Enter);
    assert_eq!(h.texts(), Vec::<String>::new());
    assert!(h.screen().contains("atyped"), "{}", h.screen());
}

fn three_saved(name: &str) -> (H, std::path::PathBuf) {
    let path = tmp(name).join("t.json");
    let mut h = harness_saving(&["a", "b", "c"], path.clone());
    h.click(Target::Check(0));
    h.click(Target::Check(0)); // two saves create the file
    (h, path)
}

#[test]
fn a_reload_during_the_delete_prompt_still_deletes_the_todo_that_was_asked_about() {
    let (mut h, path) = three_saved("reload-confirm");
    h.click(Target::Del(1)); // asks about b
    Store::update(&path, |s| {
        s.add(0, "z");
        s.move_subtree(0, 3, 0, 0, yayata::model::Undo::New); // z first: b moves to index 2
        Ok::<_, yayata::model::StoreError>(())
    })
    .unwrap();
    h.app.tick();
    assert_eq!(
        h.app.confirm,
        Some(Pending::Todo(2)),
        "the prompt follows b"
    );
    h.click(Target::ConfirmDelete);
    assert_eq!(h.texts(), ["z", "a", "c"]);
}

#[test]
fn a_prompt_for_a_todo_deleted_elsewhere_is_cancelled() {
    let (mut h, path) = three_saved("reload-confirm2");
    h.click(Target::Del(1));
    Store::update(&path, |s| {
        s.delete(0, 1);
        Ok::<_, yayata::model::StoreError>(())
    })
    .unwrap();
    h.app.tick();
    h.draw();
    assert_eq!(h.app.confirm, None);
    assert!(h.screen().contains("nothing deleted"), "{}", h.screen());
    assert_eq!(h.texts(), ["a", "c"]);
}

#[test]
fn a_list_prompt_follows_its_list_and_the_selection_follows_its_todo() {
    let (mut h, path) = three_saved("reload-confirm3");
    h.app.sel = 2; // c
    h.click(Target::Tab(1)); // Work
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
    assert_eq!(h.app.confirm, Some(Pending::List(1)));
    Store::update(&path, |s| {
        s.add_list("New");
        s.move_list(2, 0); // Work is now second to last... at index 2
        Ok::<_, yayata::model::StoreError>(())
    })
    .unwrap();
    h.app.tick();
    assert_eq!(h.app.confirm, Some(Pending::List(2)));
    assert_eq!(h.app.store.lists[h.app.list].name, "Work");
    h.key(KeyCode::Esc);
    h.click(Target::Tab(1)); // Inbox, now second
    assert_eq!(h.app.sel, 0);
}

#[test]
fn a_write_between_the_load_and_the_app_start_is_noticed() {
    let path = tmp("startup-race").join("t.json");
    Store::new(vec![List {
        name: "Inbox".into(),
        items: vec![todo("a")],
        ..List::default()
    }])
    .save(&path)
    .unwrap();
    let store = Store::load(&path).unwrap();
    cli_adds(&path, "late"); // after the read, before the app exists
    let mut app = App::new(store, Config::default(), Some(path.clone()));
    app.tick();
    assert_eq!(
        app.store.lists[0].items.len(),
        2,
        "reloaded, not overwritten"
    );
}

#[test]
fn an_unreadable_changed_file_is_never_overwritten() {
    let (mut h, path) = started_with_a_file("reload-bad");
    std::fs::write(&path, "{ bad").unwrap();
    h.click(Target::Check(0));
    assert!(h.screen().contains("save failed"), "{}", h.screen());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ bad");
    std::fs::remove_file(&path).unwrap();
    h.app.tick();
    h.click(Target::Check(0));
    assert!(
        path.exists(),
        "a deleted file is written afresh by the next change"
    );
}

#[test]
fn a_busy_command_line_writer_never_makes_the_app_drop_a_toggle() {
    use ratatui::crossterm::event::Event;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let path = tmp("burst").join("t.json");
    let items: Vec<_> = (0..150).map(|i| todo(&format!("t{i}"))).collect();
    Store::new(vec![List {
        name: "Inbox".into(),
        items,
        ..List::default()
    }])
    .save(&path)
    .unwrap();
    let mut app = App::new(
        Store::load(&path).unwrap(),
        Config::default(),
        Some(path.clone()),
    );
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let (path, stop) = (path.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                cli_adds(&path, "w"); // back to back, like an agent in a loop
            }
        })
    };
    let key = |app: &mut App, c| {
        app.on_event(Event::Key(KeyEvent::new(
            KeyCode::Char(c),
            KeyModifiers::NONE,
        )));
    };
    for _ in 0..150 {
        key(&mut app, 'x');
        key(&mut app, 'j');
    }
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    app.tick(); // pick up the last write
    for store in [&app.store, &saved(&path)] {
        let open: Vec<_> = (0..150)
            .filter(|&i| {
                !store.lists[0]
                    .items
                    .iter()
                    .any(|t| t.text == format!("t{i}") && t.done)
            })
            .collect();
        assert!(open.is_empty(), "toggles dropped: {open:?}");
    }
}

#[test]
fn due_prompt_previews_saves_clears_and_keeps_bad_input_open() {
    let mut h = harness(&["a", "b"]);
    h.key(KeyCode::Down);
    h.key(KeyCode::Char('w'));
    h.type_str("tomorrow 9am");
    assert!(h.screen().contains("Due: tomorrow 9am"));
    assert!(h.screen().contains('→'), "live preview of the parsed date");
    h.key(KeyCode::Enter);
    assert!(h.app.edit.is_none());
    let due = h.app.store.lists[0].items[1].due.expect("due saved");
    assert!(h.app.store.lists[0].items[0].due.is_none());

    h.key(KeyCode::Char('w'));
    h.type_str("nonsense");
    assert!(h.screen().contains("not understood"));
    h.key(KeyCode::Enter);
    assert!(h.app.edit.is_some(), "bad input keeps the prompt open");
    assert_eq!(h.app.store.lists[0].items[1].due, Some(due));
    h.key(KeyCode::Esc);
    assert_eq!(h.app.store.lists[0].items[1].due, Some(due), "Esc cancels");

    h.key(KeyCode::Char('w'));
    h.key(KeyCode::Enter); // empty input clears
    assert_eq!(h.app.store.lists[0].items[1].due, None);
    h.key(KeyCode::Char('u'));
    assert_eq!(h.app.store.lists[0].items[1].due, Some(due), "undoable");
}

#[test]
fn due_prompt_opens_on_its_own_row_when_scrolled_and_survives_a_bad_click_and_tiny_screens() {
    let names = many(40);
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    h.key(KeyCode::Char('G'));
    h.key(KeyCode::Char('w'));
    h.type_str("nonsense");
    assert!(h.screen().contains("Due: nonsense"), "prompt is on screen");
    h.click(Target::Tab(1)); // click away with unreadable input
    assert!(h.app.edit.is_none());
    assert!(h.app.store.lists[0].items.iter().all(|t| t.due.is_none()));
    assert!(h.screen().contains("not understood"), "says why it dropped");

    let mut small = harness(&["a"]);
    small.term = Terminal::new(TestBackend::new(30, 9)).unwrap();
    small.key(KeyCode::Char('w'));
    small.type_str("tomorrow 9am");
    assert!(small.screen().contains("Due:"));
}

#[test]
fn due_dates_show_dim_on_the_row_toggle_view_and_mark_overdue() {
    let now = chrono::Utc::now().timestamp();
    let mut h = harness(&["soon", "late", "late but done", "none"]);
    {
        let items = &mut h.app.store.lists[0].items;
        items[0].due = Some(now + 3 * 86_400 + 600);
        items[1].due = Some(now - 2 * 86_400);
        items[2].due = Some(now - 2 * 86_400);
        items[2].done = true;
    }
    h.draw();
    let screen = h.screen();
    let line = |name: &str| {
        screen
            .lines()
            .find(|l| l.contains(name))
            .unwrap()
            .to_string()
    };
    assert!(line("soon").contains("3d") && !line("soon").contains('!'));
    assert!(line("late ").contains("! 2d"), "overdue gets a red mark");
    assert!(
        !line("late but").contains('!'),
        "done todos are never overdue"
    );

    h.key(KeyCode::Char('T'));
    assert!(h.screen().contains("due dates: date"));
    let year = chrono::Local::now().format("%b").to_string();
    assert!(h.screen().contains(&year), "absolute view shows the month");
    h.key(KeyCode::Char('T'));
    assert!(h.screen().contains("3d"));

    let x = screen
        .lines()
        .find(|l| l.contains("soon"))
        .unwrap()
        .find("3d")
        .unwrap();
    let y = screen.lines().position(|l| l.contains("soon")).unwrap();
    let (x, y) = (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
    h.mouse(MouseEventKind::Down(MouseButton::Left), (x, y));
    h.mouse(MouseEventKind::Up(MouseButton::Left), (x, y));
    assert_eq!(
        h.app.sel, 0,
        "clicking the date acts like clicking the text"
    );

    h.term = Terminal::new(TestBackend::new(30, 9)).unwrap();
    h.draw(); // too narrow for text and date: the date is dropped, nothing panics
    assert!(!h.screen().contains("3d"), "the date yields to the text");
}

fn priority_of(h: &H, i: usize) -> Option<u8> {
    h.app.store.lists[h.app.list].items[i].priority
}

fn fg_at(h: &H, (x, y): (u16, u16)) -> ratatui::style::Color {
    h.term.backend().buffer()[(x, y)].fg
}

#[test]
fn clicking_the_flag_opens_the_picker_and_a_chip_sets_one_undo_step() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::PrioBtn(1));
    assert_eq!(h.app.prio_pick, Some(1));
    assert_eq!(h.app.sel, 1, "the clicked row is selected");
    assert!(h.screen().contains("Priority:"), "{}", h.screen());
    h.click(Target::PrioPick(Some(2)));
    assert_eq!(h.app.prio_pick, None);
    assert_eq!(priority_of(&h, 1), Some(2));
    assert_eq!(priority_of(&h, 0), None);
    assert!(h.screen().contains(" P2 "), "{}", h.screen());
    h.key(KeyCode::Char('u'));
    assert_eq!(priority_of(&h, 1), None, "one undo step");
}

#[test]
fn the_picker_clears_closes_and_takes_keys() {
    let mut h = harness(&["a", "b"]);
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('5'));
    assert_eq!(priority_of(&h, 0), Some(5));
    // the none chip clears
    h.click(Target::PrioBtn(0));
    h.click(Target::PrioPick(None));
    assert_eq!(priority_of(&h, 0), None);
    // a click elsewhere closes without a change
    h.click(Target::PrioBtn(0));
    h.click(Target::Check(1));
    assert_eq!(h.app.prio_pick, None);
    assert!(
        !h.app.store.lists[0].items[1].done,
        "the click only closed it"
    );
    // right-click and the wheel close it too
    h.click(Target::PrioBtn(0));
    let p = h.at(Target::Text(0));
    h.mouse(MouseEventKind::Down(MouseButton::Right), p);
    assert_eq!(h.app.prio_pick, None);
    assert!(h.app.confirm.is_none(), "the right-click only closed it");
    h.click(Target::PrioBtn(0));
    h.mouse(MouseEventKind::ScrollDown, p);
    assert_eq!(h.app.prio_pick, None);
    // keys: `-` clears, digits above 7 close, ctrl+c still quits
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('1'));
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('9'));
    assert_eq!(priority_of(&h, 0), Some(1));
    h.key(KeyCode::Char('p'));
    h.key(KeyCode::Char('-'));
    assert_eq!(priority_of(&h, 0), None);
    h.key(KeyCode::Char('p'));
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(h.app.quit);
}

#[test]
fn the_picker_does_not_open_on_an_empty_list() {
    let mut h = harness(&[]);
    h.key(KeyCode::Char('p'));
    assert_eq!(h.app.prio_pick, None);
}

#[test]
fn the_priority_chip_is_colored_by_level_and_the_flag_is_dim() {
    let mut h = harness(&["a", "b", "c"]);
    for (i, level) in [(0, 0), (1, 4)] {
        h.app.store.set_priority(0, i, Some(level));
    }
    h.draw();
    let theme = h.app.cfg.theme;
    assert_eq!(fg_at(&h, h.at(Target::PrioBtn(0))), theme.priority[0]);
    assert_eq!(fg_at(&h, h.at(Target::PrioBtn(1))), theme.priority[4]);
    assert_ne!(theme.priority[0], theme.priority[4]);
    assert_eq!(fg_at(&h, h.at(Target::PrioBtn(2))), theme.dim, "unset flag");
}

#[test]
fn a_narrow_row_drops_the_priority_slot_and_keeps_its_text() {
    let mut h = harness(&["a todo"]);
    h.term = Terminal::new(TestBackend::new(30, 12)).unwrap();
    h.draw();
    assert!(h.app.hits.iter().all(|(_, t)| *t != Target::PrioBtn(0)));
    assert!(h.screen().contains("a todo"), "{}", h.screen());
    h.key(KeyCode::Char('p')); // the picker still works by key, in its compact form
    h.draw();
    h.click(Target::PrioPick(Some(7)));
    assert_eq!(priority_of(&h, 0), Some(7));
}

#[test]
fn a_double_click_on_the_flag_does_not_pick_a_chip() {
    let mut h = harness(&["a"]);
    h.term = Terminal::new(TestBackend::new(54, 12)).unwrap(); // the chips reach under the flag
    h.draw();
    let flag = h.at(Target::PrioBtn(0));
    h.mouse(MouseEventKind::Down(MouseButton::Left), flag);
    h.mouse(MouseEventKind::Up(MouseButton::Left), flag);
    assert_eq!(h.app.prio_pick, Some(0));
    // the second click lands where the picker drew a chip
    h.mouse(MouseEventKind::Down(MouseButton::Left), flag);
    h.mouse(MouseEventKind::Up(MouseButton::Left), flag);
    assert_eq!(priority_of(&h, 0), None, "no chip was chosen");
    assert_eq!(h.app.prio_pick, Some(0), "the picker stays open");
}

#[test]
fn a_picker_for_a_row_off_screen_is_not_drawn() {
    let items: Vec<String> = (0..40).map(|n| format!("todo {n}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    h.key(KeyCode::Char('p'));
    assert!(h.screen().contains("Priority:"), "{}", h.screen());
    h.app.view.offset = 20; // as if the row had scrolled away
    h.draw();
    assert!(!h.screen().contains("Priority:"), "{}", h.screen());
}

fn due_of(h: &H, i: usize) -> Option<i64> {
    h.app.store.lists[h.app.list].items[i].due
}

fn at_local(due: i64) -> chrono::DateTime<chrono::Local> {
    yayata::due::local(due).unwrap()
}

#[test]
fn the_clock_opens_the_due_prompt_and_a_preset_sets_it_in_one_undo_step() {
    use chrono::Timelike;
    let mut h = harness(&["a", "b"]);
    h.click(Target::DueBtn(1));
    assert!(matches!(
        h.app.edit.as_ref().map(|e| e.kind),
        Some(EditKind::Due(1))
    ));
    for label in ["Today", "Tomorrow", "Next week", "Clear"] {
        assert!(h.screen().contains(label), "{label}\n{}", h.screen());
    }
    h.click(Target::DuePreset(Preset::Tomorrow));
    assert!(h.app.edit.is_none());
    let due = at_local(due_of(&h, 1).unwrap());
    assert_eq!((due.hour(), due.minute()), (9, 0));
    let tomorrow = chrono::Local::now().date_naive() + chrono::Days::new(1);
    assert_eq!(due.date_naive(), tomorrow);
    assert_eq!(due_of(&h, 0), None);
    h.key(KeyCode::Char('u'));
    assert_eq!(due_of(&h, 1), None, "one undo step");
}

#[test]
fn presets_today_and_next_week_and_clear_work() {
    use chrono::{Datelike, Timelike, Weekday};
    let mut h = harness(&["a"]);
    h.click(Target::DueBtn(0));
    h.click(Target::DuePreset(Preset::Today));
    assert_eq!(at_local(due_of(&h, 0).unwrap()).hour(), 18);
    h.click(Target::DueBtn(0)); // now the label itself is the button
    h.click(Target::DuePreset(Preset::NextWeek));
    let due = at_local(due_of(&h, 0).unwrap());
    assert_eq!((due.weekday(), due.hour()), (Weekday::Mon, 9));
    h.click(Target::DueBtn(0));
    h.click(Target::DuePreset(Preset::Clear));
    assert_eq!(due_of(&h, 0), None);
    assert!(h.app.msg.as_ref().unwrap().text.contains("cleared"));
}

#[test]
fn an_untouched_due_prompt_closes_on_a_click_elsewhere_and_keeps_the_date() {
    let mut h = harness(&["a", "b"]);
    h.app
        .store
        .set_due(0, 0, Some(chrono::Utc::now().timestamp() + 3 * 86_400));
    let before = due_of(&h, 0);
    h.draw();
    h.click(Target::DueBtn(0));
    h.click(Target::Btn(Button::Theme)); // blur: blank must not clear the date
    assert!(h.app.edit.is_none());
    assert_eq!(due_of(&h, 0), before);
    // Enter on blank still clears, as `w` always did
    h.click(Target::DueBtn(0));
    h.key(KeyCode::Enter);
    assert_eq!(due_of(&h, 0), None);
}

#[test]
fn clicking_inside_the_due_prompt_keeps_it_open_and_typing_commits_on_blur() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::DueBtn(0));
    h.type_str("3d");
    h.click(Target::DuePrompt);
    assert!(h.app.edit.is_some(), "a click in the prompt is not a blur");
    h.click(Target::Btn(Button::Theme));
    assert!(due_of(&h, 0).is_some(), "typed text commits on blur");
}

#[test]
fn the_due_button_shows_the_date_and_is_one_target_with_the_clock() {
    let mut h = harness(&["a", "b"]);
    h.app.store.set_due(
        0,
        0,
        Some(chrono::Utc::now().timestamp() + 3 * 86_400 + 600),
    );
    h.draw();
    assert!(h.screen().contains("3d"), "{}", h.screen());
    h.click(Target::DueBtn(0));
    assert!(matches!(
        h.app.edit.as_ref().map(|e| e.kind),
        Some(EditKind::Due(0))
    ));
    h.key(KeyCode::Esc);
    h.click(Target::Text(0)); // the label is not the text: the text still selects
    assert!(h.app.edit.is_none());
}

#[test]
fn presets_go_above_the_prompt_on_the_last_line() {
    let items: Vec<String> = (0..30).map(|n| format!("todo {n}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    h.key(KeyCode::Char('G'));
    h.key(KeyCode::Char('w'));
    let prompt = h.at(Target::DuePrompt).1;
    let chips = h.at(Target::DuePreset(Preset::Today)).1;
    assert_eq!(
        chips + 1,
        prompt,
        "no room below the last line: the chips go above"
    );
    // the gaps of the chip line are not the hidden todo's buttons
    let gap = (h.at(Target::DuePreset(Preset::Clear)).0 + 20, chips);
    h.mouse(MouseEventKind::Down(MouseButton::Left), gap);
    assert!(h.app.edit.is_some() && h.app.confirm.is_none());
    h.click(Target::DuePreset(Preset::Today));
    assert!(due_of(&h, 29).is_some());
}

#[test]
fn a_blank_due_prompt_never_clears_the_date_on_quit_wheel_or_right_click() {
    let mut h = harness(&["a", "b"]);
    let due = chrono::Utc::now().timestamp() + 3 * 86_400;
    h.app.store.set_due(0, 0, Some(due));
    h.draw();
    for how in 0..3 {
        h.click(Target::DueBtn(0));
        match how {
            0 => {
                let p = h.at(Target::Tab(1));
                h.mouse(MouseEventKind::ScrollDown, p); // the wheel over the tabs commits edits
            }
            1 => {
                let p = h.at(Target::Check(1));
                h.mouse(MouseEventKind::Down(MouseButton::Right), p);
            }
            _ => {}
        }
        h.app
            .on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(h.app.quit, "{how}");
        h.app.quit = false;
        assert_eq!(h.app.store.lists[0].items[0].due, Some(due), "{how}");
        h.app.list = 0; // the tab wheel switched lists
        h.draw();
    }
}

fn names(h: &H) -> Vec<String> {
    h.texts()
}

#[test]
fn the_sort_pill_opens_a_menu_whose_rows_are_clickable() {
    let mut h = harness(&["pear", "apple", "fig"]);
    let sort = format!(" {} Sort ", h.app.cfg.icons.sort);
    let (rect, _) = *h
        .app
        .hits
        .iter()
        .find(|(_, t)| *t == Target::SortBtn)
        .unwrap();
    let cells: String = (rect.x..rect.right())
        .map(|x| h.term.backend().buffer()[(x, rect.y)].symbol().to_string())
        .collect();
    assert_eq!(cells, sort, "the hit rect sits on the pill");
    h.click(Target::SortBtn);
    assert!(h.app.sort_menu.is_some());
    h.click(Target::SortRow(1)); // Sort once by Name
    assert!(h.app.sort_menu.is_none());
    assert_eq!(names(&h), ["apple", "fig", "pear"]);
    assert!(h.app.store.locked(0).is_none(), "once does not lock");
    h.click(Target::SortBtn);
    let keep_name = 4 + 1; // Keep sorted by Name: after the four "once" rows
    h.click(Target::SortRow(keep_name));
    assert!(h.app.store.locked(0).is_some());
    let lock = h.app.cfg.icons.lock.clone();
    assert!(
        h.screen().contains(&format!("{lock} Name")),
        "{}",
        h.screen()
    );
    h.click(Target::SortBtn); // the lock pill opens the same menu, with Unlock last
    let unlock = SortRow::all(true).len() - 1;
    h.click(Target::SortRow(unlock));
    assert!(h.app.store.locked(0).is_none());
    assert!(!h.screen().contains(&lock), "{}", h.screen());
}

#[test]
fn the_sort_menu_follows_the_pointer_and_closes_on_an_outside_click() {
    let mut h = harness(&["b", "a"]);
    h.click(Target::SortBtn);
    let row = h.at(Target::SortRow(2));
    h.mouse(MouseEventKind::Moved, row);
    assert_eq!(
        h.app.sort_menu,
        Some(2),
        "the highlight follows the pointer"
    );
    // a click inside the popup that misses every row keeps it open
    let menu = h
        .app
        .hits
        .iter()
        .find(|(_, t)| *t == Target::SortMenu)
        .unwrap()
        .0;
    h.mouse(MouseEventKind::Down(MouseButton::Left), (menu.x, menu.y));
    assert_eq!(h.app.sort_menu, Some(2));
    // outside closes without sorting
    let outside = h.at(Target::Btn(Button::Help));
    h.mouse(MouseEventKind::Down(MouseButton::Left), outside);
    assert!(h.app.sort_menu.is_none());
    assert_eq!(names(&h), ["b", "a"]);
    assert!(!h.app.show_help, "the click only closed the menu");
}

#[test]
fn a_short_terminal_registers_only_the_menu_rows_that_fit() {
    let mut h = harness(&["a"]);
    h.term = Terminal::new(TestBackend::new(60, 9)).unwrap();
    h.draw();
    h.click(Target::SortBtn);
    let rows = h
        .app
        .hits
        .iter()
        .filter(|(_, t)| matches!(t, Target::SortRow(_)))
        .count();
    assert!(rows > 0 && rows < SortRow::all(false).len(), "{rows}");
}

#[test]
fn the_sort_pill_stays_clickable_with_a_long_list_name_in_a_narrow_terminal() {
    let mut h = harness(&["a"]);
    h.app.store.rename_list(0, "a very long list name indeed");
    h.term = Terminal::new(TestBackend::new(40, 12)).unwrap();
    h.draw();
    h.click(Target::SortBtn);
    assert!(h.app.sort_menu.is_some());
}

#[test]
fn the_due_view_pill_shows_only_with_a_due_date_and_toggles_countdown_and_date() {
    use yayata::config::DueView;
    let mut h = harness(&["a", "b"]);
    assert!(!h.screen().contains("countdown"), "no due date, no pill");
    assert!(h.app.hits.iter().all(|(_, t)| *t != Target::DueViewBtn));
    h.app.store.set_due(
        0,
        0,
        Some(chrono::Utc::now().timestamp() + 3 * 86_400 + 600),
    );
    h.draw();
    let due = h.app.cfg.icons.due.clone();
    assert!(
        h.screen().contains(&format!(" {due} countdown ")),
        "{}",
        h.screen()
    );
    assert!(h.screen().contains("3d"), "{}", h.screen());
    h.click(Target::DueViewBtn);
    assert_eq!(h.app.cfg.due_view, DueView::Date);
    assert!(
        h.screen().contains(&format!(" {due} date ")),
        "{}",
        h.screen()
    );
    assert!(
        !h.screen().contains("3d"),
        "the rows switched too\n{}",
        h.screen()
    );
    h.key(KeyCode::Char('T')); // the key and the pill are the same switch
    assert_eq!(h.app.cfg.due_view, DueView::Countdown);
    assert!(h.screen().contains("countdown"), "{}", h.screen());
    // both pills are separate targets that do not overlap
    let rect = |t| h.app.hits.iter().find(|(_, x)| *x == t).unwrap().0;
    let (a, b) = (rect(Target::DueViewBtn), rect(Target::SortBtn));
    assert!(a.right() <= b.x, "{a:?} {b:?}");
    h.click(Target::SortBtn);
    assert!(
        h.app.sort_menu.is_some(),
        "the sort pill still works beside it"
    );
}

#[test]
fn both_header_pills_stay_on_their_hit_rects_in_a_narrow_terminal() {
    let mut h = harness(&["a"]);
    h.app.store.set_due(
        0,
        0,
        Some(chrono::Utc::now().timestamp() + 3 * 86_400 + 600),
    );
    for width in [40, 34, 30] {
        h.term = Terminal::new(TestBackend::new(width, 12)).unwrap();
        h.draw();
        for (target, word) in [(Target::DueViewBtn, "countdown"), (Target::SortBtn, "Sort")] {
            let Some((rect, _)) = h.app.hits.iter().find(|(_, t)| *t == target).copied() else {
                continue; // cut off by the border: no target, nothing to misclick
            };
            let cells: String = (rect.x..rect.right())
                .map(|x| h.term.backend().buffer()[(x, rect.y)].symbol().to_string())
                .collect();
            assert!(cells.contains(word), "{width}: {target:?} {cells:?}");
        }
    }
}

fn menu_index(h: &H, entry: MenuEntry) -> usize {
    h.app
        .menu_entries()
        .iter()
        .position(|e| *e == entry)
        .unwrap()
}

fn pick(h: &mut H, entry: MenuEntry) {
    let i = menu_index(h, entry);
    h.click(Target::MenuItem(i));
}

#[test]
fn every_row_has_a_more_button_and_the_menu_moves_and_nests_todos() {
    let mut h = harness(&["a", "b", "c"]);
    let more = h.app.cfg.icons.more.clone();
    assert!(h.screen().matches(&more).count() >= 3, "{}", h.screen());
    h.click(Target::MoreBtn(1));
    assert!(h.screen().contains("Move to list"), "{}", h.screen());
    assert_eq!(h.app.sel, 0, "opening the menu does not move the selection");
    pick(&mut h, MenuEntry::Indent);
    assert!(h.app.row_menu.is_none());
    assert_eq!(h.app.store.lists[0].items[1].depth, 1, "b nested under a");
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::Outdent);
    assert_eq!(h.app.store.lists[0].items[1].depth, 0);
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::MoveUp);
    assert_eq!(h.texts(), ["b", "a", "c"]);
    h.click(Target::MoreBtn(0));
    pick(&mut h, MenuEntry::MoveDown);
    assert_eq!(h.texts(), ["a", "b", "c"]);
}

#[test]
fn the_menu_opens_priority_due_and_delete_for_its_row() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::Priority);
    assert_eq!(h.app.prio_pick, Some(1));
    h.key(KeyCode::Esc);
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::Due);
    assert!(matches!(
        h.app.edit.as_ref().map(|e| e.kind),
        Some(EditKind::Due(1))
    ));
    h.key(KeyCode::Esc);
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::Delete);
    assert_eq!(h.app.confirm, Some(Pending::Todo(1)));
}

#[test]
fn move_to_list_swaps_the_lines_for_the_other_lists_and_moves_the_todo() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::MoreBtn(0));
    pick(&mut h, MenuEntry::MoveTo);
    assert_eq!(h.app.menu_entries(), [MenuEntry::List(1)]);
    assert!(h.screen().contains("Work"), "{}", h.screen());
    h.click(Target::MenuItem(0));
    assert_eq!(h.texts(), ["b"]);
    assert_eq!(h.app.store.lists[1].items[0].text, "a");
    assert!(h.app.msg.as_ref().unwrap().text.contains("Work"));
    h.key(KeyCode::Char('u'));
    assert_eq!(h.texts(), ["a", "b"], "one undo step");
}

#[test]
fn right_click_opens_the_menu_and_it_closes_on_esc_outside_right_click_and_wheel() {
    let mut h = harness(&["a", "b"]);
    let text = h.at(Target::Text(0));
    h.mouse(MouseEventKind::Down(MouseButton::Right), text);
    assert!(h.app.row_menu.is_some());
    h.key(KeyCode::Esc);
    assert!(h.app.row_menu.is_none());
    h.mouse(MouseEventKind::Down(MouseButton::Right), text);
    let outside = h.at(Target::Btn(Button::Help));
    h.mouse(MouseEventKind::Down(MouseButton::Left), outside);
    assert!(h.app.row_menu.is_none() && !h.app.show_help);
    h.mouse(MouseEventKind::Down(MouseButton::Right), text);
    let menu = h
        .app
        .hits
        .iter()
        .find(|(_, t)| *t == Target::MenuPopup)
        .unwrap()
        .0;
    h.mouse(MouseEventKind::Down(MouseButton::Left), (menu.x, menu.y));
    assert!(
        h.app.row_menu.is_some(),
        "a click on the popup frame keeps it"
    );
    h.mouse(MouseEventKind::Down(MouseButton::Right), text);
    assert!(h.app.row_menu.is_none(), "right-click closes");
    h.mouse(MouseEventKind::Down(MouseButton::Right), text);
    h.mouse(MouseEventKind::ScrollDown, text);
    assert!(h.app.row_menu.is_none(), "the wheel closes");
}

#[test]
fn the_menu_highlight_follows_the_pointer_and_takes_keys() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::MoreBtn(0));
    let p = h.at(Target::MenuItem(2));
    h.mouse(MouseEventKind::Moved, p);
    assert_eq!(h.app.row_menu.as_ref().unwrap().at, 2);
    h.key(KeyCode::Char('k'));
    h.key(KeyCode::Up);
    h.key(KeyCode::Up);
    assert_eq!(h.app.row_menu.as_ref().unwrap().at, 0);
    h.key(KeyCode::Char('j'));
    h.key(KeyCode::Down);
    h.key(KeyCode::Char('x')); // other keys do nothing
    assert_eq!(h.app.row_menu.as_ref().unwrap().at, 2);
    h.key(KeyCode::Char('q'));
    assert!(h.app.row_menu.is_none());
    h.click(Target::MoreBtn(0));
    for _ in 0..4 {
        h.key(KeyCode::Down);
    }
    h.key(KeyCode::Enter); // Move to list
    assert!(h.app.row_menu.as_ref().unwrap().lists);
    h.app
        .on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(h.app.quit);
}

#[test]
fn the_menu_has_no_move_to_list_with_one_list_and_a_locked_list_refuses_moves() {
    let mut h = harness(&["b", "a"]);
    h.app.store.delete_list(1);
    h.draw();
    h.click(Target::MoreBtn(0));
    assert!(!h.app.menu_entries().contains(&MenuEntry::MoveTo));
    h.key(KeyCode::Esc);
    h.app.store.sort_list(0, yayata::model::SortKey::Name, true);
    h.draw();
    h.click(Target::MoreBtn(0));
    pick(&mut h, MenuEntry::MoveDown);
    assert!(h.app.msg.as_ref().unwrap().text.contains("kept sorted"));
}

#[test]
fn the_menu_opens_above_the_pointer_near_the_bottom_and_stays_on_screen() {
    let items: Vec<String> = (0..40).map(|n| format!("todo {n}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness(&refs);
    h.key(KeyCode::Char('G'));
    let more = h.at(Target::MoreBtn(39));
    h.click(Target::MoreBtn(39));
    let menu = h
        .app
        .hits
        .iter()
        .find(|(_, t)| *t == Target::MenuPopup)
        .unwrap()
        .0;
    assert!(menu.bottom() <= more.1 + 1, "{menu:?} above row {}", more.1);
    assert!(menu.right() <= 90 && menu.y < more.1);
}

#[test]
fn cancelling_after_the_menu_keeps_the_selection_and_a_paste_or_narrow_row_is_safe() {
    let mut h = harness(&["a", "b"]);
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::Delete);
    h.key(KeyCode::Esc); // cancel the delete prompt
    assert_eq!(
        h.app.sel, 0,
        "delete then cancel does not move the selection"
    );
    h.click(Target::MoreBtn(1));
    pick(&mut h, MenuEntry::MoveTo);
    h.key(KeyCode::Esc);
    assert_eq!(h.app.sel, 0, "nor does move-to then Esc");
    h.click(Target::MoreBtn(1));
    h.app
        .on_event(ratatui::crossterm::event::Event::Paste("x".into()));
    assert!(h.app.row_menu.is_none(), "a paste closes it");
    h.term = Terminal::new(TestBackend::new(30, 9)).unwrap();
    h.draw();
    h.click(Target::MoreBtn(0));
    assert!(h.screen().contains("Indent"), "{}", h.screen());
}

#[test]
fn help_lists_the_new_mouse_controls_first_and_the_footer_names_the_icons() {
    let mut h = harness(&["a"]);
    h.term = Terminal::new(TestBackend::new(110, 40)).unwrap();
    h.draw();
    for text in [
        "pick the priority",
        "set the due date",
        "row menu",
        "sort menu",
    ] {
        assert!(!h.screen().contains(text), "{text} only in help");
    }
    h.click(Target::Btn(Button::Help));
    let screen = h.screen();
    for text in [
        "pick the priority",
        "set the due date",
        "row menu",
        "sort menu",
    ] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
    assert!(
        screen.find("pick the priority") < screen.find("move down"),
        "the mouse section comes before the keys"
    );
    h.key(KeyCode::Esc);
    let icons = &h.app.cfg.icons;
    assert!(
        h.screen().contains(&format!("{} priority", icons.priority)),
        "{}",
        h.screen()
    );
}

// ---- spacing between todos ----

fn spaced_harness(cfg: &str) -> H {
    let mut h = harness_cfg(&["a", "b", "c"], Config::from_toml(cfg).unwrap());
    h.app.store.lists[0].items[1].depth = 1;
    h.draw();
    h
}

fn y_of(h: &H, i: usize) -> u16 {
    h.at(Target::Text(i)).1
}

#[test]
fn default_spacing_puts_a_blank_row_between_top_level_todos_only() {
    let mut h = harness_cfg(&["a", "b", "c", "d"], Config::default());
    h.app.store.lists[0].items[1].depth = 1;
    h.app.store.lists[0].items[2].depth = 1;
    h.draw();
    let y: Vec<u16> = (0..4).map(|i| y_of(&h, i)).collect();
    assert_eq!(y[1], y[0] + 1, "child right under its parent");
    assert_eq!(y[2], y[1] + 1, "nested siblings stay tight");
    assert_eq!(
        y[3],
        y[2] + 2,
        "one blank row before the next top-level todo"
    );
}

#[test]
fn spacing_keys_move_rows_and_clicks_still_hit_the_right_todo() {
    let mut h = spaced_harness("[layout]\nsibling_gap = 2\nnest_gap = 1");
    let y: Vec<u16> = (0..3).map(|i| y_of(&h, i)).collect();
    assert_eq!(y[1], y[0] + 2, "nest_gap before the child");
    assert_eq!(y[2], y[1] + 3, "sibling_gap before the next top-level todo");
    let x = h.at(Target::Text(2)).0;
    h.mouse(MouseEventKind::Down(MouseButton::Left), (x, y[2]));
    assert_eq!(h.app.sel, 2);
    h.mouse(MouseEventKind::Down(MouseButton::Left), (x, y[1] + 1));
    assert_eq!(h.app.sel, 2, "a click on a blank row selects nothing");
    h.mouse(MouseEventKind::Down(MouseButton::Left), (x, y[1]));
    assert_eq!(h.app.sel, 1);
}

#[test]
fn spacing_scrolls_by_screen_lines() {
    let items: Vec<String> = (0..30).map(|i| format!("item {i}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let mut h = harness_cfg(
        &refs,
        Config::from_toml("[layout]\nsibling_gap = 2").unwrap(),
    );
    let height = usize::from(h.app.view.rows.height);
    let on_screen = (0..30)
        .filter(|&i| h.app.hits.iter().any(|(_, t)| *t == Target::Text(i)))
        .count();
    assert_eq!(on_screen, height.div_ceil(3));
    let p = h.at(Target::Text(0));
    for _ in 0..40 {
        h.mouse(MouseEventKind::ScrollDown, p);
    }
    assert!(
        h.app.hits.iter().any(|(_, t)| *t == Target::AddRow),
        "add row reachable"
    );
    assert_eq!(
        h.app.view.line_of(30).map(usize::from),
        Some(height - 1),
        "add row sits at the bottom"
    );
}

#[test]
fn a_dragged_todo_keeps_its_line_when_the_drag_changes_its_depth() {
    let mut h = harness_cfg(&["a", "b", "c"], Config::default());
    h.app.store.lists[0].items[1].depth = 1;
    h.draw();
    let from = h.at(Target::Handle(2));
    let y = from.1;
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    for dx in [4, 8, 8] {
        h.mouse(MouseEventKind::Drag(MouseButton::Left), (from.0 + dx, y));
    }
    assert!(
        h.app.store.lists[0].items[2].depth > 1,
        "the drag nested it"
    );
    assert_eq!(
        h.at(Target::Handle(2)).1,
        y,
        "same line while its depth changed"
    );
    h.mouse(MouseEventKind::Drag(MouseButton::Left), (from.0, y));
    assert_eq!(h.at(Target::Handle(2)).1, y, "and when it comes back");
}

#[test]
fn a_gap_taller_than_the_viewport_shows_one_row_at_a_time_and_clicks_land() {
    let cfg = Config::from_toml("[layout]\nsibling_gap = 500").unwrap();
    assert_eq!(cfg.layout.sibling_gap, 20);
    let mut h = harness_cfg(&["a", "b", "c"], cfg);
    h.term = Terminal::new(TestBackend::new(90, 10)).unwrap();
    h.draw();
    for want in 0..3 {
        let on_screen: Vec<usize> = (0..3)
            .filter(|&i| h.app.hits.iter().any(|(_, t)| *t == Target::Text(i)))
            .collect();
        assert_eq!(on_screen, [want], "one row at a time");
        let p = h.at(Target::Text(want));
        h.mouse(MouseEventKind::Down(MouseButton::Left), p);
        assert_eq!(h.app.sel, want, "click lands on the visible row");
        h.key(KeyCode::Char('j'));
    }
}

// ---- separator line ----

fn line_rows(h: &H) -> Vec<u16> {
    let line = h.app.cfg.theme.separator(
        h.app.cfg.layout.separator_opacity,
        yayata::config::truecolor(),
    );
    let buf = h.term.backend().buffer();
    (0..buf.area.height)
        .filter(|&y| {
            (0..buf.area.width).any(|x| buf[(x, y)].symbol() == "─" && buf[(x, y)].fg == line)
        })
        .collect()
}

#[test]
fn a_line_fills_the_blank_row_between_top_level_todos_only() {
    let mut h = harness_cfg(&["a", "b", "c", "d"], Config::default());
    h.app.store.lists[0].items[1].depth = 1;
    h.app.store.lists[0].items[2].depth = 1;
    h.draw();
    let y: Vec<u16> = (0..4).map(|i| y_of(&h, i)).collect();
    assert_eq!(
        line_rows(&h),
        [y[2] + 1],
        "one line, before the second top-level todo"
    );
    let tui = h.app.hits.at(40, y[2] + 1);
    assert_eq!(tui, None, "the line is not clickable");
    h.mouse(MouseEventKind::Down(MouseButton::Left), (40, y[2] + 1));
    assert_eq!(h.app.sel, 0, "a click on the line selects nothing");
}

#[test]
fn separator_none_and_nest_gap_rows_stay_blank() {
    let mut h = harness_cfg(
        &["a", "b", "c"],
        Config::from_toml("[layout]\nseparator = 'none'").unwrap(),
    );
    assert_eq!(line_rows(&h), Vec::<u16>::new());
    h.app.cfg = Config::from_toml("[layout]\nnest_gap = 2\nsibling_gap = 0").unwrap();
    h.app.store.lists[0].items[1].depth = 1;
    h.draw();
    assert_eq!(
        line_rows(&h),
        Vec::<u16>::new(),
        "nested gap rows have no line"
    );
}

#[test]
fn the_line_sits_in_the_middle_of_a_taller_gap_and_scrolls_with_the_rows() {
    let mut h = harness_cfg(
        &["a", "b", "c"],
        Config::from_toml("[layout]\nsibling_gap = 3").unwrap(),
    );
    let (ya, yb) = (y_of(&h, 0), y_of(&h, 1));
    assert!(line_rows(&h).contains(&(yb - 2)), "middle of 3 blank rows");
    assert_eq!(yb - ya, 4);
    h.term = Terminal::new(TestBackend::new(90, 13)).unwrap();
    h.app.view.offset = 1;
    h.draw();
    assert_eq!(h.app.view.offset, 1);
    assert_eq!(y_of(&h, 1), h.app.view.rows.y, "row 1 is first");
    assert_eq!(
        line_rows(&h),
        [y_of(&h, 2) - 2],
        "no line above the first shown row"
    );
}

#[test]
fn every_theme_draws_its_own_separator_color() {
    for name in yayata::config::THEMES {
        let mut h = harness_cfg(
            &["a", "b"],
            Config::from_toml(&format!("theme = '{name}'")).unwrap(),
        );
        h.draw();
        assert_eq!(line_rows(&h).len(), 1, "{name}");
    }
}

#[test]
fn the_lifted_todo_keeps_its_line_while_a_drag_nests_it() {
    let mut h = harness_cfg(&["a", "b", "c"], Config::default());
    h.draw();
    let from = h.at(Target::Handle(2));
    h.mouse(MouseEventKind::Down(MouseButton::Left), from);
    for dx in [4, 8, 8] {
        h.mouse(
            MouseEventKind::Drag(MouseButton::Left),
            (from.0 + dx, from.1),
        );
    }
    assert!(
        h.app.store.lists[0].items[2].depth > 0,
        "nested by the drag"
    );
    assert_eq!(
        line_rows(&h),
        [y_of(&h, 1) - 1, y_of(&h, 2) - 1],
        "lines stay where the start depth put them"
    );
}

#[test]
fn separator_opacity_sets_the_line_color() {
    let cfg = Config::from_toml("[layout]\nseparator_opacity = 100").unwrap();
    let mut h = harness_cfg(&["a", "b"], cfg);
    h.draw();
    assert_eq!(line_rows(&h).len(), 1);
    let buf = h.term.backend().buffer();
    let y = line_rows(&h)[0];
    assert_eq!(
        buf[(10, y)].fg,
        h.app.cfg.theme.separator(100, yayata::config::truecolor())
    );
}
