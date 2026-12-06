//! Integration tests for the undo history: every mutation is one step, and
//! undoing it restores the database exactly (all user tables and the search
//! index).

mod common;

use common::mutators::{delegates_to_opener, mutating_methods, shared_writers, undo_step_openers};
use common::{add_field_as, d, fields, new_item, series, snapshot, undo_step_count};
use diurna_core::{Rule, Span};
use diurna_sdk::{Field, FieldValue, Phase};
use diurna_store::{
    CollectionRules, EditScope, ItemEdit, NewEntry, NewItem, NewTask, PlannedItem, Priority,
    SearchHit, Store, StoreEdit, StoreError, TaskFields, TypeChange, UNDO_HISTORY_LIMIT,
};

const TODAY: &str = "2026-10-11";

/// Local midnight is epoch 0 for every date in these tests.
fn midnight(_: diurna_core::Date) -> i64 {
    0
}

const MINUTE: i64 = 60_000;

/// The collection the [`World`] fills.
const LEVELS: &str = "gd/levels";

/// Eight in the morning, before the blocks of the [`World`].
const MORNING: i32 = 480;

/// Rules of [`LEVELS`]: a `name` that must be unique, at most ten entries.
fn level_rules() -> CollectionRules {
    CollectionRules::new(["name"], 10)
}

/// The fields of a [`LEVELS`] entry called `name`.
fn level(name: &str) -> Vec<Field> {
    vec![Field::new("name", FieldValue::Text(name.into()))]
}

/// A new todo with `fields`, with no parent and no link.
fn root_task(fields: TaskFields) -> NewTask {
    NewTask {
        fields,
        parent_id: None,
        link: None,
    }
}

/// An edit that only changes the title.
fn rename(title: &str) -> ItemEdit {
    ItemEdit {
        title: Some(title.into()),
        ..ItemEdit::default()
    }
}

/// The titles (or todo texts) a search for `query` finds.
fn titles_found(s: &Store, query: &str) -> Vec<String> {
    s.search(query, d(TODAY))
        .unwrap()
        .into_iter()
        .map(|hit| match hit {
            SearchHit::Item(i) => i.title,
            SearchHit::Todo(t) => t.todo.text,
        })
        .collect()
}

/// A database with a bit of everything: a weekly series with notes, actuals,
/// fields, a skip and a detached copy; one-offs with a running timer; linked,
/// inbox and done todos; plugin settings and a dismissed proposal.
struct World {
    s: Store,
    /// Weekly from 2026-10-05 (Mondays); 10-19 is detached, 10-26 skipped,
    /// and `t_est` is declined for 10-12 and, on the copy, for 10-19.
    gym: String,
    /// The detached copy of the 10-19 occurrence.
    copy: String,
    /// One-off on 2026-10-07 with a note, an actual and a field.
    dentist: String,
    /// One-off on 2026-10-08 with a running timer.
    run: String,
    /// Linked to gym on 10-12.
    t_gym: String,
    /// Linked to the detached copy.
    t_copy: String,
    t_inbox: String,
    t_done: String,
    t_dentist: String,
    /// The open block on 2026-10-15 (the one on the 14th is declined for
    /// `t_est`).
    block_b: String,
    /// An open todo with an estimate; declined for `block_a`, so the fill
    /// would put it in `block_b`.
    t_est: String,
    /// The keys of the two entries of [`LEVELS`], in order.
    entries: [String; 2],
}

fn world() -> World {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&gym, None, "Bring a towel").unwrap();
    s.set_note(&gym, Some(d("2026-10-12")), "Leg day").unwrap();
    s.set_actual(&gym, d("2026-10-12"), Span::new(1090, 1150))
        .unwrap();
    s.set_actual(&gym, d("2026-10-19"), Span::new(1085, 1140))
        .unwrap();
    add_field_as(&s, &gym, None, ("p", "k", "plan"), "1");
    add_field_as(&s, &gym, Some("2026-10-12"), ("p", "k", "actual"), "2");
    add_field_as(&s, &gym, Some("2026-10-19"), ("p", "k", "plan"), "3");
    s.skip(&gym, d("2026-10-26")).unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-19"), EditScope::This, &rename("Gym late"))
        .unwrap();

    let dentist = s
        .create_item(&new_item("Dentist", "2026-10-07", 600, 30))
        .unwrap();
    s.set_note(&dentist, None, "Ask about floss").unwrap();
    s.set_actual(&dentist, d("2026-10-07"), Span::new(605, 640))
        .unwrap();
    add_field_as(&s, &dentist, Some("2026-10-07"), ("p", "k", "actual"), "4");
    // The undated base a one-off can hold (what a detach leaves behind)...
    add_field_as(&s, &dentist, None, ("p", "k", "actual"), "5");
    // ...and a plan value on its own date that overrides such a base row.
    add_field_as(&s, &dentist, Some("2026-10-07"), ("p", "k", "plan"), "6");
    add_field_as(&s, &dentist, None, ("p", "k", "plan"), "7");
    let run = s
        .create_item(&new_item("Run", "2026-10-08", 420, 45))
        .unwrap();
    s.start_timer(&run, d("2026-10-08"), 430 * MINUTE, midnight)
        .unwrap();

    let t_gym = s
        .add_todo_to_block("Pack bag", &gym, d("2026-10-12"))
        .unwrap();
    let t_copy = s.add_todo("Stretch").unwrap();
    s.link_todo(&t_copy, &copy, d("2026-10-19")).unwrap();
    let t_inbox = s.add_todo("Buy milk").unwrap();
    let t_done = s.add_todo("Call mum").unwrap();
    s.set_todo_done(&t_done, true, 1_000).unwrap();
    let t_dentist = s
        .add_todo_to_block("Floss", &dentist, d("2026-10-07"))
        .unwrap();

    s.conn()
        .execute_batch(
            "INSERT INTO plugin_settings (plugin, key, value_json) VALUES ('p', 'theme', '\"dark\"');
             INSERT INTO dismissed_proposals (plugin, key, dismissed_at) VALUES ('p', 'x', 1);",
        )
        .unwrap();

    // The fill: two open blocks, a todo with an estimate that was declined for
    // the first one (a `todo_fill_skips` row).
    let mut block = |title: &str, date: &str| {
        let id = s
            .create_item(&NewItem::one_off("core/block", title, d(date), 540, 60))
            .unwrap();
        s.set_field(
            &id,
            None,
            "core",
            "open",
            Phase::Plan,
            &FieldValue::Flag(true),
        )
        .unwrap();
        id
    };
    let block_a = block("Focus A", "2026-10-14");
    let block_b = block("Focus B", "2026-10-15");
    let t_est = s
        .add_task(&root_task(TaskFields {
            estimate_min: Some(60),
            ..TaskFields::new("Write report")
        }))
        .unwrap();
    s.skip_fill(&t_est, &block_a, d("2026-10-14")).unwrap();
    // Declined for occurrences that detach, split, move, skip and restore
    // carry along: the series' 10-12 and the detached copy's 10-19.
    s.skip_fill(&t_est, &gym, d("2026-10-12")).unwrap();
    s.skip_fill(&t_est, &copy, d("2026-10-19")).unwrap();

    let entry = |s: &mut Store, name: &str| {
        s.put_collection_entry("gd", LEVELS, &level_rules(), None, &level(name))
            .unwrap()
            .key
    };
    let entries = [entry(&mut s, "Bloodbath"), entry(&mut s, "Sonic Wave")];

    World {
        s,
        gym,
        copy,
        dentist,
        run,
        t_gym,
        t_copy,
        t_inbox,
        t_done,
        t_dentist,
        block_b,
        t_est,
        entries,
    }
}

/// Runs `mutate` on a fresh [`World`], checks it changed something, that
/// `label` names the step, and that one undo restores every table exactly.
fn roundtrip(label: &str, mutate: impl FnOnce(&mut World)) {
    let mut w = world();
    let before = snapshot(&w.s);
    let previous = w.s.next_undo_label().unwrap();
    let steps_before = undo_step_count(&w.s);

    mutate(&mut w);

    let after = snapshot(&w.s);
    assert_ne!(before, after, "{label}: the mutation changed nothing");
    assert_eq!(undo_step_count(&w.s), steps_before + 1, "{label}: one step");
    assert_eq!(w.s.next_undo_label().unwrap().as_deref(), Some(label));

    let undone = w.s.undo().unwrap().expect("a step to undo");
    assert_eq!(undone.label, label);
    assert_eq!(snapshot(&w.s), before, "{label}: undo restores everything");
    assert_eq!(w.s.next_undo_label().unwrap(), previous);
    assert_eq!(undo_step_count(&w.s), steps_before);
}

macro_rules! roundtrip {
    ($name:ident, $label:expr, |$w:ident| $body:expr) => {
        #[test]
        fn $name() {
            roundtrip($label, |$w| {
                let _ = $body;
            });
        }
    };
}

// --- items ---------------------------------------------------------------

roundtrip!(undo_create_item, "Add item", |w| w
    .s
    .create_item(&new_item("New", "2026-10-09", 60, 30))
    .unwrap());
roundtrip!(undo_update_item, "Edit item", |w| w
    .s
    .update_item(&w.gym, &rename("Gym!"))
    .unwrap());
roundtrip!(undo_set_until, "Change series end", |w| w
    .s
    .set_until(&w.gym, Some(d("2026-11-30")))
    .unwrap());
roundtrip!(undo_set_series_start, "Move series", |w| w
    .s
    .set_series_start(&w.gym, d("2026-10-14"))
    .unwrap());
roundtrip!(undo_delete_series_with_cascades, "Delete item", |w| w
    .s
    .delete_item(&w.gym)
    .unwrap());
roundtrip!(undo_delete_one_off_with_cascades, "Delete item", |w| w
    .s
    .delete_item(&w.dentist)
    .unwrap());
roundtrip!(undo_delete_detached_copy, "Delete item", |w| w
    .s
    .delete_item(&w.copy)
    .unwrap());
roundtrip!(undo_delete_running_item, "Delete item", |w| w
    .s
    .delete_item(&w.run)
    .unwrap());

#[test]
fn undo_delete_restores_cascaded_rows_exactly() {
    let mut w = world();
    let s = &mut w.s;
    s.delete_item(&w.gym).unwrap();
    // The series, its copy, notes, actuals, fields, exceptions are gone and
    // the todos were detached.
    assert!(s.get_item(&w.gym).unwrap().is_none());
    assert!(s.get_item(&w.copy).unwrap().is_none());
    assert_eq!(s.get_todo(&w.t_gym).unwrap().unwrap().link, None);

    let undone = s.undo().unwrap().unwrap();
    assert_eq!(undone.label, "Delete item");
    assert!(s.get_item(&w.gym).unwrap().is_some());
    assert!(s.get_item(&w.copy).unwrap().is_some());
    assert_eq!(
        s.get_note(&w.gym, Some(d("2026-10-12")))
            .unwrap()
            .as_deref(),
        Some("Leg day")
    );
    assert_eq!(
        s.get_actual(&w.gym, d("2026-10-12")).unwrap(),
        Some(Span::new(1090, 1150))
    );
    assert_eq!(
        s.get_actual(&w.copy, d("2026-10-19"))
            .unwrap()
            .unwrap()
            .start,
        1085
    );
    assert_eq!(fields(s, &w.gym).len(), 2);
    let link = |id: &str| {
        s.get_todo(id)
            .unwrap()
            .unwrap()
            .link
            .map(|l| (l.item_id, l.date.to_string()))
    };
    assert_eq!(link(&w.t_gym), Some((w.gym.clone(), "2026-10-12".into())));
    assert_eq!(link(&w.t_copy), Some((w.copy.clone(), "2026-10-19".into())));
    let occ = s.occurrences(d("2026-10-05"), d("2026-10-31")).unwrap();
    assert_eq!(occ.iter().filter(|o| o.item_id == w.gym).count(), 2);
}

// --- scoped recurrence edits ---------------------------------------------

roundtrip!(undo_edit_scope_this_detach, "Edit item", |w| w
    .s
    .edit_occurrence(&w.gym, d("2026-10-12"), EditScope::This, &rename("One"))
    .unwrap());
roundtrip!(undo_edit_scope_future_split, "Edit item", |w| w
    .s
    .edit_occurrence(&w.gym, d("2026-10-12"), EditScope::Future, &rename("Later"))
    .unwrap());
roundtrip!(undo_edit_scope_all, "Edit item", |w| w
    .s
    .edit_occurrence(&w.gym, d("2026-10-12"), EditScope::All, &rename("Every"))
    .unwrap());
roundtrip!(undo_edit_one_off, "Edit item", |w| w
    .s
    .edit_occurrence(
        &w.dentist,
        d("2026-10-07"),
        EditScope::This,
        &rename("Teeth")
    )
    .unwrap());

#[test]
fn undo_detach_moves_data_back() {
    let mut w = world();
    let s = &mut w.s;
    let copy = s
        .edit_occurrence(&w.gym, d("2026-10-12"), EditScope::This, &rename("One"))
        .unwrap();
    // Actual and todo now belong to the copy.
    assert!(s.get_actual(&copy, d("2026-10-12")).unwrap().is_some());
    assert_eq!(s.get_actual(&w.gym, d("2026-10-12")).unwrap(), None);
    s.undo().unwrap().unwrap();
    assert!(s.get_item(&copy).unwrap().is_none());
    assert!(s.get_actual(&w.gym, d("2026-10-12")).unwrap().is_some());
    assert_eq!(
        s.get_todo(&w.t_gym).unwrap().unwrap().link.unwrap().item_id,
        w.gym
    );
}

#[test]
fn undo_split_moves_future_rows_back() {
    let mut w = world();
    let s = &mut w.s;
    let before = snapshot(s);
    let tail = s
        .edit_occurrence(&w.gym, d("2026-10-12"), EditScope::Future, &rename("Later"))
        .unwrap();
    assert_ne!(tail, w.gym);
    assert!(s.get_actual(&tail, d("2026-10-12")).unwrap().is_some());
    s.undo().unwrap().unwrap();
    assert!(s.get_item(&tail).unwrap().is_none());
    assert_eq!(s.get_item(&w.gym).unwrap().unwrap().until, None);
    assert_eq!(snapshot(s), before);
}

#[test]
fn undo_failed_scoped_edit_leaves_no_step() {
    let mut w = world();
    let before = snapshot(&w.s);
    let label = w.s.next_undo_label().unwrap();
    // The detach succeeds, then the negative duration is refused.
    let bad = ItemEdit {
        dur_min: Some(-1),
        ..ItemEdit::default()
    };
    let err =
        w.s.edit_occurrence(&w.gym, d("2026-10-12"), EditScope::This, &bad)
            .unwrap_err();
    assert!(matches!(err, StoreError::InvalidInput { .. }));
    assert_eq!(snapshot(&w.s), before);
    assert_eq!(w.s.next_undo_label().unwrap(), label);
}

roundtrip!(undo_move_single, "Move item", |w| w
    .s
    .move_single(&w.dentist, d("2026-10-09"))
    .unwrap());
roundtrip!(undo_move_occurrence_of_series, "Move item", |w| w
    .s
    .move_occurrence(&w.gym, d("2026-10-12"), d("2026-10-13"))
    .unwrap());
roundtrip!(undo_move_occurrence_of_one_off, "Move item", |w| w
    .s
    .move_occurrence(&w.dentist, d("2026-10-07"), d("2026-10-14"))
    .unwrap());
roundtrip!(undo_move_and_edit_occurrence_of_series, "Move item", |w| w
    .s
    .move_and_edit_occurrence(
        &w.gym,
        d("2026-10-12"),
        d("2026-10-13"),
        &ItemEdit {
            start_min: Some(MORNING),
            ..ItemEdit::default()
        },
    )
    .unwrap());
roundtrip!(undo_move_and_edit_occurrence_of_one_off, "Move item", |w| w
    .s
    .move_and_edit_occurrence(
        &w.dentist,
        d("2026-10-07"),
        d("2026-10-14"),
        &rename("Dentist!"),
    )
    .unwrap());
roundtrip!(undo_move_running_item, "Move item", |w| w
    .s
    .move_single(&w.run, d("2026-10-10"))
    .unwrap());
roundtrip!(undo_skip, "Skip occurrence", |w| w
    .s
    .skip(&w.gym, d("2026-10-12"))
    .unwrap());
roundtrip!(undo_restore, "Restore occurrence", |w| w
    .s
    .restore(&w.copy)
    .unwrap());
roundtrip!(undo_set_recur_none, "Change repeat", |w| w
    .s
    .set_recur(&w.gym, d("2026-10-12"), None)
    .unwrap());
roundtrip!(undo_set_recur_rule_on_series, "Change repeat", |w| w
    .s
    .set_recur(&w.gym, d("2026-10-12"), Some(Rule::Daily))
    .unwrap());
roundtrip!(undo_set_recur_on_one_off, "Change repeat", |w| w
    .s
    .set_recur(&w.dentist, d("2026-10-07"), Some(Rule::Weekdays))
    .unwrap());
roundtrip!(undo_set_recur_on_detached_copy, "Change repeat", |w| w
    .s
    .set_recur(&w.copy, d("2026-10-19"), Some(Rule::Weekly))
    .unwrap());

// --- actuals and timers --------------------------------------------------

roundtrip!(undo_set_actual, "Log actual", |w| w
    .s
    .set_actual(&w.dentist, d("2026-10-07"), Span::new(610, 650))
    .unwrap());
roundtrip!(undo_set_actual_stops_timer, "Log actual", |w| w
    .s
    .set_actual(&w.run, d("2026-10-08"), Span::new(430, 470))
    .unwrap());
roundtrip!(undo_clear_actual, "Clear actual", |w| w
    .s
    .clear_actual(&w.dentist, d("2026-10-07"))
    .unwrap());
roundtrip!(undo_timer_start, "Start timer", |w| w
    .s
    .start_timer(&w.dentist, d("2026-10-07"), 700 * MINUTE, midnight)
    .unwrap());
roundtrip!(undo_timer_stop, "Stop timer", |w| w
    .s
    .stop_timer(&w.run, 480 * MINUTE, midnight)
    .unwrap());

#[test]
fn undo_timer_start_restores_the_other_timer() {
    let mut w = world();
    let stopped =
        w.s.start_timer(&w.dentist, d("2026-10-07"), 500 * MINUTE, midnight)
            .unwrap();
    assert!(stopped.is_some());
    assert_eq!(w.s.running_item().unwrap().unwrap().id, w.dentist);
    w.s.undo().unwrap().unwrap();
    // The run timer is back, still measuring from its original start.
    let running = w.s.running_item().unwrap().unwrap();
    assert_eq!(running.id, w.run);
    assert_eq!(running.running.unwrap().since_ms, 430 * MINUTE);
    assert_eq!(w.s.get_actual(&w.run, d("2026-10-08")).unwrap(), None);
}

// --- notes and duplicate -------------------------------------------------

roundtrip!(undo_set_note_new, "Edit note", |w| w
    .s
    .set_note(&w.run, None, "Easy pace")
    .unwrap());
roundtrip!(undo_set_note_replace, "Edit note", |w| w
    .s
    .set_note(&w.gym, None, "Different")
    .unwrap());
roundtrip!(undo_set_note_blank_removes, "Edit note", |w| w
    .s
    .set_note(&w.gym, Some(d("2026-10-12")), "  ")
    .unwrap());
roundtrip!(undo_clear_note, "Clear note", |w| w
    .s
    .clear_note(&w.gym, None)
    .unwrap());
roundtrip!(undo_duplicate_occurrence, "Duplicate item", |w| w
    .s
    .duplicate_occurrence(&w.gym, d("2026-10-12"), d("2026-10-14"))
    .unwrap());

// --- plugin fields, settings and dismissals -------------------------------

roundtrip!(undo_set_field_new, "Edit field", |w| w
    .s
    .set_field(
        &w.run,
        None,
        "p",
        "pace",
        Phase::Plan,
        &FieldValue::Number(5.5)
    )
    .unwrap());
roundtrip!(undo_set_field_replace, "Edit field", |w| w
    .s
    .set_field(&w.gym, None, "p", "k", Phase::Plan, &FieldValue::Flag(true))
    .unwrap());
roundtrip!(undo_set_field_day, "Edit field", |w| w
    .s
    .set_field(
        &w.gym,
        Some(d("2026-10-12")),
        "p",
        "k",
        Phase::Plan,
        &FieldValue::Text("x".into())
    )
    .unwrap());
roundtrip!(undo_clear_field, "Clear field", |w| w
    .s
    .clear_field(&w.gym, Some(d("2026-10-12")), "p", "k", Phase::Actual)
    .unwrap());
// The one-off holds the same field both undated and on its own date.
roundtrip!(
    undo_clear_field_one_off_removes_both_rows,
    "Clear field",
    |w| w
        .s
        .clear_field(&w.dentist, None, "p", "k", Phase::Actual)
        .unwrap()
);

/// Making the one-off recurring moves its own-date plan value to series level,
/// replacing the undated row it overrides; undo puts both rows back.
#[test]
fn undo_set_recur_promotes_one_off_values() {
    roundtrip("Change repeat", |w| {
        w.s.set_recur(&w.dentist, d("2026-10-07"), Some(Rule::Daily))
            .unwrap();
        let mut rows = fields(&w.s, &w.dentist);
        rows.sort();
        let row = |date: Option<&str>, json: &str| (date.map(String::from), json.to_string());
        assert_eq!(
            rows,
            [
                // Series-level: the promoted plan value (the old undated plan
                // value is gone) and the undated actual-phase value.
                row(None, "5"),
                row(None, "6"),
                // The actual-phase value stays on the first day.
                row(Some("2026-10-07"), "4"),
            ]
        );
    });
}
roundtrip!(undo_set_setting_new, "Change setting", |w| w
    .s
    .set_setting("p", "limit", &FieldValue::Duration(60))
    .unwrap());
roundtrip!(undo_set_setting_replace, "Change setting", |w| w
    .s
    .set_setting("p", "theme", &FieldValue::Choice("light".into()))
    .unwrap());
roundtrip!(undo_clear_setting, "Reset setting", |w| w
    .s
    .clear_setting("p", "theme")
    .unwrap());
roundtrip!(undo_dismiss_proposal, "Dismiss proposal", |w| w
    .s
    .dismiss_proposal("p", "y", 5)
    .unwrap());
roundtrip!(undo_undismiss, "Restore proposal", |w| w
    .s
    .undismiss("p", "x")
    .unwrap());

// --- todos ---------------------------------------------------------------

roundtrip!(undo_todo_add, "Add todo", |w| w
    .s
    .add_todo("New one")
    .unwrap());
roundtrip!(undo_todo_add_to_block, "Add todo", |w| w
    .s
    .add_todo_to_block("In block", &w.gym, d("2026-10-12"))
    .unwrap());
roundtrip!(undo_todo_set_text, "Edit todo", |w| w
    .s
    .set_todo_text(&w.t_inbox, "Buy oat milk")
    .unwrap());
roundtrip!(undo_todo_set_done, "Complete todo", |w| w
    .s
    .set_todo_done(&w.t_inbox, true, 1_000)
    .unwrap());
roundtrip!(undo_todo_set_not_done, "Reopen todo", |w| w
    .s
    .set_todo_done(&w.t_done, false, 1_000)
    .unwrap());
roundtrip!(undo_todo_toggle_to_done, "Complete todo", |w| w
    .s
    .toggle_todo(&w.t_inbox, 1_000)
    .unwrap());
roundtrip!(undo_todo_toggle_to_open, "Reopen todo", |w| w
    .s
    .toggle_todo(&w.t_done, 1_000)
    .unwrap());
roundtrip!(undo_todo_link, "Link todo", |w| w
    .s
    .link_todo(&w.t_inbox, &w.dentist, d("2026-10-07"))
    .unwrap());
roundtrip!(undo_todo_relink, "Link todo", |w| w
    .s
    .link_todo(&w.t_gym, &w.dentist, d("2026-10-07"))
    .unwrap());
roundtrip!(undo_todo_unlink, "Unlink todo", |w| w
    .s
    .unlink_todo(&w.t_dentist)
    .unwrap());
roundtrip!(undo_todo_delete, "Delete todo", |w| w
    .s
    .delete_todo(&w.t_copy)
    .unwrap());
roundtrip!(undo_todo_clear_done, "Clear done todos", |w| w
    .s
    .clear_done_todos()
    .unwrap());

roundtrip!(undo_task_add_root, "Add todo", |w| w
    .s
    .add_task(&root_task(TaskFields {
        due: Some(d("2026-10-20")),
        priority: Some(Priority::High),
        estimate_min: Some(45),
        ..TaskFields::new("Plan trip")
    }))
    .unwrap());
roundtrip!(undo_task_add_subtask_linked, "Add todo", |w| w
    .s
    .add_task(&NewTask {
        fields: TaskFields::new("Pack towel"),
        parent_id: Some(w.t_inbox.clone()),
        link: Some((w.gym.clone(), d("2026-10-12"))),
    })
    .unwrap());
roundtrip!(undo_task_update, "Edit todo", |w| w
    .s
    .update_task(
        &w.t_est,
        &TaskFields {
            due: Some(d("2026-10-16")),
            priority: Some(Priority::Low),
            estimate_min: Some(90),
            ..TaskFields::new("Write the report")
        },
    )
    .unwrap());
roundtrip!(undo_task_update_clears_fields, "Edit todo", |w| w
    .s
    .update_task(&w.t_est, &TaskFields::new("Write report"))
    .unwrap());
roundtrip!(undo_todo_set_parent, "Move todo", |w| w
    .s
    .set_todo_parent(&w.t_copy, Some(&w.t_inbox))
    .unwrap());
roundtrip!(undo_todo_set_parent_of_linked_todo, "Move todo", |w| w
    .s
    .set_todo_parent(&w.t_dentist, Some(&w.t_inbox))
    .unwrap());

// --- the fill ------------------------------------------------------------

roundtrip!(undo_apply_fill, "Plan todos into blocks", |w| {
    let plan = w.s.fill_plan(d(TODAY), MORNING).unwrap();
    assert_eq!(plan.assignments.len(), 1, "the todo goes to block B");
    assert_eq!(plan.assignments[0].item_id, w.block_b);
    w.s.apply_fill(d(TODAY), MORNING, &plan.assignments)
        .unwrap()
});
roundtrip!(undo_skip_fill, "Not in this block", |w| w
    .s
    .skip_fill(&w.t_est, &w.block_b, d("2026-10-15"))
    .unwrap());

// --- retyping ------------------------------------------------------------

/// A change of type to `core/block`, keeping the place.
fn to_block() -> TypeChange {
    TypeChange {
        type_id: "core/block".into(),
        place: None,
    }
}

roundtrip!(undo_set_item_type_one_off, "Change type", |w| w
    .s
    .set_item_type(&w.run, d("2026-10-08"), EditScope::All, &to_block())
    .unwrap());
roundtrip!(undo_set_item_type_with_todos, "Change type", |w| w
    .s
    .set_item_type(&w.dentist, d("2026-10-07"), EditScope::All, &to_block())
    .unwrap());
roundtrip!(undo_set_item_type_this_occurrence, "Change type", |w| w
    .s
    .set_item_type(&w.gym, d("2026-10-12"), EditScope::This, &to_block())
    .unwrap());
roundtrip!(undo_set_item_type_future, "Change type", |w| w
    .s
    .set_item_type(&w.gym, d("2026-10-12"), EditScope::Future, &to_block())
    .unwrap());

// --- batches of plugin edits and plugin items ----------------------------

roundtrip!(undo_apply_edits, "Run command", |w| w
    .s
    .apply_edits(
        "Run command",
        &[
            StoreEdit::SetField {
                item_id: w.dentist.clone(),
                date: None,
                plugin: "p".into(),
                key: "effort".into(),
                phase: Phase::Plan,
                value: FieldValue::Number(4.0),
            },
            StoreEdit::SetSetting {
                plugin: "p".into(),
                key: "theme".into(),
                value: FieldValue::Text("light".into()),
            },
            StoreEdit::PutEntry {
                plugin: "gd".into(),
                collection: LEVELS.into(),
                rules: level_rules(),
                key: None,
                fields: level("Deadlocked"),
            },
            StoreEdit::DeleteEntry {
                collection: LEVELS.into(),
                key: w.entries[0].clone(),
            },
            StoreEdit::CreateItem {
                item: new_item("Made", "2026-10-13", 600, 30),
                plugin: "p".into(),
                plan: vec![Field::new("effort", FieldValue::Number(2.0))],
            },
            StoreEdit::SetActual {
                item_id: w.dentist.clone(),
                date: d("2026-10-07"),
                span: Span::new(600, 650),
            },
        ],
    )
    .unwrap());
roundtrip!(undo_create_item_with_plans, "Add item", |w| w
    .s
    .create_item_with_plans(
        &new_item("Run with plans", "2026-10-09", 600, 30),
        &[
            ("p", &[Field::new("effort", FieldValue::Number(3.0))]),
            ("q", &[Field::new("note", FieldValue::Text("easy".into()))]),
        ],
        Some(Span::new(605, 640)),
    )
    .unwrap());

roundtrip!(undo_create_items_with_plans, "Copy week", |w| w
    .s
    .create_items_with_plans(
        &[
            PlannedItem {
                item: new_item("Copied run", "2026-10-14", 600, 30),
                plans: vec![(
                    "p".into(),
                    vec![Field::new("effort", FieldValue::Number(3.0))]
                )],
            },
            PlannedItem {
                item: new_item("Copied call", "2026-10-15", 660, 30),
                plans: Vec::new(),
            },
        ],
        "Copy week",
    )
    .unwrap());

roundtrip!(undo_create_entries, "Add items and todos", |w| w
    .s
    .create_entries(
        &[
            NewEntry::Item(PlannedItem {
                item: new_item("Added run", "2026-10-14", 600, 30),
                plans: vec![(
                    "p".into(),
                    vec![Field::new("effort", FieldValue::Number(3.0))]
                )],
            }),
            NewEntry::Task(NewTask {
                fields: TaskFields {
                    text: "Pack bag".into(),
                    due: None,
                    priority: None,
                    estimate_min: Some(10),
                },
                parent_id: None,
                link: None,
            }),
        ],
        "Add items and todos",
    )
    .unwrap());

// --- collection entries --------------------------------------------------

roundtrip!(undo_collection_put_new, "Add entry", |w| w
    .s
    .put_collection_entry("gd", LEVELS, &level_rules(), None, &level("Deadlocked"))
    .unwrap());
roundtrip!(undo_collection_put_replace, "Edit entry", |w| w
    .s
    .put_collection_entry(
        "gd",
        LEVELS,
        &level_rules(),
        Some(&w.entries[0]),
        &level("Bloodbath 2")
    )
    .unwrap());
roundtrip!(undo_collection_move, "Move entry", |w| w
    .s
    .move_collection_entry(LEVELS, &w.entries[1], 0)
    .unwrap());
roundtrip!(undo_collection_delete, "Delete entry", |w| w
    .s
    .delete_collection_entry(LEVELS, &w.entries[0])
    .unwrap());

#[test]
fn undo_todo_delete_keeps_creation_order() {
    let mut w = world();
    let order = |s: &Store| {
        s.list_todos()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect::<Vec<_>>()
    };
    let before = order(&w.s);
    w.s.delete_todo(&w.t_copy).unwrap();
    w.s.undo().unwrap().unwrap();
    assert_eq!(order(&w.s), before);
}

// --- history behaviour ---------------------------------------------------

#[test]
fn undo_with_nothing_to_undo_returns_none() {
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.undo().unwrap(), None);
    assert_eq!(s.next_undo_label().unwrap(), None);
    s.add_todo("x").unwrap();
    assert!(s.undo().unwrap().is_some());
    assert_eq!(s.undo().unwrap(), None);
}

#[test]
fn next_undo_names_the_newest_step_by_id_and_label() {
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.next_undo().unwrap(), None);
    let a = s.add_todo("a").unwrap();
    let first = s.next_undo().unwrap().unwrap();
    assert_eq!(first.label, "Add todo");
    s.set_todo_text(&a, "b").unwrap();
    let second = s.next_undo().unwrap().unwrap();
    assert_eq!(second.label, "Edit todo");
    assert!(second.id > first.id);
    // Asking changes nothing, and undo reports the same step.
    assert_eq!(s.next_undo().unwrap().as_ref(), Some(&second));
    assert_eq!(s.undo().unwrap(), Some(second));
    assert_eq!(s.next_undo().unwrap(), Some(first));
}

#[test]
fn undo_if_reverts_the_step_when_it_is_the_newest() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    s.set_todo_text(&a, "b").unwrap();
    let step = s.next_undo().unwrap().unwrap();
    let undone = s.undo_if(step.id).unwrap();
    assert_eq!(undone, step);
    assert_eq!(s.get_todo(&a).unwrap().unwrap().text, "a");
    // The step is gone: asking for it again is refused, and the one before it stays.
    assert!(matches!(
        s.undo_if(step.id),
        Err(StoreError::UndoSuperseded { step: id }) if id == step.id
    ));
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Add todo"));
}

#[test]
fn undo_if_refuses_and_changes_nothing_when_a_later_step_exists() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    s.set_todo_text(&a, "b").unwrap();
    let earlier = s.next_undo().unwrap().unwrap();
    s.set_todo_text(&a, "c").unwrap();
    let later = s.next_undo().unwrap().unwrap();
    let before = snapshot(&s);
    let steps = undo_step_count(&s);

    let err = s.undo_if(earlier.id).unwrap_err();
    assert!(matches!(err, StoreError::UndoSuperseded { step } if step == earlier.id));
    assert_eq!(snapshot(&s), before);
    assert_eq!(undo_step_count(&s), steps);
    assert_eq!(s.next_undo().unwrap(), Some(later));
}

#[test]
fn undo_if_refuses_when_there_is_nothing_to_undo() {
    let mut s = Store::open_in_memory().unwrap();
    assert!(matches!(
        s.undo_if(1),
        Err(StoreError::UndoSuperseded { step: 1 })
    ));
    let a = s.add_todo("a").unwrap();
    s.undo().unwrap().unwrap();
    assert!(s.get_todo(&a).unwrap().is_none());
    assert!(matches!(
        s.undo_if(1),
        Err(StoreError::UndoSuperseded { .. })
    ));
}

#[test]
fn undo_step_ids_are_not_reused_after_an_undo() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    s.set_todo_text(&a, "b").unwrap();
    let old = s.next_undo().unwrap().unwrap();
    s.undo().unwrap().unwrap();
    // A new change after the undo gets a new id, so a toast that still holds
    // the old one cannot revert the new change.
    s.set_todo_text(&a, "c").unwrap();
    let new = s.next_undo().unwrap().unwrap();
    assert!(new.id > old.id);
    assert!(matches!(
        s.undo_if(old.id),
        Err(StoreError::UndoSuperseded { step }) if step == old.id
    ));
    assert_eq!(s.get_todo(&a).unwrap().unwrap().text, "c");
    assert_eq!(s.next_undo().unwrap(), Some(new));
}

#[test]
fn undo_if_refuses_a_step_that_never_existed_even_beyond_the_newest() {
    let mut s = Store::open_in_memory().unwrap();
    s.add_todo("a").unwrap();
    let newest = s.next_undo().unwrap().unwrap();
    assert!(matches!(
        s.undo_if(newest.id + 1),
        Err(StoreError::UndoSuperseded { .. })
    ));
    assert_eq!(s.next_undo().unwrap(), Some(newest));
}

#[test]
fn undo_reads_add_nothing() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Gym", "2026-10-11", 60, 30))
        .unwrap();
    s.add_todo("Buy milk").unwrap();
    let steps = undo_step_count(&s);
    s.get_item(&id).unwrap();
    s.occurrences(d("2026-10-01"), d("2026-10-31")).unwrap();
    s.list_todos().unwrap();
    s.todo_groups(d(TODAY), 0).unwrap();
    s.search("gym", d(TODAY)).unwrap();
    s.get_note(&id, None).unwrap();
    s.get_actual(&id, d(TODAY)).unwrap();
    s.running_item().unwrap();
    assert_eq!(undo_step_count(&s), steps);
}

#[test]
fn undo_failed_mutations_leave_no_step() {
    let mut w = world();
    let before = snapshot(&w.s);
    let label = w.s.next_undo_label().unwrap();
    let steps = undo_step_count(&w.s);
    let s = &mut w.s;

    assert!(s.update_item("nope", &rename("x")).is_err());
    assert!(s.delete_item("nope").is_err());
    assert!(s.skip(&w.gym, d("2026-10-13")).is_err()); // not an occurrence
    assert!(s
        .set_actual(&w.run, d("2026-10-08"), Span::new(50, 40))
        .is_err());
    assert!(s.add_todo("   ").is_err());
    assert!(s.delete_todo("nope").is_err());
    assert!(s.set_todo_text("nope", "x").is_err());
    assert!(s.toggle_todo("nope", 1_000).is_err());
    assert!(s.link_todo(&w.t_inbox, &w.gym, d("2026-10-13")).is_err());
    assert!(s.set_until(&w.gym, Some(d("2026-01-01"))).is_err());
    assert!(s.start_timer(&w.gym, d("2026-10-13"), 0, midnight).is_err());
    assert!(s.restore(&w.run).is_err());
    assert!(s.create_item(&new_item("", "2026-10-09", -5, 30)).is_err());

    assert_eq!(undo_step_count(s), steps);
    assert_eq!(s.next_undo_label().unwrap(), label);
    assert_eq!(snapshot(s), before);
}

#[test]
fn undo_no_op_mutations_leave_no_step() {
    let mut w = world();
    let steps = undo_step_count(&w.s);
    assert!(!w.s.clear_note(&w.run, None).unwrap());
    assert!(!w.s.clear_actual(&w.run, d("2026-10-08")).unwrap());
    w.s.update_item(&w.gym, &ItemEdit::default()).unwrap();
    w.s.unlink_todo(&w.t_inbox).unwrap();
    w.s.set_todo_text(&w.t_inbox, "Buy milk").unwrap();
    assert_eq!(undo_step_count(&w.s), steps);
}

#[test]
fn undo_steps_undo_in_reverse_order() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    let b = s.add_todo("b").unwrap();
    s.set_todo_text(&a, "a2").unwrap();
    s.delete_todo(&b).unwrap();

    let labels: Vec<String> = std::iter::from_fn(|| s.undo().unwrap().map(|u| u.label)).collect();
    assert_eq!(labels, ["Delete todo", "Edit todo", "Add todo", "Add todo"]);
    assert!(s.list_todos().unwrap().is_empty());
}

#[test]
fn undo_new_mutation_after_undo_is_undoable() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    s.set_todo_text(&a, "b").unwrap();
    s.undo().unwrap().unwrap();
    s.set_todo_text(&a, "c").unwrap();
    s.undo().unwrap().unwrap();
    assert_eq!(s.get_todo(&a).unwrap().unwrap().text, "a");
    s.undo().unwrap().unwrap();
    assert!(s.get_todo(&a).unwrap().is_none());
    assert_eq!(s.undo().unwrap(), None);
}

#[test]
fn undo_history_is_capped() {
    let mut s = Store::open_in_memory().unwrap();
    let extra = 7;
    for i in 0..UNDO_HISTORY_LIMIT + extra {
        s.add_todo(&format!("todo {i}")).unwrap();
    }
    assert_eq!(undo_step_count(&s), UNDO_HISTORY_LIMIT as i64);
    let logged: i64 = s
        .conn()
        .query_row("SELECT COUNT(DISTINCT step) FROM undo_log", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        logged, UNDO_HISTORY_LIMIT as i64,
        "trimmed steps lose their log"
    );

    let mut undone = 0;
    while s.undo().unwrap().is_some() {
        undone += 1;
    }
    assert_eq!(undone, UNDO_HISTORY_LIMIT);
    // The oldest steps could not be undone, so their todos remain.
    assert_eq!(s.list_todos().unwrap().len(), extra);
}

#[test]
fn undo_ignores_writes_made_outside_steps() {
    let mut s = Store::open_in_memory().unwrap();
    s.conn()
        .execute(
            "INSERT INTO plugin_settings (plugin, key, value_json) VALUES ('p', 'k', '1')",
            [],
        )
        .unwrap();
    assert_eq!(undo_step_count(&s), 0);
    assert_eq!(s.undo().unwrap(), None);
}

// --- quoting -------------------------------------------------------------

#[test]
fn undo_restores_awkward_text_exactly() {
    let mut s = Store::open_in_memory().unwrap();
    let nasty = "it's \"quoted\"\nnew line; DROP TABLE items; -- \u{fc}\u{1f600} 100%";
    let id = s
        .create_item(&new_item(nasty, "2026-10-11", 60, 30))
        .unwrap();
    s.set_note(&id, None, nasty).unwrap();
    let todo = s.add_todo(nasty).unwrap();
    let before = snapshot(&s);
    s.delete_item(&id).unwrap();
    s.delete_todo(&todo).unwrap();
    s.undo().unwrap().unwrap();
    s.undo().unwrap().unwrap();
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.get_item(&id).unwrap().unwrap().title, nasty);
    assert_eq!(s.get_note(&id, None).unwrap().as_deref(), Some(nasty));
}

// --- search index --------------------------------------------------------

#[test]
fn undo_search_finds_restored_text_and_not_removed_text() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym session", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&id, None, "towel").unwrap();
    let todo = s.add_todo("buy floss").unwrap();

    // Delete: gone from the index, back after undo.
    s.delete_item(&id).unwrap();
    s.delete_todo(&todo).unwrap();
    assert!(titles_found(&s, "session").is_empty());
    assert!(titles_found(&s, "towel").is_empty());
    s.undo().unwrap().unwrap();
    s.undo().unwrap().unwrap();
    assert_eq!(titles_found(&s, "session"), ["Gym session"]);
    assert_eq!(titles_found(&s, "towel"), ["Gym session"]);
    assert_eq!(titles_found(&s, "floss"), ["buy floss"]);

    // Rename: new text found, old one not; after undo the reverse.
    s.update_item(&id, &rename("Swimming")).unwrap();
    s.set_note(&id, None, "goggles").unwrap();
    s.set_todo_text(&todo, "buy soap").unwrap();
    assert!(titles_found(&s, "session").is_empty());
    assert_eq!(titles_found(&s, "swimming"), ["Swimming"]);
    for _ in 0..3 {
        s.undo().unwrap().unwrap();
    }
    assert!(titles_found(&s, "swimming").is_empty());
    assert!(titles_found(&s, "goggles").is_empty());
    assert!(titles_found(&s, "soap").is_empty());
    assert_eq!(titles_found(&s, "session"), ["Gym session"]);
    assert_eq!(titles_found(&s, "towel"), ["Gym session"]);
    assert_eq!(titles_found(&s, "floss"), ["buy floss"]);

    // Create: found, then not after undo.
    s.create_item(&new_item("Piano lesson", "2026-10-12", 600, 30))
        .unwrap();
    assert_eq!(titles_found(&s, "piano"), ["Piano lesson"]);
    s.undo().unwrap().unwrap();
    assert!(titles_found(&s, "piano").is_empty());
}

#[test]
fn undo_history_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.db");
    let todo = {
        let mut s = Store::open(&path).unwrap();
        let todo = s.add_todo("Buy milk").unwrap();
        s.delete_todo(&todo).unwrap();
        todo
    };
    let mut s = Store::open(&path).unwrap();
    assert_eq!(s.undo().unwrap().unwrap().label, "Delete todo");
    assert!(s.get_todo(&todo).unwrap().is_some());
}

// --- steps that cannot be replayed ----------------------------------------

#[test]
fn undo_unreplayable_step_is_discarded_with_a_typed_error() {
    let mut s = Store::open_in_memory().unwrap();
    let keep = s.add_todo("keep").unwrap();
    let gone = s.add_todo("gone").unwrap();
    s.delete_todo(&gone).unwrap();
    // Someone re-uses the id behind the store's back: re-inserting it fails.
    s.conn()
        .execute(
            "INSERT INTO todos (id, text) VALUES (?1, 'squatter')",
            [&gone],
        )
        .unwrap();

    let err = s.undo().unwrap_err();
    match &err {
        StoreError::UndoFailed { label, .. } => assert_eq!(label, "Delete todo"),
        other => panic!("expected UndoFailed, got {other:?}"),
    }
    assert!(err.to_string().contains("Delete todo"));
    // Nothing was half-applied, and the broken step no longer blocks undo.
    assert_eq!(s.get_todo(&gone).unwrap().unwrap().text, "squatter");
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Add todo"));
    assert_eq!(s.undo().unwrap().unwrap().label, "Add todo");
    assert!(s.get_todo(&keep).unwrap().is_some());
    // That was the step that added `gone`, so the squatter went with it.
    assert!(s.get_todo(&gone).unwrap().is_none());
}

#[test]
fn undo_unreplayable_step_caught_at_commit_is_discarded_too() {
    let mut s = Store::open_in_memory().unwrap();
    let block = s
        .create_item(&new_item("Block", "2026-10-12", 540, 60))
        .unwrap();
    let todo = s
        .add_todo_to_block("Linked", &block, d("2026-10-12"))
        .unwrap();
    s.delete_todo(&todo).unwrap();
    // The block disappears behind the store's back; restoring the todo would
    // point at nothing, which foreign key checking only notices at commit.
    s.conn()
        .execute("DELETE FROM items WHERE id = ?1", [&block])
        .unwrap();

    let err = s.undo().unwrap_err();
    assert!(matches!(err, StoreError::UndoFailed { .. }), "{err:?}");
    assert!(s.get_todo(&todo).unwrap().is_none(), "rolled back");
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Add todo"));
}

// --- every mutator has a round-trip ---------------------------------------

/// The `roundtrip!` invocations of this file, as source text. One runs from
/// its opening to the next invocation, blank line or `#[test]`.
fn roundtrip_blocks() -> Vec<&'static str> {
    let source = include_str!("undo.rs");
    let mut blocks = Vec::new();
    // Invocations start a line; the scanner's own string literals do not.
    for (start, _) in source.match_indices("\nroundtrip!(") {
        let rest = &source[start + "\nroundtrip!(".len()..];
        let end = ["\nroundtrip!(", "\n\n", "\n#[test]"]
            .iter()
            .filter_map(|stop| rest.find(stop))
            .min()
            .unwrap_or(rest.len());
        blocks.push(&rest[..end]);
    }
    blocks
}

/// A new public mutator (one that opens an undo step) without a `roundtrip!`
/// case fails here: add a case that calls it, which proves one undo restores
/// every table and the search index. The mutators are found by scanning the
/// store's source for `begin_step` calls, and covered when some `roundtrip!`
/// case of this file calls `.name(`. The same scan requires every public
/// `&mut self` method to open a step, delegate to one that does (and run no SQL
/// of its own), or be on the
/// explicit [`UNLOGGED`] allowlist, which closes the gap where a writer that
/// opens no step goes unseen.
#[test]
fn undo_roundtrip_covers_every_mutator() {
    assert_every_mutating_method_is_accounted_for();
    let mutators = undo_step_openers();
    assert!(
        mutators.len() > 30,
        "the scan found only {} mutators; did the source layout change?",
        mutators.len()
    );
    let blocks = roundtrip_blocks();
    let uncovered: Vec<_> = mutators
        .iter()
        .filter(|name| {
            let call = format!(".{name}(");
            !blocks.iter().any(|block| block.contains(&call))
        })
        .collect();
    assert!(
        uncovered.is_empty(),
        "public mutators without a roundtrip! case in tests/undo.rs: {uncovered:?}"
    );
}

/// Public `&mut self` methods that write but open no undo step, each with the
/// reason. A new one needs a reason here, or a step.
const UNLOGGED: [(&str, &str); 5] = [
    (
        "set_app_setting",
        "a preference, not a calendar edit: its table has no undo triggers",
    ),
    (
        "set_todo_split_threshold",
        "an app setting like the theme: not a calendar edit",
    ),
    (
        "replace_value",
        "a migration rewrite, and an undo barrier (one value of replace_values)",
    ),
    (
        "replace_values",
        "a migration rewrite: older steps hold the old shape, so it cuts the history",
    ),
    (
        "apply_edits_unlogged",
        "a registration-time migration batch: an undo barrier like replace_values",
    ),
];

/// Public methods that are neither mutators nor unlogged writers: `&mut self`
/// methods that replay, and `&self` methods that run SQL without writing the
/// database.
const NOT_A_WRITE: [(&str, &str); 3] = [
    ("undo", "replays steps; it is not a step itself"),
    ("undo_if", "undo, when the newest step is the one asked for"),
    ("backup_to", "VACUUM INTO writes a file, not the database"),
];

/// Every public `&mut self` method of the store either opens an undo step,
/// calls one that does, or is on the [`UNLOGGED`] allowlist, so a writer
/// cannot go unseen. The allowlists must not go stale either.
fn assert_every_mutating_method_is_accounted_for() {
    let methods = mutating_methods();
    assert!(
        methods.len() > 40,
        "the scan found only {} methods; did the source layout change?",
        methods.len()
    );
    let openers: Vec<&str> = methods
        .iter()
        .filter(|m| m.opens_step)
        .map(|m| m.name.as_str())
        .collect();
    let allowed = |name: &str| {
        UNLOGGED.iter().any(|(n, _)| *n == name) || NOT_A_WRITE.iter().any(|(n, _)| *n == name)
    };
    let unaccounted: Vec<&str> = methods
        .iter()
        .filter(|m| !m.opens_step && !allowed(&m.name))
        .filter(|m| !delegates_to_opener(&m.body, &openers))
        .map(|m| m.name.as_str())
        .collect();
    assert!(
        unaccounted.is_empty(),
        "public &mut self methods that neither open an undo step, only call one that does \
         (without running SQL or a transaction themselves), nor are listed in UNLOGGED: \
         {unaccounted:?}"
    );
    // A public `&self` method that writes would escape the scan above.
    let shared = shared_writers();
    let shared_unaccounted: Vec<&str> = shared
        .iter()
        .filter(|m| !allowed(&m.name))
        .map(|m| m.name.as_str())
        .collect();
    assert!(
        shared_unaccounted.is_empty(),
        "public &self methods that execute SQL or open a transaction and are not \
         listed in NOT_A_WRITE: {shared_unaccounted:?}"
    );
    for (name, _) in UNLOGGED.iter().chain(&NOT_A_WRITE) {
        let method = methods.iter().chain(&shared).find(|m| m.name == *name);
        assert!(
            method.is_some_and(|m| !m.opens_step),
            "{name} is on an allowlist but is not a writing method without a step"
        );
    }
}

/// A method that calls an opener but also writes outside the step is not
/// accounted for: delegation only counts when the body writes nothing itself.
#[test]
fn a_delegating_method_that_also_writes_is_not_accounted_for() {
    let openers = ["move_item"];
    let good = "    pub fn move_all(&mut self) -> Result<()> {\n        self.move_item(1)\n    }";
    assert!(delegates_to_opener(good, &openers));
    for write in [
        "self.conn.execute(\"DELETE FROM items\", [])?;",
        "self.conn.execute_batch(\"DELETE FROM items\")?;",
        "let tx = self.conn.transaction()?;",
    ] {
        let bad = format!(
            "    pub fn move_all(&mut self) -> Result<()> {{\n        {write}\n        self.move_item(1)\n    }}"
        );
        assert!(!delegates_to_opener(&bad, &openers), "{write}");
    }
    // A comment that names a write is not a write.
    let commented = "    pub fn move_all(&mut self) {\n        // not self.conn.execute( here\n        self.move_item(1)\n    }";
    assert!(delegates_to_opener(commented, &openers));
    // No opener called: not delegation.
    assert!(!delegates_to_opener("    pub fn x(&mut self) {}", &openers));
}

/// The snapshot reads its table list from the schema, so it covers the tables
/// that were once missing from a hard-coded list.
#[test]
fn undo_snapshot_covers_every_user_table() {
    let w = world();
    let tables: Vec<String> = snapshot(&w.s).into_keys().collect();
    for table in [
        "items",
        "todos",
        "collection_entries",
        "todo_fill_skips",
        "search_fts",
    ] {
        assert!(tables.iter().any(|t| t == table), "{table} in {tables:?}");
    }
    assert!(tables.iter().all(|t| !t.starts_with("undo_")));
    // The world fills them, so a missing restore would show.
    let rows = snapshot(&w.s);
    for table in ["collection_entries", "todo_fill_skips", "search_fts"] {
        assert!(!rows[table].is_empty(), "{table} has rows");
    }
}

// --- the value rewrite barrier ---------------------------------------------

/// A value rewrite (`replace_values`, D56) writes outside any undo step. Steps
/// recorded before it hold inverse SQL for the old shape of the value, so it
/// is a barrier: `undo` never reaches behind it.
#[test]
fn undo_stops_at_a_value_rewrite_barrier() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Gym", "2026-10-12", 600, 60))
        .unwrap();
    s.set_field(
        &id,
        None,
        "p",
        "plan",
        Phase::Plan,
        &FieldValue::Text("old shape".into()),
    )
    .unwrap();
    s.set_note(&id, None, "before").unwrap();
    assert_eq!(undo_step_count(&s), 3);

    // The rewrite.
    let values = s.plugin_values("p").unwrap();
    let new = FieldValue::Number(7.0);
    s.replace_values("p", &[(&values[0], &new)]).unwrap();
    assert_eq!(s.plugin_values("p").unwrap()[0].value, new);

    // Nothing behind the barrier can be undone: the same answer as an empty
    // history, and no change.
    let after_rewrite = snapshot(&s);
    assert_eq!(s.next_undo_label().unwrap(), None);
    assert_eq!(s.undo().unwrap(), None);
    assert_eq!(snapshot(&s), after_rewrite);

    // Steps recorded after the barrier undo normally, down to the barrier.
    s.set_note(&id, None, "after").unwrap();
    s.update_item(&id, &rename("Gym!")).unwrap();
    assert_eq!(s.undo().unwrap().unwrap().label, "Edit item");
    assert_eq!(s.undo().unwrap().unwrap().label, "Edit note");
    assert_eq!(s.undo().unwrap(), None, "the barrier");
    assert_eq!(s.next_undo_label().unwrap(), None);
    assert_eq!(s.get_note(&id, None).unwrap().as_deref(), Some("before"));
    assert_eq!(s.plugin_values("p").unwrap()[0].value, new, "kept");
    assert!(s.get_item(&id).unwrap().is_some());
}

/// A rewrite that fails writes nothing, so it cuts nothing; and one with
/// nothing to replace is not a rewrite.
#[test]
fn undo_survives_a_failed_or_empty_value_rewrite() {
    let mut s = Store::open_in_memory().unwrap();
    s.set_setting("p", "days", &FieldValue::Text("mon".into()))
        .unwrap();
    let values = s.plugin_values("p").unwrap();
    let gone = diurna_store::StoredValue {
        key: "missing".into(),
        ..values[0].clone()
    };
    let new = FieldValue::Number(1.0);
    let label = s.next_undo_label().unwrap();
    assert_eq!(label.as_deref(), Some("Change setting"));
    let result = s.replace_values("p", &[(&gone, &new)]);
    assert!(
        matches!(result, Err(StoreError::InvalidPluginData(_))),
        "{result:?}"
    );
    assert_eq!(s.plugin_values("p").unwrap(), values);
    assert_eq!(s.next_undo_label().unwrap(), label);
    let result = s.replace_values("p", &[(&values[0], &FieldValue::Number(f64::NAN))]);
    assert!(
        matches!(result, Err(StoreError::InvalidPluginData(_))),
        "{result:?}"
    );
    assert_eq!(s.plugin_values("p").unwrap(), values);
    assert_eq!(s.next_undo_label().unwrap(), label);
    s.replace_values("p", &[]).unwrap();
    assert_eq!(s.plugin_values("p").unwrap(), values);
    assert_eq!(
        s.next_undo_label().unwrap().as_deref(),
        Some("Change setting")
    );
    assert_eq!(s.undo().unwrap().unwrap().label, "Change setting");
}

#[test]
fn the_step_a_connection_committed_is_its_own_when_another_commits_after() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    let mut a = Store::open(&path).unwrap();
    let mut b = Store::open(&path).unwrap();

    // Nothing committed yet on this connection.
    assert_eq!(a.committed_step(), None);

    a.add_todo("From A").unwrap();
    let a_step = a.next_undo().unwrap().unwrap().id;
    // Another connection commits after A's change, before A asks.
    b.add_todo("From B").unwrap();
    let b_step = b.next_undo().unwrap().unwrap().id;
    assert_ne!(a_step, b_step);

    assert_eq!(a.next_undo().unwrap().unwrap().id, b_step, "newest overall");
    assert_eq!(a.committed_step(), Some(a_step), "A's own step");
    assert_eq!(
        a.committed_step(),
        Some(a_step),
        "reading does not clear it"
    );
    a.forget_committed_step();
    assert_eq!(a.committed_step(), None);
    assert_eq!(b.committed_step(), Some(b_step));
}

#[test]
fn a_change_that_logged_nothing_commits_no_step() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store.add_todo("Task").unwrap();
    assert!(store.committed_step().is_some());
    store.forget_committed_step();
    // Setting the text it already has changes no row, so the step is dropped.
    store.set_todo_text(&id, "Task").unwrap();
    assert_eq!(store.committed_step(), None);
}

#[test]
fn a_step_that_logged_nothing_does_not_erase_the_one_committed_before_it() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store.add_todo("Task").unwrap();
    let step = store.next_undo().unwrap().unwrap().id;
    // A later no-op step (nothing logged, so it is dropped).
    store.set_todo_text(&id, "Task").unwrap();
    assert_eq!(store.committed_step(), Some(step));
}
