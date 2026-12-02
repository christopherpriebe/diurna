//! Warm-up and cool-down (D39): proposal fields and the `timing` attachments.

use diurna_sdk::{in_span_window, SPAN_MIN};

use super::*;

/// The item a host would show for `p`: the proposal's data under `running`.
fn as_item(p: &Proposal) -> Item {
    let mut item = Item::new(
        "proposal:running:x",
        &p.type_id,
        &p.title,
        p.date,
        p.planned,
    );
    item.data.push(PluginData {
        plugin: "running".into(),
        plan: p.plan.clone(),
        actual: vec![],
    });
    item
}

#[test]
fn running_proposals_carry_warmup_and_timing_attaches_it() {
    let proposals = plan(&ctx(last_week()));
    assert!(!proposals.is_empty());
    for p in &proposals {
        assert_eq!(plan_text(p, "warmup"), Some(&FieldValue::Number(10.0)));
        assert_eq!(plan_text(p, "cooldown"), Some(&FieldValue::Number(5.0)));
        let got = Running::timing("running/prep", &as_item(p), &[]);
        assert_eq!(
            got,
            [
                Attachment::new("Warm-up", Span::new(p.planned.start - 10, p.planned.start)),
                Attachment::new("Cool-down", Span::new(p.planned.end, p.planned.end + 5)),
            ]
        );
    }
}

#[test]
fn running_warmup_and_cooldown_come_from_the_settings() {
    let settings = vec![num("warmup_minutes", 20.0), num("cooldown_minutes", 0.0)];
    let proposals = plan(&ctx_on("2026-10-19", 480, last_week(), settings));
    let p = &proposals[0];
    assert_eq!(plan_text(p, "warmup"), Some(&FieldValue::Number(20.0)));
    assert_eq!(plan_text(p, "cooldown"), None);
    assert_eq!(
        Running::timing("running/prep", &as_item(p), &[]),
        [Attachment::new(
            "Warm-up",
            Span::new(p.planned.start - 20, p.planned.start)
        )]
    );
}

#[test]
fn running_placement_leaves_room_for_the_attachments() {
    // Thursday's only gap is 70 minutes: enough for neither the 71-minute run
    // nor its 15 minutes of preparation, so the run moves to another day.
    let mut items = last_week();
    items.push(event("m1", "2026-10-22", 360, 540));
    items.push(event("m2", "2026-10-22", 610, 1260));
    let proposals = plan(&ctx(items));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_ne!(easy.date, d("2026-10-22"));
}

#[test]
fn running_timing_ignores_other_extensions_and_items_without_data() {
    let bare = Item::new(
        "x",
        "running/run",
        "Run",
        d("2026-10-22"),
        Span::new(600, 660),
    );
    assert!(Running::timing("running/prep", &bare, &[]).is_empty());
    assert!(
        Running::timing("running/other", &as_item(&plan(&ctx(last_week()))[0]), &[]).is_empty()
    );
}

#[test]
fn running_timing_clamps_huge_preparation_and_stays_in_the_span_window() {
    let mut item = Item::new(
        "x",
        "running/run",
        "Run",
        d("2026-10-22"),
        Span::new(600, 660),
    );
    item.data.push(PluginData {
        plugin: "running".into(),
        plan: vec![num("warmup", 1.0e12), num("cooldown", f64::MAX)],
        actual: vec![],
    });
    assert_eq!(
        Running::timing("running/prep", &item, &[]),
        [
            Attachment::new("Warm-up", Span::new(480, 600)),
            Attachment::new("Cool-down", Span::new(660, 780)),
        ]
    );
    // At the edge of the window an attachment that would leave it is omitted,
    // and nothing overflows.
    for planned in [
        Span::new(SPAN_MIN + 10, SPAN_MIN + 70),
        Span::new(i32::MIN, i32::MIN + 5),
        Span::new(i32::MAX - 5, i32::MAX),
    ] {
        item.planned = planned;
        assert!(Running::timing("running/prep", &item, &[])
            .iter()
            .all(|a| in_span_window(&a.span) && !a.span.is_empty()));
    }
    item.planned = Span::new(SPAN_MIN + 10, SPAN_MIN + 70);
    assert_eq!(
        Running::timing("running/prep", &item, &[]),
        [Attachment::new(
            "Cool-down",
            Span::new(SPAN_MIN + 70, SPAN_MIN + 190)
        )]
    );
}
