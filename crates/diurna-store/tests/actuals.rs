//! Integration tests for actuals and the live timer (`actuals_*`, `timer_*`).

mod common;

use common::{d, new_item, running_date};
use diurna_core::{Date, Rule, Span};
use diurna_store::{EditScope, ItemEdit, NewItem, Store, StoreError};

const MINUTE: i64 = 60_000;

/// Local midnight in a time zone one hour ahead of UTC.
fn midnight(date: Date) -> i64 {
    date.to_epoch_days() * 86_400_000 - 60 * MINUTE
}

/// The instant `min` minutes after local midnight of `date`.
fn at(date: &str, min: i64) -> i64 {
    midnight(d(date)) + min * MINUTE
}

fn one_off(s: &mut Store, title: &str, date: &str, start_min: i32, dur_min: i32) -> String {
    s.create_item(&new_item(title, date, start_min, dur_min))
        .unwrap()
}

/// A daily series at 07:00 for half an hour.
fn daily(s: &mut Store, title: &str, date: &str) -> String {
    s.create_item(&NewItem {
        recur: Some(Rule::Daily),
        ..new_item(title, date, 420, 30)
    })
    .unwrap()
}

#[test]
fn actuals_log_edit_get_and_clear() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    let day = d("2026-10-11");
    assert_eq!(s.get_actual(&id, day).unwrap(), None);

    s.set_actual(&id, day, Span::new(430, 480)).unwrap();
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(430, 480)));

    // Logging again edits it.
    s.set_actual(&id, day, Span::new(435, 500)).unwrap();
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(435, 500)));

    assert!(s.clear_actual(&id, day).unwrap());
    assert_eq!(s.get_actual(&id, day).unwrap(), None);
    // Clearing nothing is fine and says so.
    assert!(!s.clear_actual(&id, day).unwrap());
}

#[test]
fn actuals_may_cross_midnight() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Late shift", "2026-10-11", 1380, 120);
    let day = d("2026-10-11");
    s.set_actual(&id, day, Span::new(1390, 1500)).unwrap();
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(1390, 1500)));
}

#[test]
fn actuals_reject_spans_that_do_not_end_after_they_start() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    let day = d("2026-10-11");
    s.set_actual(&id, day, Span::new(430, 480)).unwrap();
    for bad in [Span::new(500, 500), Span::new(500, 400)] {
        assert!(matches!(
            s.set_actual(&id, day, bad),
            Err(StoreError::InvalidActual { .. })
        ));
    }
    // The earlier actual is untouched.
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(430, 480)));
}

#[test]
fn actuals_need_an_item_and_an_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let span = Span::new(10, 20);
    assert!(matches!(
        s.set_actual("nope", d("2026-10-11"), span),
        Err(StoreError::ItemNotFound(_))
    ));

    let once = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    assert!(matches!(
        s.set_actual(&once, d("2026-10-12"), span),
        Err(StoreError::NotAnOccurrence { .. })
    ));

    let gym = daily(&mut s, "Gym", "2026-10-05");
    assert!(matches!(
        s.set_actual(&gym, d("2026-10-04"), span),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    s.skip(&gym, d("2026-10-07")).unwrap();
    assert!(matches!(
        s.set_actual(&gym, d("2026-10-07"), span),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    s.set_actual(&gym, d("2026-10-08"), span).unwrap();
}

#[test]
fn actuals_appear_in_occurrence_results() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let once = one_off(&mut s, "Run", "2026-10-06", 600, 30);
    s.set_actual(&gym, d("2026-10-06"), Span::new(425, 470))
        .unwrap();
    s.set_actual(&once, d("2026-10-06"), Span::new(610, 650))
        .unwrap();

    let got: Vec<_> = s
        .occurrences(d("2026-10-05"), d("2026-10-07"))
        .unwrap()
        .into_iter()
        .map(|o| (o.item_id == gym, o.date.to_string(), o.actual))
        .collect();
    assert_eq!(
        got,
        [
            (true, "2026-10-05".to_string(), None),
            (true, "2026-10-06".to_string(), Some(Span::new(425, 470))),
            (false, "2026-10-06".to_string(), Some(Span::new(610, 650))),
            (true, "2026-10-07".to_string(), None),
        ]
    );
}

#[test]
fn actuals_show_on_the_lookback_day_and_stay_with_their_own_date() {
    let mut s = Store::open_in_memory().unwrap();
    let night = one_off(&mut s, "Late shift", "2026-10-10", 1380, 120);
    s.set_actual(&night, d("2026-10-10"), Span::new(1385, 1490))
        .unwrap();
    // Querying only the 11th looks one day back and finds the 10th's item.
    let got = s.occurrences(d("2026-10-11"), d("2026-10-11")).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].date, d("2026-10-10"));
    assert_eq!(got[0].actual, Some(Span::new(1385, 1490)));
}

#[test]
fn actuals_are_deleted_with_their_item() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    s.set_actual(&id, d("2026-10-11"), Span::new(430, 480))
        .unwrap();
    s.delete_item(&id).unwrap();
    assert_eq!(s.get_actual(&id, d("2026-10-11")).unwrap(), None);
}

#[test]
fn actuals_logging_stops_a_timer_on_the_same_occurrence_only() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    s.start_timer(&gym, d("2026-10-06"), at("2026-10-06", 430), midnight)
        .unwrap();

    // Another day of the same series: the timer stays.
    s.set_actual(&gym, d("2026-10-07"), Span::new(10, 20))
        .unwrap();
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-06"));

    // The running day: the entered span wins and the timer goes.
    s.set_actual(&gym, d("2026-10-06"), Span::new(425, 470))
        .unwrap();
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(
        s.get_actual(&gym, d("2026-10-06")).unwrap(),
        Some(Span::new(425, 470))
    );
}

#[test]
fn actuals_refuse_a_detached_day_of_the_series() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let day = d("2026-10-06");
    let copy = s
        .edit_occurrence(&gym, day, EditScope::This, &ItemEdit::default())
        .unwrap();

    // The day now belongs to the copy: the series no longer occurs on it.
    match s.set_actual(&gym, day, Span::new(10, 20)) {
        Err(StoreError::NotAnOccurrence { item_id, date }) => {
            assert_eq!(item_id, gym);
            assert_eq!(date, day);
        }
        other => panic!("expected NotAnOccurrence, got {other:?}"),
    }
    assert_eq!(s.get_actual(&gym, day).unwrap(), None);
    // The copy takes the actual.
    s.set_actual(&copy, day, Span::new(10, 20)).unwrap();
    assert_eq!(s.get_actual(&copy, day).unwrap(), Some(Span::new(10, 20)));
}

#[test]
fn actuals_logging_on_one_item_leaves_another_items_timer_running() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let run = one_off(&mut s, "Run", "2026-10-06", 600, 30);
    let day = d("2026-10-06");
    s.start_timer(&gym, day, at("2026-10-06", 430), midnight)
        .unwrap();

    // Same day, different item: the timer is not on this occurrence.
    s.set_actual(&run, day, Span::new(600, 630)).unwrap();
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-06"));
    assert_eq!(s.get_actual(&gym, day).unwrap(), None);
    assert_eq!(s.get_actual(&run, day).unwrap(), Some(Span::new(600, 630)));
}

#[test]
fn timer_stop_turns_the_elapsed_time_into_the_days_actual() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    let day = d("2026-10-11");
    assert_eq!(s.running_item().unwrap(), None);

    let stopped = s.start_timer(&id, day, at("2026-10-11", 430), midnight);
    assert_eq!(stopped.unwrap(), None);
    let timer = s.get_item(&id).unwrap().unwrap().running.unwrap();
    assert_eq!(timer.date, day);
    assert_eq!(timer.since_ms, at("2026-10-11", 430));
    assert_eq!(s.running_item().unwrap().map(|i| i.id), Some(id.clone()));

    let stopped = s
        .stop_timer(&id, at("2026-10-11", 475), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.date, day);
    assert_eq!(stopped.actual, Span::new(430, 475));
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(430, 475)));
    assert_eq!(running_date(&s, &id), None);
    assert_eq!(s.running_item().unwrap(), None);
}

#[test]
fn timer_rounds_to_the_nearest_minute_and_lasts_at_least_one() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    let day = d("2026-10-11");

    // 430:20 -> 430 and 475:30 -> 476 (halves round up).
    let start = at("2026-10-11", 430) + 20_000;
    let end = at("2026-10-11", 475) + 30_000;
    s.start_timer(&id, day, start, midnight).unwrap();
    let stopped = s.stop_timer(&id, end, midnight).unwrap().unwrap();
    assert_eq!(stopped.actual, Span::new(430, 476));

    // Stopping within the same minute gives one minute, not an empty span.
    s.start_timer(&id, day, at("2026-10-11", 500), midnight)
        .unwrap();
    let stopped = s
        .stop_timer(&id, at("2026-10-11", 500) + 10_000, midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(500, 501));

    // Stopping before the start (clock set back) also gives one minute.
    s.start_timer(&id, day, at("2026-10-11", 600), midnight)
        .unwrap();
    let stopped = s
        .stop_timer(&id, at("2026-10-11", 590), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(600, 601));
    // Each stop replaced the previous actual.
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(600, 601)));
}

#[test]
fn timer_running_past_midnight_gives_a_span_past_1440() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Late shift", "2026-10-11", 1380, 120);
    let day = d("2026-10-11");
    s.start_timer(&id, day, at("2026-10-11", 1430), midnight)
        .unwrap();
    // 00:20 the next day, still counted from the occurrence date's midnight.
    let stopped = s
        .stop_timer(&id, at("2026-10-12", 20), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(1430, 1460));
}

#[test]
fn timer_uses_the_midnight_of_the_occurrence_date() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    // A daylight-saving style day: local midnight on the 7th is an hour later
    // than a plain 24 hours after the 6th's.
    let shifted = |date: Date| {
        midnight(date)
            + if date >= d("2026-10-07") {
                60 * MINUTE
            } else {
                0
            }
    };
    let start = shifted(d("2026-10-07")) + 430 * MINUTE;
    s.start_timer(&gym, d("2026-10-07"), start, shifted)
        .unwrap();
    let stopped = s
        .stop_timer(&gym, start + 45 * MINUTE, shifted)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(430, 475));
}

#[test]
fn timer_across_the_autumn_change_counts_real_elapsed_time() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Night", "2026-10-25", 1380, 120);
    let day = d("2026-10-25");
    // The clocks go back an hour during the night: the day's first instant is
    // epoch 0 here, and a timer from 23:00 stopped when the wall clock reads
    // 01:30 has really run 3.5 hours, so it ends at 02:30 of the next day.
    let midnight = |_: Date| 0;
    let since = 1380 * MINUTE;
    s.start_timer(&id, day, since, midnight).unwrap();
    let stopped = s
        .stop_timer(&id, since + 210 * MINUTE, midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(1380, 1590));
    assert_eq!(stopped.actual.end - stopped.actual.start, 210);
    assert_eq!(s.get_actual(&id, day).unwrap(), Some(Span::new(1380, 1590)));
}

#[test]
fn timer_start_stops_and_converts_any_other_running_timer() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let run = one_off(&mut s, "Run", "2026-10-06", 600, 30);

    s.start_timer(&gym, d("2026-10-06"), at("2026-10-06", 425), midnight)
        .unwrap();
    // Starting the run, an hour later, converts the gym timer first.
    let stopped = s
        .start_timer(&run, d("2026-10-06"), at("2026-10-06", 485), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.date, d("2026-10-06"));
    assert_eq!(stopped.actual, Span::new(425, 485));
    assert_eq!(
        s.get_actual(&gym, d("2026-10-06")).unwrap(),
        Some(Span::new(425, 485))
    );
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(running_date(&s, &run).as_deref(), Some("2026-10-06"));
    assert_eq!(s.running_item().unwrap().map(|i| i.id), Some(run));
}

#[test]
fn timer_start_converts_the_other_timer_with_its_own_dates_midnight() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let run = one_off(&mut s, "Run", "2026-10-07", 600, 30);
    s.start_timer(&gym, d("2026-10-06"), at("2026-10-06", 1400), midnight)
        .unwrap();
    // The next morning the user starts the run; the gym timer belongs to the 6th.
    s.start_timer(&run, d("2026-10-07"), at("2026-10-07", 30), midnight)
        .unwrap();
    assert_eq!(
        s.get_actual(&gym, d("2026-10-06")).unwrap(),
        Some(Span::new(1400, 1470))
    );
}

#[test]
fn timer_start_on_the_running_item_the_same_day_is_a_no_op() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    let day = d("2026-10-11");
    s.start_timer(&id, day, at("2026-10-11", 430), midnight)
        .unwrap();
    let stopped = s
        .start_timer(&id, day, at("2026-10-11", 440), midnight)
        .unwrap();
    assert_eq!(stopped, None);
    assert_eq!(s.get_actual(&id, day).unwrap(), None);
    let since = s.get_item(&id).unwrap().unwrap().running.unwrap().since_ms;
    assert_eq!(since, at("2026-10-11", 430));
}

#[test]
fn timer_start_on_another_day_stops_the_own_timer_and_records_it() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    s.start_timer(&gym, d("2026-10-06"), at("2026-10-06", 430), midnight)
        .unwrap();
    let stopped = s
        .start_timer(&gym, d("2026-10-07"), at("2026-10-07", 10), midnight)
        .unwrap()
        .expect("the timer of the 6th was stopped");
    assert_eq!(stopped.date, d("2026-10-06"));
    assert_eq!(stopped.actual, Span::new(430, 1450));
    assert_eq!(
        s.get_actual(&gym, d("2026-10-06")).unwrap(),
        Some(Span::new(430, 1450))
    );
    let timer = s.get_item(&gym).unwrap().unwrap().running.unwrap();
    assert_eq!(
        (timer.date, timer.since_ms),
        (d("2026-10-07"), at("2026-10-07", 10))
    );
}

#[test]
fn timer_restart_on_another_day_undoes_in_one_step() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    s.start_timer(&gym, d("2026-10-06"), at("2026-10-06", 430), midnight)
        .unwrap();
    let steps = common::undo_step_count(&s);
    s.start_timer(&gym, d("2026-10-07"), at("2026-10-07", 10), midnight)
        .unwrap();
    assert_eq!(common::undo_step_count(&s), steps + 1);
    s.undo().unwrap().unwrap();
    assert_eq!(s.get_actual(&gym, d("2026-10-06")).unwrap(), None);
    let timer = s.get_item(&gym).unwrap().unwrap().running.unwrap();
    assert_eq!(
        (timer.date, timer.since_ms),
        (d("2026-10-06"), at("2026-10-06", 430))
    );
}

#[test]
fn timer_stop_without_a_timer_does_nothing() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Run", "2026-10-11", 420, 45);
    assert_eq!(s.stop_timer(&id, 1, midnight).unwrap(), None);
    assert_eq!(s.get_actual(&id, d("2026-10-11")).unwrap(), None);
    assert!(matches!(
        s.stop_timer("nope", 1, midnight),
        Err(StoreError::ItemNotFound(_))
    ));
}

#[test]
fn timer_start_checks_the_occurrence_before_stopping_anything() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let run = one_off(&mut s, "Run", "2026-10-06", 600, 30);
    s.start_timer(&gym, d("2026-10-06"), at("2026-10-06", 425), midnight)
        .unwrap();

    assert!(matches!(
        s.start_timer(&run, d("2026-10-09"), at("2026-10-06", 485), midnight),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    assert!(matches!(
        s.start_timer("nope", d("2026-10-06"), 0, midnight),
        Err(StoreError::ItemNotFound(_))
    ));
    // Nothing happened to the running gym timer.
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-06"));
    assert_eq!(s.get_actual(&gym, d("2026-10-06")).unwrap(), None);
}

#[test]
fn timer_detach_hands_the_running_timer_to_the_copy() {
    // The timer follows the occurrence through a scoped edit, so a later stop
    // on the copy writes the actual there.
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    let day = d("2026-10-06");
    s.start_timer(&gym, day, at("2026-10-06", 430), midnight)
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, day, EditScope::This, &ItemEdit::default())
        .unwrap();
    let stopped = s
        .stop_timer(&copy, at("2026-10-06", 460), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(430, 460));
    assert_eq!(s.get_actual(&copy, day).unwrap(), Some(Span::new(430, 460)));
}

#[test]
fn timer_rounds_halves_up_before_midnight_like_math_round() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Late shift", "2026-10-11", 0, 60);
    let day = d("2026-10-11");
    // 90 s before midnight is -1.5 minutes, which Math.round makes -1.
    let start = midnight(day) - 90_000;
    s.start_timer(&id, day, start, midnight).unwrap();
    let stopped = s
        .stop_timer(&id, at("2026-10-11", 10), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(-1, 10));
}

#[test]
fn timer_rounds_negative_offsets_to_the_nearest_minute() {
    let mut s = Store::open_in_memory().unwrap();
    let id = one_off(&mut s, "Late shift", "2026-10-11", 0, 60);
    let day = d("2026-10-11");
    // 100 s before midnight is -1.67 minutes, which rounds to -2; truncating
    // the division would give -1.
    let start = midnight(day) - 100_000;
    s.start_timer(&id, day, start, midnight).unwrap();
    let stopped = s
        .stop_timer(&id, at("2026-10-11", 10), midnight)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(-2, 10));
}

#[test]
fn actuals_on_a_detached_copy_appear_in_occurrences_and_follow_a_move() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = daily(&mut s, "Gym", "2026-10-05");
    s.set_actual(&gym, d("2026-10-06"), Span::new(425, 470))
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-06"), EditScope::This, &ItemEdit::default())
        .unwrap();

    let find = |s: &Store, day: &str| {
        s.occurrences(d(day), d(day))
            .unwrap()
            .into_iter()
            .filter(|o| o.item_id == copy && o.date == d(day))
            .map(|o| o.actual)
            .collect::<Vec<_>>()
    };
    // The detach took the actual with it, so the series' own day has none.
    assert_eq!(find(&s, "2026-10-06"), [Some(Span::new(425, 470))]);
    let series_day: Vec<_> = s
        .occurrences(d("2026-10-06"), d("2026-10-06"))
        .unwrap()
        .into_iter()
        .filter(|o| o.item_id == gym && o.date == d("2026-10-06"))
        .collect();
    assert!(series_day.is_empty());

    // Moving the copy moves its actual with it.
    s.move_single(&copy, d("2026-10-09")).unwrap();
    assert_eq!(find(&s, "2026-10-06"), Vec::<Option<Span>>::new());
    assert_eq!(find(&s, "2026-10-09"), [Some(Span::new(425, 470))]);
}
