//! Occupied time: `apply_occupied` (`occupied_*`).

mod common;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use common::native;
use diurna_host::{apply_occupied, Registry};
use diurna_sdk::prelude::*;

fn day() -> Date {
    Date::new(2026, 10, 12).unwrap()
}

fn item(id: &str, type_id: &str, planned: Span) -> Item {
    Item::new(id, type_id, id, day(), planned)
}

/// 30 minutes before every item, any type.
struct Commute;
impl Plugin for Commute {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("commute", "Commute", "0.1.0")
            .extension(ExtensionDef::new("before").applies_to(["*"]))
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        vec![Attachment::new(
            "commute",
            Span::new(item.planned.start - 30, item.planned.start),
        )]
    }
}

/// 15 minutes after items of type `x/event` only.
struct Cooldown;
impl Plugin for Cooldown {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("cooldown", "Cooldown", "0.1.0")
            .extension(ExtensionDef::new("after").applies_to(["x/event"]))
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        vec![Attachment::new(
            "cooldown",
            Span::new(item.planned.end, item.planned.end + 15),
        )]
    }
}

/// Labels its attachment with whether it saw other plugins' attachments.
struct Spy;
impl Plugin for Spy {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("spy", "Spy", "0.1.0").extension(ExtensionDef::new("peek").applies_to(["*"]))
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        let label = if item.occupied == item.planned {
            "bare"
        } else {
            "saw attachments"
        };
        vec![Attachment::new(label, Span::new(0, 0))]
    }
}

/// Zero-length and far-away attachments.
struct Odd;
impl Plugin for Odd {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("odd", "Odd", "0.1.0").extension(ExtensionDef::new("odd").applies_to(["*"]))
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        if item.title == "far" {
            vec![Attachment::new("later", Span::new(900, 960))]
        } else {
            // Empty: ignored even though it lies outside the plan.
            vec![Attachment::new("nothing", Span::new(5, 5))]
        }
    }
}

// Attaches 20 minutes after every item until `FAIL` is set, then panics.
common::tail_plugin!(Flaky, "flaky", 20, FAIL, FLAKY_CALLS);

fn registry_with(add: impl FnOnce(&Registry)) -> Registry {
    let registry = Registry::new();
    add(&registry);
    registry
}

#[test]
fn occupied_hull_covers_pre_and_post_attachments() {
    let registry = registry_with(|r| {
        r.register(native::<Commute>()).unwrap();
        r.register(native::<Cooldown>()).unwrap();
    });
    let mut items = vec![item("a", "x/event", Span::new(540, 600))];
    let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();

    assert_eq!(items[0].planned, Span::new(540, 600));
    assert_eq!(items[0].occupied, Span::new(510, 615));
    assert!(occupancy.stale.is_empty());
}

#[test]
fn occupied_attachments_report_their_origin_in_registration_order() {
    let registry = registry_with(|r| {
        r.register(native::<Commute>()).unwrap();
        r.register(native::<Cooldown>()).unwrap();
    });
    let mut items = vec![item("a", "x/event", Span::new(540, 600))];
    let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();

    let got: Vec<_> = occupancy.attachments[0]
        .iter()
        .map(|a| {
            (
                a.plugin.as_str(),
                a.extension.as_str(),
                a.label.as_str(),
                a.span,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("commute", "commute/before", "commute", Span::new(510, 540)),
            (
                "cooldown",
                "cooldown/after",
                "cooldown",
                Span::new(600, 615)
            ),
        ]
    );
}

#[test]
fn occupied_item_without_extensions_occupies_its_plan() {
    let mut items = vec![item("a", "x/event", Span::new(540, 600))];
    items[0].occupied = Span::new(0, 1); // stale value from an earlier pass
    let occupancy = apply_occupied(&Registry::new(), 0, &mut items, &Default::default()).unwrap();
    assert_eq!(items[0].occupied, Span::new(540, 600));
    assert_eq!(occupancy.attachments, vec![vec![]]);
}

#[test]
fn occupied_applies_to_star_and_specific_types() {
    let registry = registry_with(|r| {
        r.register(native::<Commute>()).unwrap();
        r.register(native::<Cooldown>()).unwrap();
    });
    let mut items = vec![
        item("event", "x/event", Span::new(540, 600)),
        item("other", "x/other", Span::new(540, 600)),
    ];
    apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();

    // `*` reaches both, `x/event` only the event.
    assert_eq!(items[0].occupied, Span::new(510, 615));
    assert_eq!(items[1].occupied, Span::new(510, 600));
}

#[test]
fn occupied_extensions_get_the_plan_only_not_each_others_attachments() {
    let registry = registry_with(|r| {
        // Registered after Commute, so it would see 510..600 if the input
        // accumulated.
        r.register(native::<Commute>()).unwrap();
        r.register(native::<Spy>()).unwrap();
    });
    let mut items = vec![item("a", "x/event", Span::new(540, 600))];
    let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(occupancy.attachments[0][1].label, "bare");

    // Also when the item arrives with a stale occupied span.
    items[0].occupied = Span::new(0, 1440);
    let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(occupancy.attachments[0][1].label, "bare");
    assert_eq!(items[0].occupied, Span::new(510, 600));
}

#[test]
fn occupied_ignores_empty_attachments_and_keeps_gaps() {
    let registry = registry_with(|r| r.register(native::<Odd>()).unwrap());
    let mut items = vec![
        item("near", "x/event", Span::new(540, 600)),
        item("far", "x/event", Span::new(540, 600)),
    ];
    // `far` is also the title used to pick the far attachment.
    items[1].title = "far".into();
    apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(items[0].occupied, Span::new(540, 600));
    assert_eq!(items[1].occupied, Span::new(540, 960));
}

#[test]
fn occupied_attachments_before_midnight_extend_into_the_previous_day() {
    let registry = registry_with(|r| r.register(native::<Commute>()).unwrap());
    let mut items = vec![item("early", "x/event", Span::new(10, 60))];
    apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(items[0].occupied, Span::new(-20, 60));
}

#[test]
fn occupied_failing_extension_uses_cached_attachments_and_healthy_ones_still_apply() {
    let registry = registry_with(|r| {
        r.register(native::<Flaky>()).unwrap();
        r.register(native::<Commute>()).unwrap();
    });
    let known = item("known", "x/event", Span::new(540, 600));
    let mut items = vec![known.clone()];
    let first = apply_occupied(&registry, 1, &mut items, &Default::default()).unwrap();
    assert!(first.stale.is_empty());
    assert_eq!(items[0].occupied, Span::new(510, 620));

    FAIL.store(true, SeqCst);
    let mut items = vec![known, item("new", "x/event", Span::new(700, 760))];
    let second = apply_occupied(&registry, 2, &mut items, &Default::default()).unwrap();
    FAIL.store(false, SeqCst);

    // The tail of the known item survives from the cache; the commute (a
    // healthy plugin) is recomputed for both; the new item never got a tail.
    assert_eq!(items[0].occupied, Span::new(510, 620));
    assert_eq!(items[1].occupied, Span::new(670, 760));
    assert_eq!(second.stale.len(), 1);
    assert_eq!(second.stale[0].plugin, "flaky");
    assert_eq!(second.stale[0].extension, "flaky/tail");
    assert!(second.stale[0]
        .error
        .as_deref()
        .unwrap()
        .contains("flaky down"));
    assert_eq!(
        registry.health("commute").unwrap(),
        diurna_host::Health::Healthy
    );
}

#[test]
fn occupied_paused_extension_is_stale_and_keeps_serving_the_cache() {
    // A separate plugin type so `FAIL` of the other test is not shared.
    common::tail_plugin!(Fragile, "fragile", 5, DOWN, FRAGILE_CALLS);
    let registry = registry_with(|r| r.register(native::<Fragile>()).unwrap());
    let base = item("a", "x/event", Span::new(540, 600));
    apply_occupied(&registry, 0, &mut [base.clone()], &Default::default()).unwrap();

    DOWN.store(true, SeqCst);
    for _ in 0..diurna_host::MAX_CONSECUTIVE_FAILURES + 1 {
        let mut items = vec![base.clone()];
        let outcome = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
        assert_eq!(outcome.stale.len(), 1);
        assert_eq!(items[0].occupied, Span::new(540, 605));
    }
    assert!(matches!(
        registry.health("fragile").unwrap(),
        diurna_host::Health::Paused { .. }
    ));
}

#[test]
fn occupied_stale_attachments_follow_a_moved_item() {
    static DOWN: AtomicBool = AtomicBool::new(false);
    struct Wrap;
    impl Plugin for Wrap {
        const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("wrap", "Wrap", "0.1.0")
                .extension(ExtensionDef::new("wrap").applies_to(["*"]))
        }
        fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
            if DOWN.load(SeqCst) {
                panic!("down");
            }
            vec![
                Attachment::new(
                    "before",
                    Span::new(item.planned.start - 20, item.planned.start),
                ),
                Attachment::new("after", Span::new(item.planned.end, item.planned.end + 10)),
            ]
        }
    }
    let registry = registry_with(|r| r.register(native::<Wrap>()).unwrap());
    let mut items = vec![item("a", "x/event", Span::new(540, 600))];
    apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(items[0].occupied, Span::new(520, 610));

    // Moved later and made longer while the extension is down: the before
    // part follows the start, the after part follows the end.
    DOWN.store(true, SeqCst);
    let mut items = vec![item("a", "x/event", Span::new(700, 800))];
    let outcome = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(outcome.stale.len(), 1);
    assert_eq!(items[0].occupied, Span::new(680, 810));
    let spans: Vec<_> = outcome.attachments[0].iter().map(|a| a.span).collect();
    assert_eq!(spans, [Span::new(680, 700), Span::new(800, 810)]);
}

#[test]
fn occupied_attachments_past_midnight_extend_the_hull() {
    // A night 23:00 to 07:00 (next day) with a wake-up routine after it.
    struct Routine;
    impl Plugin for Routine {
        const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("routine", "Routine", "0.1.0")
                .extension(ExtensionDef::new("wake").applies_to(["x/night"]))
        }
        fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
            vec![Attachment::new(
                "wake",
                Span::new(item.planned.end, item.planned.end + 45),
            )]
        }
    }
    let registry = registry_with(|r| r.register(native::<Routine>()).unwrap());
    let mut items = vec![item("night", "x/night", Span::new(1380, 1860))];
    apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(items[0].occupied, Span::new(1380, 1905));
}

#[test]
fn occupied_with_actual_joins_against_the_plan_and_replaces_when_apart_from_it() {
    use diurna_host::{actual_replaces_plan, occupied_with_actual};
    let plan = Span::new(540, 600);
    let occupied = |attachments: &[Span], actual| {
        occupied_with_actual(plan, attachments.iter().copied(), actual)
    };
    assert_eq!(occupied(&[], None), plan);
    assert_eq!(
        occupied(&[], Some(Span::new(570, 660))),
        Span::new(540, 660)
    );
    assert_eq!(
        occupied(&[], Some(Span::new(500, 560))),
        Span::new(500, 600)
    );
    // Inside the plan: nothing changes.
    assert_eq!(occupied(&[], Some(Span::new(550, 580))), plan);
    // Joined: the attachments stay in the hull.
    let commute = Span::new(510, 540);
    assert_eq!(
        occupied(&[commute], Some(Span::new(570, 660))),
        Span::new(510, 660)
    );
    // An empty actual says nothing.
    assert_eq!(occupied(&[], Some(Span::new(900, 900))), plan);

    // The boundary is against the plan: touching joins, one minute of gap replaces.
    assert!(!actual_replaces_plan(plan, Some(Span::new(600, 660))));
    assert!(!actual_replaces_plan(plan, Some(Span::new(480, 540))));
    assert!(actual_replaces_plan(plan, Some(Span::new(601, 660))));
    assert!(actual_replaces_plan(plan, Some(Span::new(480, 539))));
    assert!(!actual_replaces_plan(plan, None));
    assert_eq!(
        occupied(&[], Some(Span::new(600, 660))),
        Span::new(540, 660)
    );
    assert_eq!(
        occupied(&[], Some(Span::new(601, 660))),
        Span::new(601, 660)
    );
    // Apart: the planned time is free, and the attachments given are the moved ones.
    assert_eq!(
        occupied(&[Span::new(871, 900)], Some(Span::new(900, 960))),
        Span::new(871, 960)
    );
}

#[test]
fn occupied_actual_apart_from_the_plan_takes_the_commute_with_it() {
    let registry = registry_with(|r| r.register(native::<Commute>()).unwrap());
    // Planned 09:00 to 10:00 with the commute 08:30 to 09:00; done 14:00 to 15:00,
    // so the commute is 13:30 to 14:00 (moved by the start delta, 300).
    let mut moved = item("m", "x/event", Span::new(540, 600));
    moved.actual = Some(Span::new(840, 900));
    let mut items = vec![moved];
    let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(occupancy.attachments[0][0].span, Span::new(810, 840));
    assert_eq!(items[0].occupied, Span::new(810, 900));
    assert_eq!(items[0].planned, Span::new(540, 600));
}

#[test]
fn occupied_actual_one_minute_from_the_plan_replaces_and_touching_joins() {
    let registry = registry_with(|r| r.register(native::<Commute>()).unwrap());
    let run = |actual: Span| {
        let mut one = item("o", "x/event", Span::new(540, 600));
        one.actual = Some(actual);
        let mut items = vec![one];
        let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
        (items[0].occupied, occupancy.attachments[0][0].span)
    };
    // Touching the end of the plan: joined, the commute stays at 08:30.
    assert_eq!(
        run(Span::new(600, 660)),
        (Span::new(510, 660), Span::new(510, 540))
    );
    // One minute later: replaced, the commute (a "before" attachment) moves by the start delta (+61).
    assert_eq!(
        run(Span::new(601, 660)),
        (Span::new(571, 660), Span::new(571, 601))
    );
}

#[test]
fn occupied_adds_the_actual_to_the_hull_of_plan_and_attachments() {
    let registry = registry_with(|r| r.register(native::<Commute>()).unwrap());
    // Night-like: planned 23:00 to 08:00, logged 02:00 to 10:00 (the next day's minutes).
    let mut night = item("n", "x/night", Span::new(1380, 1920));
    night.actual = Some(Span::new(1560, 2040));
    let mut items = vec![night];
    let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default()).unwrap();
    assert_eq!(items[0].occupied, Span::new(1350, 2040));
    // Joined: the commute stays where it was placed.
    assert_eq!(occupancy.attachments[0][0].span, Span::new(1350, 1380));
}
