use super::*;

fn ty<'a>(id: &'a str, label: &'a str, plugin: &'a str) -> TypeInfo<'a> {
    TypeInfo { id, label, plugin }
}

fn entry<'a>(table: &'a Table, name: &str) -> &'a Entry {
    table
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no /{name}"))
}

fn type_id(e: &Entry) -> &str {
    match &e.target {
        Target::Type { type_id, .. } => type_id,
        Target::Todo => "todo",
    }
}

fn names(table: &Table) -> Vec<&str> {
    table.entries.iter().map(|e| e.name.as_str()).collect()
}

/// The set of types the repo ships today.
fn shipped() -> Vec<TypeInfo<'static>> {
    vec![
        ty("core/event", "Event", "core"),
        ty("core/block", "Task block", "core"),
        ty("core-sleep/night", "Sleep", "core-sleep"),
        ty("running/run", "Run", "running"),
        ty("climbing/session", "Climbing session", "climbing"),
        ty("geometry-dash/practice", "GD session", "geometry-dash"),
        ty("sample/task", "Sample task", "sample"),
    ]
}

#[test]
fn slash_table_names_types_by_label_word_then_local_id() {
    let keywords = [PluginKeywords {
        plugin: "sample",
        keywords: &["sample"],
        parse: true,
    }];
    let t = table(&shipped(), &keywords);
    assert_eq!(
        names(&t),
        ["event", "block", "todo", "sleep", "run", "climbing", "gd", "sample"]
    );
    // The built-ins stand in for the manifest's own entries.
    assert_eq!(
        entry(&t, "event").target,
        Target::Type {
            type_id: "core/event".into(),
            plugin: "core".into()
        }
    );
    assert_eq!(entry(&t, "block").aliases, ["task"]);
    assert_eq!(entry(&t, "todo").target, Target::Todo);

    // The design's table: aliases are the local and the full id.
    assert_eq!(type_id(entry(&t, "sleep")), "core-sleep/night");
    assert_eq!(entry(&t, "sleep").aliases, ["night", "core-sleep/night"]);
    assert_eq!(
        entry(&t, "run").aliases,
        ["running/run"],
        "own name left out"
    );
    assert_eq!(
        entry(&t, "climbing").aliases,
        ["session", "climbing/session"]
    );
    assert_eq!(
        entry(&t, "gd").aliases,
        ["practice", "geometry-dash/practice"]
    );
    // `task` is reserved, so the sample's local id is not an alias.
    assert_eq!(entry(&t, "sample").aliases, ["sample/task"]);
    assert!(entry(&t, "sample").parse);
    assert!(!entry(&t, "sleep").parse);
    assert_eq!(entry(&t, "sample").keywords, Vec::<String>::new());
    assert_eq!(entry(&t, "gd").label, "GD session");
    assert!(t.dropped_keywords.is_empty());

    // The local id is the name when the label word is taken (here by `event`
    // from the built-in) and the id has more to say.
    let other = table(&[ty("p/yoga", "Event", "p")], &[]);
    assert_eq!(names(&other)[3..], ["yoga"]);
    assert_eq!(entry(&other, "yoga").aliases, ["p/yoga"]);

    // Lookup is by any name.
    assert_eq!(t.find("night").map(|e| e.name.as_str()), Some("sleep"));
    assert_eq!(t.find("task").map(|e| e.name.as_str()), Some("block"));
    assert_eq!(t.find("slee"), None);
}

#[test]
fn slash_table_falls_back_from_label_word_to_local_id_hyphen_label_and_full_id() {
    // Two types want the first word "sleep": neither gets it.
    let types = [
        ty("a/night", "Sleep night", "a"),
        ty("b/nap", "Sleep nap", "b"),
    ];
    let t = table(&types, &[]);
    assert_eq!(names(&t)[3..], ["night", "nap"]);

    // A reserved local id falls through to the hyphenated label.
    let types = [
        ty("a/log", "Sleep log", "a"),
        ty("b/rest", "Sleep rest", "b"),
    ];
    let t = table(&types, &[]);
    assert_eq!(names(&t)[3..], ["sleep-log", "rest"]);

    // The full id always works as the last candidate.
    let types = [ty("a/go", "Go", "a")];
    let t = table(&types, &[]);
    assert_eq!(names(&t)[3..], ["a/go"]);

    // Label words are ASCII letters and digits, lower case.
    let types = [ty("a/x", "5K Run!", "a")];
    assert_eq!(names(&table(&types, &[]))[3..], ["5k"]);
    // No usable first word: the local id.
    let types = [ty("a/yoga", "Éé", "a")];
    assert_eq!(names(&table(&types, &[]))[3..], ["yoga"]);
}

#[test]
fn slash_table_primary_names_do_not_depend_on_the_order() {
    // "run" is A's label word and B's local id; the label word round comes
    // first, so B takes its hyphenated label instead of colliding.
    let a = ty("a/x", "Run", "a");
    let b = ty("b/run", "Jog fast", "b");
    for types in [[a, b], [b, a]] {
        let t = table(&types, &[]);
        let run = t.find("run").expect("run");
        assert_eq!(type_id(run), "a/x");
        let other = t
            .entries
            .iter()
            .find(|e| type_id(e) == "b/run")
            .map(|e| e.name.as_str());
        assert_eq!(other, Some("jog"));
    }
}

#[test]
fn slash_table_reserved_names_beat_plugins() {
    let types = [
        ty("p/event", "Event", "p"),
        ty("p/note", "Note", "p"),
        ty("q/todo", "Todo list", "q"),
        ty("q/task", "Task", "q"),
        ty("r/help", "Help", "r"),
    ];
    let t = table(&types, &[]);
    // Built-ins keep their names and targets.
    assert_eq!(type_id(entry(&t, "event")), "core/event");
    assert_eq!(entry(&t, "todo").target, Target::Todo);
    assert_eq!(type_id(entry(&t, "block")), "core/block");
    // The plugins' types took other candidates.
    assert_eq!(
        names(&t)[3..],
        ["p/event", "p/note", "todo-list", "q/task", "r/help"]
    );
    for reserved in RESERVED_LATER {
        assert_eq!(t.find(reserved), None, "{reserved} is not a command yet");
    }

    // A reserved parse keyword is dropped and reported.
    let keywords = [PluginKeywords {
        plugin: "p",
        keywords: &["go", "task", "Event", "fine"],
        parse: true,
    }];
    let t = table(&types, &keywords);
    let dropped: Vec<(&str, DropReason)> = t
        .dropped_keywords
        .iter()
        .map(|d| (d.word.as_str(), d.reason))
        .collect();
    assert_eq!(
        dropped,
        [
            ("go", DropReason::Reserved),
            ("task", DropReason::Reserved),
            ("event", DropReason::Reserved)
        ]
    );
    assert_eq!(t.dropped_keywords[0].plugin, "p");
    assert_eq!(
        t.dropped_keywords[0].message(),
        "parse keyword \"go\" is a reserved command name and was not used"
    );
    assert_eq!(entry(&t, "p/event").keywords, ["fine"]);
    assert_eq!(t.find("go"), None);
}

#[test]
fn slash_table_drops_contested_words_for_both() {
    // Aliases: both types have the local id `session`.
    let types = [ty("a/session", "Alpha", "a"), ty("b/session", "Beta", "b")];
    let t = table(&types, &[]);
    assert_eq!(names(&t)[3..], ["alpha", "beta"]);
    assert_eq!(entry(&t, "alpha").aliases, ["a/session"]);
    assert_eq!(entry(&t, "beta").aliases, ["b/session"]);
    assert_eq!(t.find("session"), None, "dropped for both");

    // An alias that is another entry's primary name is dropped; the primary stays.
    let types = [ty("a/beta", "Alpha", "a"), ty("b/x", "Beta", "b")];
    let t = table(&types, &[]);
    assert_eq!(entry(&t, "alpha").aliases, ["a/beta"]);
    assert_eq!(type_id(t.find("beta").expect("beta")), "b/x");

    // Keywords listed by two plugins are dropped for both ...
    let types = [ty("a/x", "Alpha", "a"), ty("b/y", "Beta", "b")];
    let keywords = [
        PluginKeywords {
            plugin: "a",
            keywords: &["shared", "mine"],
            parse: true,
        },
        PluginKeywords {
            plugin: "b",
            keywords: &["shared", "alpha"],
            parse: true,
        },
    ];
    let t = table(&types, &keywords);
    let dropped: Vec<(&str, &str, DropReason)> = t
        .dropped_keywords
        .iter()
        .map(|d| (d.plugin.as_str(), d.word.as_str(), d.reason))
        .collect();
    assert_eq!(
        dropped,
        [
            ("a", "shared", DropReason::Contested),
            ("b", "shared", DropReason::Contested),
            // ... and one that is another entry's name loses to that entry.
            ("b", "alpha", DropReason::Contested),
        ]
    );
    assert_eq!(entry(&t, "alpha").keywords, ["mine"]);
    assert_eq!(type_id(t.find("alpha").expect("alpha")), "a/x");
    assert_eq!(t.find("shared"), None);
    // The log line says another plugin or command has the word.
    let messages: Vec<String> = t.dropped_keywords.iter().map(|d| d.message()).collect();
    assert_eq!(
        messages,
        [
            "parse keyword \"shared\" is claimed by another plugin or command and was not used",
            "parse keyword \"shared\" is claimed by another plugin or command and was not used",
            "parse keyword \"alpha\" is claimed by another plugin or command and was not used",
        ]
    );

    // Keywords of a plugin without parse are not names.
    let keywords = [PluginKeywords {
        plugin: "a",
        keywords: &["mine"],
        parse: false,
    }];
    assert_eq!(table(&types, &keywords).find("mine"), None);
}

#[test]
fn slash_keywords_are_names_of_the_plugins_first_entry() {
    let types = [
        ty("sample/task", "Sample task", "sample"),
        ty("sample/other", "Other thing", "sample"),
    ];
    let keywords = [PluginKeywords {
        plugin: "sample",
        keywords: &["Demo", "demo", "other"],
        parse: true,
    }];
    let t = table(&types, &keywords);
    assert_eq!(entry(&t, "sample").keywords, ["demo"], "once, lower case");
    assert_eq!(t.find("demo").map(|e| e.name.as_str()), Some("sample"));
    assert!(entry(&t, "sample").parse && entry(&t, "other").parse);
    // `other` is the second entry's own name, so it is not the first's keyword.
    assert_eq!(
        t.dropped_keywords
            .iter()
            .map(|d| d.word.as_str())
            .collect::<Vec<_>>(),
        ["other"]
    );
    assert_eq!(
        t.command_names()
            .into_iter()
            .filter(|n| *n == "demo")
            .count(),
        1
    );
}

#[test]
fn slash_split_takes_the_first_token_only() {
    let s = split("/Sleep, 11pm 7am").expect("a command");
    assert_eq!((s.name.as_str(), s.rest), ("sleep", "11pm 7am"));
    let s = split("  /block\tessay   9am ").expect("a command");
    assert_eq!((s.name.as_str(), s.rest), ("block", "essay   9am "));
    let s = split("/todo").expect("a command");
    assert_eq!((s.name.as_str(), s.rest), ("todo", ""));
    let s = split("/").expect("a lone slash");
    assert_eq!(s.name, "");
    // Only one comma goes; the sigil must be first.
    assert_eq!(split("/a,, x").map(|s| s.name), Some("a,".to_owned()));
    assert_eq!(split("sleep /block"), None);
    assert_eq!(split("x/y"), None);
    assert_eq!(split(""), None);
    assert_eq!(split("   "), None);
}

#[test]
fn slash_resolve_exact_only_and_unknown_warns() {
    let t = table(&shipped(), &[]);
    let command = |line: &str| match resolve(&t, line) {
        Resolved::Command { entry, rest } => Some((entry.name.clone(), rest.to_owned())),
        _ => None,
    };
    assert_eq!(
        command("/sleep 11pm"),
        Some(("sleep".into(), "11pm".into()))
    );
    assert_eq!(command("/SLEEP"), Some(("sleep".into(), "".into())));
    assert_eq!(command("/Night,"), Some(("sleep".into(), "".into())));
    assert_eq!(command("/task x"), Some(("block".into(), "x".into())));
    assert_eq!(
        command("/running/run 5k"),
        Some(("run".into(), "5k".into()))
    );
    assert_eq!(command("/todo a b"), Some(("todo".into(), "a b".into())));

    // Exact names only: a prefix is not a command.
    for line in ["/sle", "/slee 9pm", "/sleepy", "/b", "/ru"] {
        assert!(
            matches!(resolve(&t, line), Resolved::Unknown { .. }),
            "{line}"
        );
    }

    match resolve(&t, "/slep 11pm 7am") {
        Resolved::Unknown { name, warning } => {
            assert_eq!(name, "slep");
            assert_eq!(warning, "No command /slep; added as an event");
        }
        other => panic!("{other:?}"),
    }
    // Reserved-for-later names are unknown until they exist.
    assert!(matches!(
        resolve(&t, "/go tomorrow"),
        Resolved::Unknown { .. }
    ));
    // A lone slash, or a slash and a space, is plain text without a warning.
    for line in ["/", " / ", "/ foo", "/, foo"] {
        assert_eq!(resolve(&t, line), Resolved::Plain, "{line:?}");
    }
    // Plain text, and a slash that is not first.
    assert_eq!(resolve(&t, "sleep 11pm 7am"), Resolved::Plain);
    assert_eq!(resolve(&t, "write /sleep"), Resolved::Plain);
    assert_eq!(resolve(&t, ""), Resolved::Plain);
}

#[test]
fn slash_table_keeps_the_first_of_a_duplicated_type_id() {
    let types = [
        ty("a/x", "Alpha", "a"),
        ty("a/x", "Beta", "a"),
        ty("b/y", "Gamma", "b"),
    ];
    let t = table(&types, &[]);
    assert_eq!(names(&t)[3..], ["alpha", "gamma"]);
    assert_eq!(t.find("beta"), None);
    // The same type listed twice does not contest its own names.
    assert_eq!(entry(&t, "alpha").aliases, ["x", "a/x"]);
}

#[test]
fn slash_keywords_of_a_plugin_without_a_command_are_reported() {
    let types = [ty("a/x", "Alpha", "a")];
    let keywords = [
        PluginKeywords {
            plugin: "ghost",
            keywords: &["Boo", "boo", "alpha"],
            parse: true,
        },
        PluginKeywords {
            plugin: "a",
            keywords: &["boo"],
            parse: true,
        },
    ];
    let t = table(&types, &keywords);
    let dropped: Vec<(&str, &str, DropReason)> = t
        .dropped_keywords
        .iter()
        .map(|d| (d.plugin.as_str(), d.word.as_str(), d.reason))
        .collect();
    // The ghost's `boo` does not contest the real plugin's.
    assert_eq!(
        dropped,
        [
            ("ghost", "boo", DropReason::NoType),
            ("ghost", "alpha", DropReason::NoType)
        ]
    );
    assert_eq!(entry(&t, "alpha").keywords, ["boo"]);
    assert_eq!(
        t.dropped_keywords[0].message(),
        "parse keyword \"boo\" was not used: the plugin has no item type command"
    );
}

#[test]
fn slash_event_is_the_escape_from_the_later_command_warning() {
    let t = table(&shipped(), &[]);
    let after = |name: &str| t.command_names_after(entry(&t, name));
    assert!(after("event").is_empty());
    assert!(after("block").contains(&"sleep"));
    assert_eq!(after("todo"), t.command_names());
    assert!(after("sleep").contains(&"event"));
}
