//! The agent command line, run in-process against a temp data file.
use clap::Parser;
use yayata::{
    cli::{self, Cli},
    model::Store,
};

struct Sandbox {
    dir: std::path::PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("yayata-agent-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Sandbox { dir }
    }
    fn data(&self) -> std::path::PathBuf {
        self.dir.join("todos.json")
    }
    /// Run `yayata <args>`; stdout on success, the error text on failure.
    fn run(&self, args: &str) -> Result<String, String> {
        let words = std::iter::once("yayata").chain(args.split_whitespace());
        let cli = Cli::try_parse_from(words).map_err(|e| e.to_string())?;
        let env = cli::Env {
            data: &self.data(),
            home: Some(self.dir.join("home")),
            json: cli.json,
        };
        let mut out = vec![];
        cli::run(&cli.command.unwrap(), &env, &mut out).map_err(|e| format!("{e:#}"))?;
        Ok(String::from_utf8(out).unwrap())
    }
    fn ok(&self, args: &str) -> String {
        self.run(args).unwrap_or_else(|e| panic!("{args}: {e}"))
    }
    fn json(&self, args: &str) -> serde_json::Value {
        serde_json::from_str(&self.ok(&format!("--json {args}"))).unwrap()
    }
    /// "text:depth" for every todo of the first list.
    fn shape(&self) -> Vec<String> {
        let store = Store::load(&self.data()).unwrap();
        store.lists[0]
            .items
            .iter()
            .map(|t| format!("{}:{}", t.text, t.depth))
            .collect()
    }
}

#[test]
fn lists_can_be_added_renamed_moved_and_deleted() {
    let s = Sandbox::new("lists");
    assert!(
        s.ok("list ls").contains("Inbox"),
        "an empty store shows the default list"
    );
    s.ok("list add Work");
    s.ok("list add Home");
    s.ok("list rename work Office");
    s.ok("list move Home 1");
    let v = s.json("list ls");
    let names: Vec<_> = v["lists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Home", "Inbox", "Office"]);
    s.ok("list rm 3");
    assert_eq!(s.json("list ls")["lists"].as_array().unwrap().len(), 2);
    assert!(
        s.run("list rm nope")
            .unwrap_err()
            .contains("no list \"nope\"")
    );
    assert!(
        s.run("list move Home 9")
            .unwrap_err()
            .contains("position must be 1 to 2")
    );
    s.ok("list rm Home");
    assert!(s.run("list rm Inbox").unwrap_err().contains("last list"));
    assert!(
        s.run("list rename Inbox").is_err(),
        "usage errors are errors"
    );
}

#[test]
fn todos_are_added_checked_edited_and_listed_by_stable_id() {
    let s = Sandbox::new("todos");
    let added = s.json("todo add Buy-milk");
    assert_eq!(added["todo"]["id"], 1);
    s.ok("todo add Eggs");
    s.ok("list add Later");
    s.ok("todo add Nap --list later");
    s.ok("todo done 1 3");
    s.ok("todo edit 2 Oat-milk");
    let open = s.json("todo ls --open");
    assert_eq!(open["todos"].as_array().unwrap().len(), 1);
    assert_eq!(open["todos"][0]["text"], "Oat-milk");
    let later = s.json("todo ls --list Later");
    assert_eq!(later["todos"][0]["id"], 3);
    assert_eq!(later["todos"][0]["done"], true);
    s.ok("todo undone 3");
    let human = s.ok("todo ls");
    assert!(
        human.contains("# Inbox") && human.contains("[x] Buy-milk") && human.contains("# Later"),
        "{human}"
    );
    s.ok("todo rm 1 2");
    assert_eq!(s.shape(), Vec::<String>::new());
    assert!(
        s.run("todo done 99")
            .unwrap_err()
            .contains("no todo with id 99")
    );
    assert!(s.run("todo done 3 99").is_err());
    assert!(
        Store::load(&s.data()).unwrap().lists[1].items[0].text == "Nap",
        "a command with one bad id changes nothing"
    );
}

#[test]
fn priority_is_set_shown_and_cleared() {
    let s = Sandbox::new("prio");
    s.ok("todo add a");
    s.ok("todo priority 1 P2");
    assert_eq!(s.json("todo ls")["todos"][0]["priority"], 2);
    assert!(s.ok("todo ls").contains("a P2"));
    s.ok("todo priority 1 none");
    assert!(s.json("todo ls")["todos"][0]["priority"].is_null());
    assert!(s.run("todo priority 1 9").is_err());
    assert!(s.run("todo priority 1 PP3").is_err());
    assert!(s.run("todo priority 1 +3").is_err());
}

fn store_sort(s: &Sandbox, key: yayata::model::SortKey) {
    let mut store = yayata::model::Store::load(&s.data()).unwrap();
    store.sort_list(0, key, true);
    store.save(&s.data()).unwrap();
}

#[test]
fn a_kept_sorted_list_refuses_manual_moves_and_sorts_new_todos() {
    use yayata::model::{SortKey, Store};
    let s = Sandbox::new("locked");
    for t in ["b", "d", "a"] {
        s.ok(&format!("todo add {t}"));
    }
    let mut store = Store::load(&s.data()).unwrap();
    store.sort_list(0, SortKey::Name, true);
    store.save(&s.data()).unwrap();
    s.ok("todo add c");
    store_sort(&s, SortKey::Status);
    s.ok("todo done 3 1 2"); // ids a=3 b=1 d=2: each reorders the list, none may be skipped
    assert!(
        s.json("todo ls")["todos"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["done"] == (t["text"] != "c"))
    );
    s.ok("todo undone 3 1 2");
    store_sort(&s, SortKey::Name);
    s.ok("todo add kid --under 1"); // under "b" (id 1)
    assert_eq!(s.shape(), ["a:0", "b:0", "kid:1", "c:0", "d:0"]);
    assert_eq!(s.json("list ls")["lists"][0]["sorted_by"], "Name");
    for cmd in ["todo move 1 --after 4", "todo indent 3", "todo outdent 5"] {
        assert!(
            s.run(cmd).unwrap_err().contains("kept sorted by Name"),
            "{cmd}"
        );
    }
    assert_eq!(s.shape(), ["a:0", "b:0", "kid:1", "c:0", "d:0"]);
}

#[test]
fn nesting_moves_and_indent_work_on_ids_and_keep_children_together() {
    let s = Sandbox::new("nest");
    for t in ["plan", "a", "b", "c"] {
        s.ok(&format!("todo add {t}"));
    }
    s.ok("todo add step1 --under 1");
    s.ok("todo add step2 --under 1");
    assert_eq!(
        s.shape(),
        ["plan:0", "step1:1", "step2:1", "a:0", "b:0", "c:0"]
    );
    assert_eq!(s.json("todo ls")["todos"][1]["parent"], 1);
    // ids: plan 1, a 2, b 3, c 4, step1 5, step2 6
    s.ok("todo move 3 --before 5");
    assert_eq!(
        s.shape(),
        ["plan:0", "b:1", "step1:1", "step2:1", "a:0", "c:0"]
    );
    s.ok("todo move 1 --after 4"); // the parent takes its children along
    assert_eq!(
        s.shape(),
        ["a:0", "c:0", "plan:0", "b:1", "step1:1", "step2:1"]
    );
    s.ok("todo indent 4");
    assert_eq!(s.shape()[..2], ["a:0", "c:1"]);
    s.ok("todo outdent 4");
    assert_eq!(s.shape()[..2], ["a:0", "c:0"]);
    assert!(
        s.run("todo move 1 --under 5")
            .unwrap_err()
            .contains("into itself")
    );
    assert!(s.run("todo outdent 4").unwrap_err().contains("top level"));
    assert!(
        s.run("todo indent 2")
            .unwrap_err()
            .contains("nothing above")
    );
    s.ok("list add Other");
    s.ok("todo move 1 --list Other");
    let other = s.json("todo ls --list Other");
    let depths: Vec<_> = other["todos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["depth"].as_u64().unwrap())
        .collect();
    assert_eq!(depths, [0, 1, 1, 1], "the parent took its children along");
    assert!(
        s.run("todo move 1 --list Other")
            .unwrap_err()
            .contains("already")
    );
    assert!(s.run("todo add x --under 99").is_err());
    assert!(s.run("todo move 2").is_err(), "needs a place");
}

#[test]
fn moving_between_lists_by_before_is_refused_and_blank_text_is_too() {
    let s = Sandbox::new("errs");
    s.ok("list add Other");
    s.ok("todo add one");
    s.ok("todo add two --list Other");
    assert!(
        s.run("todo move 1 --before 2")
            .unwrap_err()
            .contains("another list")
    );
    assert!(s.run("todo edit 1 ").is_err());
    assert!(s.run("todo add").is_err());
    assert!(s.run("list add").is_err());
}

#[test]
fn skill_install_writes_the_skill_to_both_default_places_or_one_dir() {
    let s = Sandbox::new("skill");
    let out = s.ok("skill install");
    assert!(
        out.contains(".claude/skills/yayata/SKILL.md")
            && out.contains(".agents/skills/yayata/SKILL.md"),
        "{out}"
    );
    let text = std::fs::read_to_string(s.dir.join("home/.agents/skills/yayata/SKILL.md")).unwrap();
    assert!(text.starts_with("---\nname: yayata\n"));
    let dir = s.dir.join("custom");
    let json = s.json(&format!("skill install --dir {}", dir.display()));
    assert_eq!(json["installed"].as_array().unwrap().len(), 1);
    assert!(dir.join("yayata/SKILL.md").exists());
    let no_home = cli::Env {
        data: &s.data(),
        home: None,
        json: false,
    };
    let cmd = Cli::try_parse_from(["yayata", "skill", "install"])
        .unwrap()
        .command
        .unwrap();
    assert!(
        cli::run(&cmd, &no_home, &mut vec![])
            .unwrap_err()
            .to_string()
            .contains("--dir")
    );
}

#[test]
fn rm_with_a_repeated_id_deletes_it_once_and_counts_what_went() {
    let s = Sandbox::new("rmdup");
    for t in ["a", "b", "c", "d"] {
        s.ok(&format!("todo add {t}"));
    }
    let out = s.ok("todo rm 2 2");
    assert_eq!(out.trim(), "deleted 1");
    assert_eq!(s.shape(), ["a:0", "c:0", "d:0"]);
    let json = s.json("todo rm 3 3 4");
    assert_eq!(json["deleted"], serde_json::json!([3, 4]));
    s.ok("todo add parent");
    s.ok("todo add kid --under 5");
    assert_eq!(s.ok("todo rm 5").trim(), "deleted 2", "children count too");
}

#[test]
fn ids_are_never_reused_even_after_the_highest_is_deleted() {
    let s = Sandbox::new("ids");
    s.ok("todo add a");
    s.ok("todo add b");
    s.ok("todo rm 2");
    let json = s.json("todo add c");
    assert_eq!(json["todo"]["id"], 3);
    assert!(s.run("todo done 2").is_err(), "the old id stays dead");
}

#[test]
fn a_name_that_matches_two_lists_is_refused_unless_the_case_is_exact() {
    let s = Sandbox::new("dup-lists");
    s.ok("list add Work");
    s.ok("list add work");
    assert!(s.run("list rm WORK").unwrap_err().contains("several"));
    s.ok("list rm work");
    assert_eq!(s.json("list ls")["lists"].as_array().unwrap().len(), 2);
}

#[test]
fn skill_install_says_when_it_replaces_a_different_file() {
    let s = Sandbox::new("skill2");
    let dir = s.dir.join("d");
    let cmd = format!("skill install --dir {}", dir.display());
    assert!(s.ok(&cmd).contains("installed"));
    assert!(s.ok(&cmd).contains("unchanged"));
    std::fs::write(dir.join("yayata/SKILL.md"), "mine").unwrap();
    assert!(s.ok(&cmd).contains("replaced"));
}
