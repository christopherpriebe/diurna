//! Collections in the host (`registry_*`, `context_*`, `scheduler_*`,
//! `validate_*`): registration checks, snapshots in contexts, dirty marking
//! and `ref` validation. See D54 in `docs/decisions.md`.

mod common;

use common::{d, moment, native, CountingSource};
use diurna_host::{
    check_refs, validate, CallError, Change, ContextBuilder, FieldWriteError, HostError, RefScope,
    Registry, Scheduler,
};
use diurna_sdk::prelude::*;
use diurna_sdk::{Collection, Entry, MAX_SNAPSHOT_ENTRIES};
use diurna_store::{CollectionRules, Store};

/// Owns `gd/levels` (name, an optional unique `level_id`).
struct Owner;
impl Plugin for Owner {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("gd", "Geometry", "0.1.0")
            .collection(
                CollectionDef::new("levels", "Levels", "name")
                    .field("name", Kind::text())
                    .field("level_id", Kind::number())
                    .unique(["level_id"]),
            )
            .setting(FieldDef::setting("current", Kind::reference("gd/levels")))
    }
}

/// Reads `gd/levels` and owns `stats/notes`.
struct Reader;
impl Plugin for Reader {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("stats", "Stats", "0.1.0")
            .reads("gd/levels")
            .collection(CollectionDef::new("notes", "Notes", "text").field("text", Kind::text()))
    }
}

/// Reads nothing and owns nothing.
struct Bystander;
impl Plugin for Bystander {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("bystander", "Bystander", "0.1.0")
    }
}

/// Reads a collection `gd` does not have.
struct Typo;
impl Plugin for Typo {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("typo", "Typo", "0.1.0").reads("gd/leevels")
    }
}

/// A ref to a collection it neither owns nor reads.
struct Stray;
impl Plugin for Stray {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("stray", "Stray", "0.1.0")
            .setting(FieldDef::setting("pick", Kind::reference("gd/levels")))
    }
}

/// Reads `gd/levels` and refers to it from a rows cell.
struct Referrer;
impl Plugin for Referrer {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("referrer", "Referrer", "0.1.0")
            .reads("gd/levels")
            .setting(FieldDef::setting(
                "runs",
                Kind::rows().column(ColumnDef::new("level", CellKind::reference("gd/levels"))),
            ))
    }
}

fn name(n: &str) -> Vec<Field> {
    vec![Field::new("name", FieldValue::Text(n.into()))]
}

fn rules() -> CollectionRules {
    CollectionRules::new(["level_id"], 10_000)
}

fn put(store: &mut Store, plugin: &str, collection: &str, n: &str) -> String {
    store
        .put_collection_entry(plugin, collection, &rules(), None, &name(n))
        .unwrap()
        .key
}

fn registry_with(owner: bool) -> Registry {
    let reg = Registry::new();
    if owner {
        reg.register(native::<Owner>()).unwrap();
    }
    reg
}

// --- registration ----------------------------------------------------------

#[test]
fn registry_accepts_collections_reads_and_refs() {
    let reg = registry_with(true);
    reg.register(native::<Reader>()).unwrap();
    reg.register(native::<Referrer>()).unwrap();
    let found = reg.collection("gd/levels").unwrap();
    assert_eq!(found.plugin, "gd");
    assert_eq!(found.def.title, "name");
    assert_eq!(reg.collection("stats/notes").unwrap().plugin, "stats");
    assert!(reg.collection("gd/nope").is_none());
    // The same manifest is accepted by the replace checks.
    let info = reg.info("referrer").unwrap();
    assert_eq!(reg.check_replace(&info), Ok(()));
    assert_eq!(reg.replace(native::<Referrer>()), Ok(true));
}

#[test]
fn registry_reads_unknown_collection_refused() {
    let reg = registry_with(true);
    let err = reg.register(native::<Typo>()).unwrap_err();
    assert_eq!(
        err,
        HostError::UnknownCollection {
            plugin: "typo".into(),
            collection: "gd/leevels".into()
        }
    );
    assert_eq!(
        reg.check_replace(&Typo::describe()).unwrap_err(),
        err,
        "the replace check agrees"
    );
    assert_eq!(reg.list().len(), 1, "the registry is unchanged");
}

#[test]
fn registry_reads_before_the_owner_is_accepted_and_served_once_it_arrives() {
    let reg = Registry::new();
    // The owner is not there yet: not an error (plugin files load in file
    // name order), the collection is simply absent from the snapshot.
    reg.register(native::<Reader>()).unwrap();
    let store = Store::open_in_memory().unwrap();
    let built = ContextBuilder::new(&reg, &store)
        .pass(moment(1_000), &[], &["stats"], None)
        .unwrap();
    let ids: Vec<String> = built
        .plan_context("stats")
        .unwrap()
        .context
        .collections
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["stats/notes"], "the unread collection is absent");

    reg.register(native::<Owner>()).unwrap();
    let built = ContextBuilder::new(&reg, &store)
        .pass(moment(1_000), &[], &["stats"], None)
        .unwrap();
    let ids: Vec<String> = built
        .plan_context("stats")
        .unwrap()
        .context
        .collections
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["stats/notes", "gd/levels"]);
}

#[test]
fn registry_ref_must_name_an_owned_or_read_collection() {
    let reg = registry_with(true);
    let err = reg.register(native::<Stray>()).unwrap_err();
    assert!(
        matches!(&err, HostError::UnknownCollection { plugin, collection }
            if plugin == "stray" && collection == "gd/levels"),
        "{err:?}"
    );
    // Reading it is what makes the ref legal.
    reg.register(native::<Referrer>()).unwrap();
}

// --- contexts --------------------------------------------------------------

#[test]
fn context_collections_own_and_reads() {
    let reg = registry_with(true);
    reg.register(native::<Reader>()).unwrap();
    reg.register(native::<Bystander>()).unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let a = put(&mut store, "gd", "gd/levels", "Bloodbath");
    let b = put(&mut store, "gd", "gd/levels", "Sonic Wave");
    let n = put(&mut store, "stats", "stats/notes", "remember");

    let day = d(12);
    let built = ContextBuilder::new(&reg, &store)
        .pass_for(
            moment(1_000),
            &[],
            &diurna_host::PassRequest {
                plan: &["gd", "stats", "bystander"],
                summarize: &["gd", "stats", "bystander"],
                check: Some((day, day)),
                ..Default::default()
            },
        )
        .unwrap();
    let ids = |collections: &[Collection]| -> Vec<(String, usize, bool)> {
        collections
            .iter()
            .map(|c| (c.id.clone(), c.entries.len(), c.complete))
            .collect()
    };
    let keys =
        |c: &Collection| -> Vec<String> { c.entries.iter().map(|e| e.key.clone()).collect() };

    // The owner gets its own collection, in list order.
    let gd = built.plan_context("gd").unwrap().context.collections;
    assert_eq!(ids(&gd), [("gd/levels".to_owned(), 2, true)]);
    assert_eq!(keys(&gd[0]), [a.clone(), b.clone()]);
    assert_eq!(gd[0].entries[0].fields, name("Bloodbath"));

    // The reader gets its own and the one it reads.
    let stats = built.plan_context("stats").unwrap().context.collections;
    assert_eq!(
        ids(&stats),
        [
            ("stats/notes".to_owned(), 1, true),
            ("gd/levels".to_owned(), 2, true)
        ]
    );
    assert_eq!(keys(&stats[0]), [n]);

    // Someone who neither owns nor reads sees none.
    assert!(built
        .plan_context("bystander")
        .unwrap()
        .context
        .collections
        .is_empty());

    // Every hook context carries them: summarize and check too.
    assert_eq!(
        built
            .summarize_context("stats")
            .unwrap()
            .context
            .collections,
        stats
    );
    let checks = built.check_contexts();
    let check_of = |id: &str| {
        checks
            .contexts
            .iter()
            .find(|(p, _)| p == id)
            .map(|(_, c)| c.collections.clone())
            .unwrap()
    };
    assert_eq!(check_of("stats"), stats);
    assert_eq!(check_of("gd"), gd);
    assert!(check_of("bystander").is_empty());
}

#[test]
fn context_collection_without_entries_is_still_passed() {
    let reg = registry_with(true);
    let store = Store::open_in_memory().unwrap();
    let built = ContextBuilder::new(&reg, &store)
        .pass(moment(1_000), &[], &["gd"], None)
        .unwrap();
    let got = built.plan_context("gd").unwrap().context.collections;
    assert_eq!(
        got,
        [Collection {
            id: "gd/levels".into(),
            entries: vec![],
            complete: true
        }]
    );
}

#[test]
fn context_collection_truncated_marks_incomplete() {
    let reg = registry_with(true);
    let mut store = Store::open_in_memory().unwrap();
    let no_rules = CollectionRules::new(Vec::<String>::new(), 10_000);
    let total = MAX_SNAPSHOT_ENTRIES + 3;
    for i in 0..total {
        store
            .put_collection_entry("gd", "gd/levels", &no_rules, None, &name(&format!("L{i}")))
            .unwrap();
    }
    let built = ContextBuilder::new(&reg, &store)
        .pass(moment(1_000), &[], &["gd"], None)
        .unwrap();
    let got = built.plan_context("gd").unwrap().context.collections;
    assert_eq!(got[0].entries.len(), MAX_SNAPSHOT_ENTRIES);
    assert!(!got[0].complete);
    assert_eq!(
        got[0].entries[0].fields,
        name("L0"),
        "the first ones are kept"
    );
}

// --- scheduler -------------------------------------------------------------

fn profile(info: Info) -> Info {
    info.hooks([Hook::Plan, Hook::Check, Hook::Summarize])
}

#[test]
fn scheduler_collection_change_marks_readers() {
    let mut s = Scheduler::default();
    for info in [
        profile(Owner::describe()),
        profile(Reader::describe()),
        profile(Bystander::describe()),
    ] {
        s.register(&info);
    }
    s.on_change(&Change::collection("gd/levels"), 1_000);
    let batch = s.due(2_000).unwrap();
    // The owner and the reader are recomputed, the bystander is not.
    assert_eq!(batch.plan, ["gd", "stats"]);
    assert_eq!(batch.summarize, ["gd", "stats"]);
    assert_eq!(batch.check, ["gd", "stats"]);

    // A collection only its owner has marks only the owner.
    s.on_change(&Change::collection("stats/notes"), 3_000);
    let batch = s.due(4_000).unwrap();
    assert_eq!(batch.plan, ["stats"]);

    // An unknown collection marks nothing, so no burst starts.
    s.on_change(&Change::collection("nobody/none"), 5_000);
    assert!(!s.is_dirty());
}

#[test]
fn scheduler_collection_change_marks_only_declared_hooks() {
    let mut s = Scheduler::default();
    s.register(&Owner::describe().hooks([Hook::Check]));
    s.on_change(&Change::collection("gd/levels"), 0);
    let batch = s.due(1_000).unwrap();
    assert!(batch.plan.is_empty() && batch.summarize.is_empty());
    assert_eq!(batch.check, ["gd"]);
}

// --- ref validation ----------------------------------------------------------

fn setting_kind(info: &Info, key: &str) -> FieldKind {
    info.settings
        .iter()
        .find(|s| s.key == key)
        .unwrap()
        .kind
        .clone()
}

/// A registry with the owner of `gd/levels` and the referrer.
fn refs_registry() -> Registry {
    let reg = registry_with(true);
    reg.register(native::<Referrer>()).unwrap();
    reg
}

#[test]
fn validate_ref_must_exist() {
    let mut store = Store::open_in_memory().unwrap();
    let a = put(&mut store, "gd", "gd/levels", "Bloodbath");
    let info = Referrer::describe();
    let reg = refs_registry();
    let scope = RefScope::Registered(&reg);

    // A plain ref field.
    let kind = FieldKind::Ref("gd/levels".into());
    assert_eq!(
        check_refs(&kind, &FieldValue::Ref(a.clone()), None, scope, &store),
        Ok(())
    );
    let err = check_refs(&kind, &FieldValue::Ref("gone".into()), None, scope, &store).unwrap_err();
    assert!(
        matches!(&err, FieldWriteError::MissingEntry { collection, key, row: None, column: None }
            if collection == "gd/levels" && key == "gone"),
        "{err:?}"
    );

    // A ref cell in a rows value names the row and the column.
    let runs = setting_kind(&info, "runs");
    let ok = FieldValue::Rows(vec![Row::new().cell("level", CellValue::Ref(a.clone()))]);
    assert_eq!(check_refs(&runs, &ok, None, scope, &store), Ok(()));
    let bad = FieldValue::Rows(vec![
        Row::new().cell("level", CellValue::Ref(a)),
        Row::new().cell("level", CellValue::Ref("gone".into())),
    ]);
    let err = check_refs(&runs, &bad, None, scope, &store).unwrap_err();
    assert!(
        matches!(&err, FieldWriteError::MissingEntry { row: Some(1), column: Some(c), .. } if c == "level"),
        "{err:?}"
    );

    // Values that hold no ref are not looked at.
    let text = FieldKind::from(Kind::text());
    assert_eq!(
        check_refs(&text, &FieldValue::Text("x".into()), None, scope, &store),
        Ok(())
    );
    assert_eq!(
        check_refs(&runs, &FieldValue::Rows(vec![]), None, scope, &store),
        Ok(())
    );
    // An entry of another collection with the same key does not count.
    let other = put(&mut store, "stats", "stats/notes", "n");
    assert!(check_refs(&kind, &FieldValue::Ref(other), None, scope, &store).is_err());
}

#[test]
fn validate_ref_unchanged_dangling_refs_stay_until_touched() {
    let mut store = Store::open_in_memory().unwrap();
    let a = put(&mut store, "gd", "gd/levels", "Bloodbath");
    let reg = refs_registry();
    let scope = RefScope::Registered(&reg);
    let runs = setting_kind(&Referrer::describe(), "runs");
    let cell = |k: &str| Row::new().cell("level", CellValue::Ref(k.into()));

    // Row 0 points at a deleted entry; row 1 is fine.
    let stored = FieldValue::Rows(vec![cell("gone"), cell(&a)]);
    // Editing another row (here: adding a valid third) succeeds.
    let edited = FieldValue::Rows(vec![cell("gone"), cell(&a), cell(&a)]);
    assert_eq!(
        check_refs(&runs, &edited, Some(&stored), scope, &store),
        Ok(())
    );
    // So does deleting the first row of two dangling ones or reordering.
    let reordered = FieldValue::Rows(vec![cell(&a), cell("gone")]);
    assert_eq!(
        check_refs(&runs, &reordered, Some(&stored), scope, &store),
        Ok(())
    );
    // Changing the dangling cell to another missing key is refused, with its row.
    let changed = FieldValue::Rows(vec![cell("other-gone"), cell(&a)]);
    let err = check_refs(&runs, &changed, Some(&stored), scope, &store).unwrap_err();
    assert!(
        matches!(&err, FieldWriteError::MissingEntry { row: Some(0), key, .. } if key == "other-gone"),
        "{err:?}"
    );
    // Without a stored value the same value is refused.
    assert!(check_refs(&runs, &stored, None, scope, &store).is_err());

    // A plain ref field: unchanged stays, a different missing key does not.
    let kind = FieldKind::Ref("gd/levels".into());
    let gone = FieldValue::Ref("gone".into());
    assert_eq!(check_refs(&kind, &gone, Some(&gone), scope, &store), Ok(()));
    let other = FieldValue::Ref("other-gone".into());
    assert!(check_refs(&kind, &other, Some(&gone), scope, &store).is_err());
}

#[test]
fn validate_ref_collection_must_be_registered() {
    let mut store = Store::open_in_memory().unwrap();
    let a = put(&mut store, "gd", "gd/levels", "Bloodbath");
    // The owner is not installed (uninstalled): its rows are still in the store.
    let reg = Registry::new();
    let kind = FieldKind::Ref("gd/levels".into());
    let err = check_refs(
        &kind,
        &FieldValue::Ref(a),
        None,
        RefScope::Registered(&reg),
        &store,
    )
    .unwrap_err();
    assert_eq!(
        err,
        FieldWriteError::CollectionUnavailable {
            collection: "gd/levels".into()
        }
    );
}

#[test]
fn validate_ref_own_scope_checks_only_the_plugins_own_collections() {
    let mut store = Store::open_in_memory().unwrap();
    let a = put(&mut store, "gd", "gd/levels", "Bloodbath");
    let gd = Owner::describe();
    let own = RefScope::Own(&gd);
    let kind = FieldKind::Ref("gd/levels".into());
    assert!(check_refs(&kind, &FieldValue::Ref(a), None, own, &store).is_ok());
    assert!(check_refs(&kind, &FieldValue::Ref("gone".into()), None, own, &store).is_err());
    // A collection of another plugin is not for this scope to judge.
    let theirs = FieldKind::Ref("stats/notes".into());
    assert!(check_refs(&theirs, &FieldValue::Ref("gone".into()), None, own, &store).is_ok());
}

#[test]
fn context_each_collection_is_read_once_per_pass() {
    let reg = registry_with(true);
    reg.register(native::<Reader>()).unwrap();
    reg.register(native::<Referrer>()).unwrap();
    let mut store = Store::open_in_memory().unwrap();
    put(&mut store, "gd", "gd/levels", "A");
    put(&mut store, "stats", "stats/notes", "n");
    let source = CountingSource::new(&store);
    let day = d(12);
    ContextBuilder::new(&reg, &source)
        .pass_for(
            moment(1_000),
            &[],
            &diurna_host::PassRequest {
                plan: &["gd", "stats", "referrer"],
                summarize: &["gd", "stats", "referrer"],
                check: Some((day, day)),
                ..Default::default()
            },
        )
        .unwrap();
    // One owner and two readers over three hooks: each collection once.
    let mut reads = source.collection_reads();
    reads.sort();
    assert_eq!(reads, ["gd/levels", "stats/notes"]);
}

#[test]
fn validate_ref_in_proposals_must_exist_in_the_snapshot() {
    let info = Info::new("planner", "Planner", "0.1.0")
        .reads("gd/levels")
        .item_type(ItemType::new("practice", "Practice", "#111111").field(
            "level",
            Kind::reference("gd/levels"),
            Phase::Plan,
        ));
    let proposal = |key: &str| {
        Proposal::new(
            "p",
            "planner/practice",
            "Practice",
            d(12),
            Span::new(480, 540),
            "because",
        )
        .field("level", FieldValue::Ref(key.into()))
    };
    let ctx = |complete: bool| {
        let mut ctx = common::ctx();
        ctx.collections = vec![Collection {
            id: "gd/levels".into(),
            entries: vec![Entry {
                key: "k1".into(),
                fields: name("A"),
            }],
            complete,
        }];
        ctx
    };
    assert_eq!(
        validate::proposal_refs(&info, &ctx(true), &[proposal("k1")]),
        Ok(())
    );
    let err = validate::proposal_refs(&info, &ctx(true), &[proposal("k2")]).unwrap_err();
    assert!(
        matches!(&err, CallError::InvalidOutput(m) if m.contains("k2") && m.contains("gd/levels")),
        "{err:?}"
    );
    // A truncated snapshot cannot show an entry missing.
    assert_eq!(
        validate::proposal_refs(&info, &ctx(false), &[proposal("k2")]),
        Ok(())
    );
}

#[test]
fn validate_ref_in_proposals_must_be_into_a_collection_in_the_context() {
    let info = Info::new("planner", "Planner", "0.1.0")
        .reads("gd/levels")
        .item_type(ItemType::new("practice", "Practice", "#111111").field(
            "level",
            Kind::reference("gd/levels"),
            Phase::Plan,
        ));
    let proposal = Proposal::new(
        "p",
        "planner/practice",
        "Practice",
        d(12),
        Span::new(480, 540),
        "because",
    )
    .field("level", FieldValue::Ref("k1".into()));
    // The plugin was handed no snapshot of `gd/levels` at all.
    let mut ctx = common::ctx();
    assert!(ctx.collections.is_empty());
    let err = validate::proposal_refs(&info, &ctx, std::slice::from_ref(&proposal)).unwrap_err();
    assert!(
        matches!(&err, CallError::InvalidOutput(m) if m.contains(
            "proposal `p` field `level` refers to the collection `gd/levels`, which was not in the context"
        )),
        "{err:?}"
    );
    // A snapshot of another collection does not stand in for it.
    ctx.collections = vec![Collection {
        id: "stats/notes".into(),
        entries: vec![Entry {
            key: "k1".into(),
            fields: name("A"),
        }],
        complete: true,
    }];
    let err = validate::proposal_refs(&info, &ctx, std::slice::from_ref(&proposal)).unwrap_err();
    assert!(
        matches!(&err, CallError::InvalidOutput(m) if m.contains("which was not in the context")),
        "{err:?}"
    );
}

#[test]
fn registry_plan_refuses_a_proposal_with_a_missing_ref() {
    struct Pointing;
    impl Plugin for Pointing {
        const HOOKS: &'static [diurna_sdk::Hook] = &[Hook::Plan];

        fn describe() -> Info {
            Info::new("pointing", "Pointing", "0.1.0")
                .collection(
                    CollectionDef::new("targets", "Targets", "name").field("name", Kind::text()),
                )
                .item_type(ItemType::new("visit", "Visit", "#111111").field(
                    "target",
                    Kind::reference("pointing/targets"),
                    Phase::Plan,
                ))
        }

        fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
            let key = ctx
                .collections
                .iter()
                .flat_map(|c| &c.entries)
                .map(|e| e.key.clone())
                .next()
                .unwrap_or_else(|| "none".into());
            Ok(vec![Proposal::new(
                "v",
                "pointing/visit",
                "Visit",
                ctx.today,
                Span::new(480, 540),
                "go",
            )
            .field("target", FieldValue::Ref(key))])
        }
    }
    let reg = Registry::new();
    reg.register(native::<Pointing>()).unwrap();
    let mut store = Store::open_in_memory().unwrap();

    let empty = ContextBuilder::new(&reg, &store)
        .pass(moment(1_000), &[], &["pointing"], None)
        .unwrap()
        .plan_context("pointing")
        .unwrap()
        .context;
    let out = reg.plan("pointing", 1_000, &empty).unwrap();
    assert!(
        out.stale && out.value.is_empty(),
        "points at nothing: refused"
    );
    assert!(out.error.unwrap().contains("none"));

    reg.re_enable("pointing").unwrap();
    store
        .put_collection_entry("pointing", "pointing/targets", &rules(), None, &name("T"))
        .unwrap();
    let ctx = ContextBuilder::new(&reg, &store)
        .pass(moment(2_000), &[], &["pointing"], None)
        .unwrap()
        .plan_context("pointing")
        .unwrap()
        .context;
    let out = reg.plan("pointing", 2_000, &ctx).unwrap();
    assert!(!out.stale, "{:?}", out.error);
    assert_eq!(out.value.len(), 1);
}
