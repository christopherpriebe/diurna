//! The context of a plugin's `upgrade` command (D56): its plan context, with
//! the history ranges for its own item types reaching back to the earliest
//! stored item of those types.

use diurna_host::{ContextBuilder, LogBuffer, Moment, NativeRuntime, Registry};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

/// A plugin with two item types and a 30 day history of both plus another
/// plugin's type.
struct Mig;

impl Plugin for Mig {
    const HOOKS: &'static [Hook] = &[Hook::Plan];

    fn describe() -> Info {
        Info::new("mig", "Mig", "0.1.0")
            .item_type(ItemType::new("a", "A", "#2f9e44"))
            .item_type(ItemType::new("b", "B", "#2f9e44"))
            .history(["mig/a", "core/event"], 30, 7)
            .history_range(["mig/b"], 5, 0)
            .setting(FieldDef::setting("limit", Kind::number()).default(FieldValue::Number(3.0)))
    }
}

fn today() -> Date {
    Date::new(2026, 10, 12).unwrap()
}

fn add(store: &mut Store, type_id: &str, title: &str, days_ago: i64) {
    let mut item = NewItem::one_off(
        type_id,
        title,
        today().add_days(-days_ago).unwrap(),
        600,
        30,
    );
    item.type_id = type_id.into();
    store.create_item(&item).unwrap();
}

fn titles(context: &Context) -> Vec<String> {
    let mut titles: Vec<String> = context.items.iter().map(|i| i.title.clone()).collect();
    titles.sort();
    titles
}

#[test]
fn upgrade_command_context_reaches_oldest_item() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "mig/a", "a-400", 400);
    add(&mut store, "mig/a", "a-10", 10);
    add(&mut store, "mig/b", "b-200", 200);
    add(&mut store, "mig/b", "b-3", 3);
    add(&mut store, "core/event", "event-300", 300);
    add(&mut store, "core/event", "event-20", 20);
    let registry = Registry::new();
    registry
        .register(NativeRuntime::<Mig>::with_log_buffer(&LogBuffer::default()).unwrap())
        .unwrap();
    let moment = Moment {
        today: today(),
        now: 600,
        now_ms: 0,
    };
    let builder = ContextBuilder::new(&registry, &store);

    // The plan context sees only what the request asks for.
    let plan = builder.pass(moment, &[], &["mig"], None).unwrap();
    assert_eq!(
        titles(&plan.plan_context("mig").unwrap().context),
        ["a-10", "b-3", "event-20"]
    );

    // The migration context reaches the oldest item of the plugin's own
    // types, in the ranges that cover them; other plugins' types are as asked.
    let context = builder.migration_context(moment, &[], "mig").unwrap();
    assert_eq!(
        titles(&context),
        ["a-10", "a-400", "b-200", "b-3", "event-20"]
    );

    // Everything else is the plan context's.
    let plan = plan.plan_context("mig").unwrap().context;
    assert_eq!(context.settings, plan.settings);
    assert_eq!(context.horizon_end, plan.horizon_end);
    assert_eq!(context.today, plan.today);

    // An unknown plugin is an error.
    assert!(builder.migration_context(moment, &[], "nope").is_err());
}

#[test]
fn upgrade_command_context_without_items_is_the_plan_context() {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry
        .register(NativeRuntime::<Mig>::with_log_buffer(&LogBuffer::default()).unwrap())
        .unwrap();
    let moment = Moment {
        today: today(),
        now: 600,
        now_ms: 0,
    };
    let context = ContextBuilder::new(&registry, &store)
        .migration_context(moment, &[], "mig")
        .unwrap();
    assert!(context.items.is_empty());
}
