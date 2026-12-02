//! Runs `todo_tree_cases.json`, the cases the TypeScript demo's todo forest
//! shares, against `Store::todo_groups` on a real in-memory store.

use std::collections::{BTreeMap, HashMap, HashSet};

use diurna_core::tasks::Priority;
use diurna_core::{Date, Minutes};
use diurna_store::{NewItem, NewTask, Store, TaskFields, TodoNode};
use serde::Deserialize;

const CASES: &str = include_str!("todo_tree_cases.json");

#[derive(Deserialize)]
struct File {
    today: Date,
    now_min: Minutes,
    scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    name: String,
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "note")]
    _note: Option<String>,
    blocks: Vec<Block>,
    todos: Vec<TodoSpec>,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Block {
    name: String,
    date: Date,
    start: i32,
    dur: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TodoSpec {
    name: String,
    parent: Option<String>,
    #[serde(default)]
    done: bool,
    /// When it was completed, in epoch milliseconds (0 if not given).
    done_at: Option<i64>,
    due: Option<Date>,
    priority: Option<Priority>,
    estimate_min: Option<u32>,
    /// The name of the block, linked on the block's day.
    link: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    carried: Vec<String>,
    inbox: Vec<String>,
    scheduled: Vec<String>,
    done_recent: Vec<String>,
    open_count: usize,
    done_count: usize,
    nodes: BTreeMap<String, NodeFacts>,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct NodeFacts {
    effective_due: Option<Date>,
    effective_priority: Priority,
    parts_min: Option<u32>,
    unestimated_parts: u32,
    covered_by: Option<String>,
    /// The names of the node's children, in order.
    children: Vec<String>,
}

/// The root names of a list of trees.
fn names(trees: &[TodoNode]) -> Vec<String> {
    trees.iter().map(|t| t.todo.text.clone()).collect()
}

/// Every node of `trees` by todo text, children included.
fn collect<'a>(trees: &'a [TodoNode], into: &mut HashMap<String, &'a TodoNode>) {
    for node in trees {
        into.insert(node.todo.text.clone(), node);
        collect(&node.children, into);
    }
}

#[test]
fn todo_tree_cases_json_matches() {
    let file: File = serde_json::from_str(CASES).expect("todo_tree_cases.json parses");
    assert!(file.scenarios.len() > 10);

    let mut seen = HashSet::new();
    for scenario in &file.scenarios {
        let name = &scenario.name;
        assert!(seen.insert(name.clone()), "duplicate scenario {name}");

        let mut store = Store::open_in_memory().expect("a store");
        let mut blocks = HashMap::new();
        for b in &scenario.blocks {
            let item = NewItem::one_off("core/block", &b.name, b.date, b.start, b.dur);
            let id = store.create_item(&item).expect("a block");
            blocks.insert(b.name.clone(), (id, b.date));
        }
        let mut ids: HashMap<String, String> = HashMap::new();
        for spec in &scenario.todos {
            let link = spec.link.as_ref().map(|block| {
                let (id, date) = blocks.get(block).expect("a known block");
                (id.clone(), *date)
            });
            let id = store
                .add_task(&NewTask {
                    fields: TaskFields {
                        text: spec.name.clone(),
                        due: spec.due,
                        priority: spec.priority,
                        estimate_min: spec.estimate_min,
                    },
                    parent_id: spec.parent.as_ref().map(|p| ids[p].clone()),
                    link,
                })
                .expect("a todo");
            ids.insert(spec.name.clone(), id);
        }
        for spec in scenario.todos.iter().filter(|t| t.done) {
            store
                .set_todo_done(&ids[&spec.name], true, spec.done_at.unwrap_or(0))
                .expect("a done todo");
        }

        let groups = store
            .todo_groups(file.today, file.now_min)
            .expect("the groups");
        let want = &scenario.expected;
        assert_eq!(
            names(&groups.carried_trees),
            want.carried,
            "carried of {name}"
        );
        assert_eq!(names(&groups.inbox_trees), want.inbox, "inbox of {name}");
        assert_eq!(
            names(&groups.scheduled_trees),
            want.scheduled,
            "scheduled of {name}"
        );
        assert_eq!(
            names(&groups.done_recent_trees),
            want.done_recent,
            "done recent of {name}"
        );
        assert_eq!(groups.open_count, want.open_count, "open count of {name}");
        assert_eq!(groups.done_count, want.done_count, "done count of {name}");

        let mut nodes = HashMap::new();
        for list in [
            &groups.carried_trees,
            &groups.inbox_trees,
            &groups.scheduled_trees,
            &groups.done_recent_trees,
        ] {
            collect(list, &mut nodes);
        }
        for (todo, facts) in &want.nodes {
            let node = nodes
                .get(todo)
                .unwrap_or_else(|| panic!("{name}: no node {todo}"));
            let got = NodeFacts {
                effective_due: node.effective_due,
                effective_priority: node.effective_priority,
                parts_min: node.parts_min,
                unestimated_parts: node.unestimated_parts,
                covered_by: node.covered_by.as_ref().map(|c| c.block_title.clone()),
                children: names(&node.children),
            };
            assert_eq!(&got, facts, "node {todo} of {name}");
        }
    }
}
