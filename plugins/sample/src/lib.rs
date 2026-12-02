//! A deliberately small sample plugin that touches every hook of the
//! `diurna:plugin` world, so the SDK's guest bindings and the host's WASM
//! runtime have something real to load.
//!
//! * `describe`: one item type (`sample/task`), one extension
//!   (`sample/buffer`, applied to every type), settings and two requested
//!   permissions (`net:example.org`, and `sample:bogus`, which no host knows).
//! * `timing`: `sample/buffer` attaches 10 minutes before an item.
//! * `plan`: proposes one standing `sample/task` for today. Flag settings
//!   exist to exercise failures in tests: `fail` returns an error, `panic`
//!   panics (a trap under WASM), `sleep` sleeps for an hour (which returns at
//!   once under the host's fixed clock), `loop` never returns (the host's
//!   fuel or deadline stops it) and `alloc` allocates 128 MiB (past the
//!   host's memory cap).
//! * `check`: warns about `sample/task` items longer than the `max_minutes`
//!   setting.
//! * `parse`: the keyword `sample` in quick-add text reads the rest as a
//!   `sample/task` (score 0.9, effort 5), taking the time the core read.
//! * `prepare`: the command `add-tag` ("Add tag") puts a new entry
//!   `Tag <n>` into the `sample/tags` collection.
//! * `upgrade`: a `max_minutes` stored as a duration (seconds) becomes the
//!   number of minutes; it is the example the `upgrade` hook is tested with.
//! * `summarize`: counts `sample/task` items, and lists the labels of the
//!   entries of its `sample/tags` collection when it has any (a collection
//!   snapshot arriving in the context, which the WASM tests check).
//!
//! Build the component with
//! `cargo build --target wasm32-wasip2 -p diurna-sample-plugin`.

use diurna_sdk::prelude::*;

/// The sample plugin.
pub struct Sample;

/// Default for the `max_minutes` setting.
const DEFAULT_MAX_MINUTES: f64 = 120.0;

/// Whether the flag setting `key` is on.
fn flag(ctx: &Context, key: &str) -> bool {
    matches!(ctx.setting(key), Some(FieldValue::Flag(true)))
}

/// The message of the `longlog` setting: `a` and 4096 two-byte characters.
fn long_message() -> String {
    format!("a{}", "\u{e9}".repeat(4096))
}

/// What the `alloc` setting allocates: twice the host's 64 MiB memory cap.
const ALLOC_BYTES: usize = 128 * 1024 * 1024;

impl Plugin for Sample {
    const HOOKS: &'static [Hook] = &[
        Hook::Timing,
        Hook::Plan,
        Hook::Check,
        Hook::Summarize,
        Hook::Parse,
        Hook::Command,
        Hook::Upgrade,
    ];

    fn describe() -> Info {
        let mut info = Info::new("sample", "Sample", "0.1.0")
            .item_type(
                ItemType::new("task", "Sample task", "#1c7ed6")
                    .default_minutes(30)
                    .field("effort", Kind::number().range(1.0, 10.0), Phase::Both),
            )
            .extension(ExtensionDef {
                id: "buffer".into(),
                applies_to: vec![diurna_sdk::ALL_TYPES.into()],
                fields: vec![FieldDef::new(
                    "minutes",
                    Kind::number().unit("min"),
                    Phase::Plan,
                )],
            })
            .collection(CollectionDef::new("tags", "Tags", "label").field("label", Kind::text()))
            .command(CommandDef::new("add-tag", "Add tag").keywords(["tag", "label"]))
            .command(CommandDef::new("all-edits", "Every kind of edit").target(CommandTarget::Item))
            .parse_keywords(["sample"])
            .history(["sample/task"], 7, 7)
            // Requested, never granted: a `net:` host (known, not supported
            // yet) and a name no host knows (reported when the plugin is registered).
            .permission("net:example.org")
            .permission("sample:bogus");
        info.settings = vec![
            FieldDef::setting("max_minutes", Kind::number().unit("min").min(1.0)),
            FieldDef::setting("fail", Kind::flag()),
            FieldDef::setting("panic", Kind::flag()),
            FieldDef::setting("sleep", Kind::flag()),
            FieldDef::setting("loop", Kind::flag()),
            FieldDef::setting("alloc", Kind::flag()),
            FieldDef::setting("clock", Kind::flag()),
            FieldDef::setting("env", Kind::flag()),
            FieldDef::setting("longlog", Kind::flag()),
        ];
        info
    }

    fn timing(extension_id: &str, item: &Item, _: &[Field]) -> Vec<Attachment> {
        diurna_sdk::log::debug!("timing {extension_id} for {}", item.id);
        vec![Attachment::new(
            "Buffer",
            Span::new(item.planned.start - 10, item.planned.start),
        )]
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        if flag(ctx, "fail") {
            diurna_sdk::log::error!("the fail setting is on");
            return Err("sample plugin asked to fail".into());
        }
        if flag(ctx, "panic") {
            panic!("sample plugin was asked to panic");
        }
        if flag(ctx, "sleep") {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
        if flag(ctx, "loop") {
            let mut n = 0_u64;
            loop {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        if flag(ctx, "alloc") {
            let hog = vec![0_u8; ALLOC_BYTES];
            // Read through `black_box` so the optimiser cannot drop the allocation.
            diurna_sdk::log::info!("allocated {} bytes", std::hint::black_box(hog).len());
        }
        if flag(ctx, "clock") {
            match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                Ok(since) => diurna_sdk::log::info!("wall clock {} ns", since.as_nanos()),
                Err(_) => diurna_sdk::log::info!("wall clock before the epoch"),
            }
            return Ok(vec![]);
        }
        if flag(ctx, "env") {
            diurna_sdk::log::info!(
                "sees {} variables and {} arguments",
                std::env::vars_os().count(),
                std::env::args_os().count()
            );
            return Ok(vec![]);
        }
        if flag(ctx, "longlog") {
            diurna_sdk::log::info!("{}", long_message());
            return Ok(vec![]);
        }
        diurna_sdk::log::info!("planning from {} items", ctx.items.len());
        Ok(vec![Proposal::new(
            format!("sample:{}", ctx.today),
            "sample/task",
            "Sample task",
            ctx.today,
            Span::new(9 * 60, 9 * 60 + 30),
            "A sample proposal",
        )
        .mode(Mode::Standing)])
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        let max = match ctx.setting("max_minutes") {
            Some(FieldValue::Number(n)) => *n,
            _ => DEFAULT_MAX_MINUTES,
        };
        ctx.items
            .iter()
            .filter(|i| i.type_id == "sample/task" && f64::from(i.planned.duration()) > max)
            .map(|i| Warning::item(&i.id, Severity::Warn, format!("Longer than {max} minutes")))
            .collect()
    }

    fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
        values
            .iter()
            .map(|stored| match (&stored.owner, &stored.value) {
                (Owner::Setting, FieldValue::Duration(seconds)) if stored.key == "max_minutes" => {
                    Some(FieldValue::Number(f64::from(*seconds) / 60.0))
                }
                _ => None,
            })
            .collect()
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        let words: Vec<&str> = input
            .core
            .words
            .iter()
            .map(String::as_str)
            .filter(|w| !w.eq_ignore_ascii_case("sample"))
            .collect();
        let title = if words.is_empty() {
            "Sample task".to_owned()
        } else {
            words.join(" ")
        };
        let planned = input.core.planned.unwrap_or(Span::new(9 * 60, 9 * 60 + 30));
        vec![Reading {
            score: 0.9,
            type_id: "sample/task".into(),
            summary: format!("Sample task: {title}"),
            title,
            date: input.core.date,
            planned: Some(planned),
            plan: vec![Field::new("effort", FieldValue::Number(5.0))],
        }]
    }

    fn prepare(inv: &Invocation) -> Result<Prepared, String> {
        if inv.command == "all-edits" {
            return all_edits(inv);
        }
        if inv.command != "add-tag" {
            return Err(format!("unknown command {:?}", inv.command));
        }
        let held = inv
            .ctx
            .collections
            .iter()
            .find(|c| c.id == "sample/tags")
            .map_or(0, |c| c.entries.len());
        let label = format!("Tag {}", held + 1);
        Ok(Prepared::new(format!("Add the tag \"{label}\""))
            .detail(format!("{held} tags so far"))
            .edit(Edit::PutEntry(EntryPut {
                collection: "sample/tags".into(),
                key: None,
                fields: vec![Field::new("label", FieldValue::Text(label))],
            })))
    }

    fn summarize(ctx: &Context, _: &View) -> Vec<Stat> {
        let tasks = ctx
            .items
            .iter()
            .filter(|i| i.type_id == "sample/task")
            .count();
        let mut stats = vec![Stat::new("Tasks", tasks.to_string())];
        if let Some(tags) = ctx.collections.iter().find(|c| c.id == "sample/tags") {
            let labels: Vec<String> = tags
                .entries
                .iter()
                .filter_map(|e| match e.fields.iter().find(|f| f.key == "label") {
                    Some(Field {
                        value: FieldValue::Text(label),
                        ..
                    }) => Some(label.clone()),
                    _ => None,
                })
                .collect();
            if !labels.is_empty() {
                let more = if tags.complete { "" } else { " +" };
                stats.push(Stat::new("Tags", format!("{}{more}", labels.join(", "))));
            }
        }
        stats
    }
}

/// The command `all-edits`: one edit of each kind on the selected item, the
/// settings and the tags (what the WASM tests send across the WIT boundary).
fn all_edits(inv: &Invocation) -> Result<Prepared, String> {
    let item = inv.item.as_ref().ok_or("Select an item first.")?;
    let day = inv.ctx.today;
    Ok(Prepared::new("Every kind of edit")
        .detail("One of each")
        .edit(Edit::SetField(FieldEdit {
            item_id: item.id.clone(),
            phase: Phase::Plan,
            field: Field::new("effort", FieldValue::Number(4.0)),
        }))
        .edit(Edit::ClearField(FieldClear {
            item_id: item.id.clone(),
            phase: Phase::Actual,
            key: "effort".into(),
        }))
        .edit(Edit::SetSetting(Field::new(
            "max_minutes",
            FieldValue::Number(90.0),
        )))
        .edit(Edit::ClearSetting("fail".into()))
        .edit(Edit::PutEntry(EntryPut {
            collection: "sample/tags".into(),
            key: Some("k".into()),
            fields: vec![Field::new("label", FieldValue::Text("Edited".into()))],
        }))
        .edit(Edit::DeleteEntry(EntryDelete {
            collection: "sample/tags".into(),
            key: "k".into(),
        }))
        .edit(Edit::CreateItem(
            Proposal::new("all", "sample/task", "Made", day, Span::new(600, 630), "r")
                .field("effort", FieldValue::Number(2.0)),
        ))
        .edit(Edit::LogActual(ActualEdit {
            item_id: item.id.clone(),
            actual: Span::new(540, 600),
        })))
}

diurna_sdk::export!(Sample);

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(items: Vec<Item>, settings: Vec<Field>) -> Context {
        let today = Date::new(2026, 10, 12).expect("valid date");
        Context::new(
            today,
            600,
            today.add_days(7).expect("valid date"),
            items,
            settings,
        )
    }

    #[test]
    fn sample_manifest_is_valid() {
        assert_eq!(Sample::manifest().validate(), Ok(()));
    }

    #[test]
    fn sample_lists_its_tags_when_it_has_some() {
        let today = Date::new(2026, 10, 12).expect("valid date");
        let mut c = ctx(vec![], vec![]);
        let tag = |key: &str, label: &str| Entry {
            key: key.into(),
            fields: vec![Field::new("label", FieldValue::Text(label.into()))],
        };
        c.collections = vec![Collection {
            id: "sample/tags".into(),
            entries: vec![tag("a", "alpha"), tag("b", "beta")],
            complete: false,
        }];
        assert_eq!(
            Sample::summarize(&c, &View::week_of(today)),
            [Stat::new("Tasks", "0"), Stat::new("Tags", "alpha, beta +")]
        );
    }

    #[test]
    fn sample_parses_its_keyword_and_adds_tags() {
        let today = Date::new(2026, 10, 12).expect("valid date");
        let input = ParseInput {
            text: "sample review 30m".into(),
            today,
            now: 600,
            selected: today,
            core: CoreReading {
                date: today,
                planned: None,
                words: vec!["sample".into(), "review".into()],
            },
            settings: vec![],
        };
        let readings = Sample::parse(&input);
        assert_eq!(readings[0].title, "review");
        assert_eq!(readings[0].planned, Some(Span::new(540, 570)));

        let inv = Invocation {
            command: "add-tag".into(),
            item: None,
            day: None,
            ctx: ctx(vec![], vec![]),
        };
        let prepared = Sample::prepare(&inv).expect("prepared");
        assert_eq!(prepared.edits.len(), 1);
        assert!(prepared.summary.contains("Tag 1"));
        assert!(Sample::prepare(&Invocation {
            command: "x".into(),
            ..inv
        })
        .is_err());
    }

    #[test]
    fn sample_upgrade_turns_a_duration_into_minutes() {
        let stored = |owner, key: &str, value| Stored {
            owner,
            key: key.into(),
            value,
        };
        let asked = [
            stored(Owner::Setting, "max_minutes", FieldValue::Duration(5400)),
            stored(Owner::Setting, "max_minutes", FieldValue::Number(90.0)),
            stored(Owner::Setting, "other", FieldValue::Duration(60)),
            stored(
                Owner::ItemType("sample/task".into()),
                "max_minutes",
                FieldValue::Duration(60),
            ),
        ];
        assert_eq!(
            Sample::upgrade(&asked),
            [Some(FieldValue::Number(90.0)), None, None, None]
        );
    }

    #[test]
    fn sample_hooks_answer() {
        let today = Date::new(2026, 10, 12).expect("valid date");
        let long = Item::new("a", "sample/task", "Long", today, Span::new(0, 180));
        let c = ctx(vec![long.clone()], vec![]);
        assert_eq!(Sample::plan(&c).expect("plan")[0].key, "sample:2026-10-12");
        assert_eq!(Sample::check(&c).len(), 1);
        assert_eq!(
            Sample::summarize(&c, &View::week_of(today)),
            [Stat::new("Tasks", "1")]
        );
        assert_eq!(
            Sample::timing("sample/buffer", &long, &[]),
            [Attachment::new("Buffer", Span::new(-10, 0))]
        );
        let failing = ctx(vec![], vec![Field::new("fail", FieldValue::Flag(true))]);
        assert!(Sample::plan(&failing).is_err());
    }
}
