//! `NativeRuntime`: data, errors, panics, logs, manifest and output
//! validation.

mod common;

use std::sync::Arc;

use common::*;
use diurna_host::{CallError, HostError, Level, LogBuffer, NativeRuntime, PluginRuntime, Registry};
use diurna_sdk::prelude::*;

#[test]
fn runtime_ok_plugin_returns_data() {
    let rt = native::<Good>();
    assert_eq!(rt.info().id, "good");
    assert_eq!(rt.plan(&ctx()).unwrap().len(), 2);
    assert_eq!(rt.check(&ctx(), None).unwrap().len(), 1);
    assert_eq!(
        rt.summarize(&ctx(), &view()).unwrap(),
        [Stat::new("Things", "2")]
    );
    assert_eq!(
        rt.timing_one("good/pad", &item("good/thing")).unwrap(),
        [Attachment::new("pad", Span::new(-10, 0))]
    );
}

#[test]
fn runtime_runtime_is_send_and_sync_and_object_safe() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<NativeRuntime<Good>>();
    let _boxed: Box<dyn PluginRuntime> = Box::new(native::<Good>());
}

#[test]
fn runtime_plugin_error_is_a_plugin_error() {
    let rt = native::<Erroring>();
    assert_eq!(rt.plan(&ctx()), Err(CallError::Plugin("no data".into())));
}

#[test]
fn runtime_panics_become_errors_in_every_hook() {
    let rt = native::<Panicking>();
    assert_eq!(
        rt.plan(&ctx()),
        Err(CallError::Panicked("plan boom".into()))
    );
    assert_eq!(
        rt.summarize(&ctx(), &view()),
        Err(CallError::Panicked("summarize boom".into()))
    );
    assert!(matches!(
        rt.timing_one("panicking/pad", &item("panicking/thing")),
        Err(CallError::Panicked(m)) if m == "timing boom"
    ));
    // `check` panics with a payload that is not a string.
    assert_eq!(
        rt.check(&ctx(), None),
        Err(CallError::Panicked(
            "panic with a non-string payload".into()
        ))
    );
    // The runtime is still usable after panics: it answers again, and says
    // the same thing as the first time.
    assert_eq!(
        rt.plan(&ctx()),
        Err(CallError::Panicked("plan boom".into()))
    );
}

#[test]
fn runtime_describe_panic_is_a_construction_error() {
    let err = NativeRuntime::<DescribePanics>::with_log_buffer(&LogBuffer::default())
        .err()
        .unwrap();
    assert_eq!(err, HostError::DescribePanicked("describe boom".into()));
}

#[test]
fn runtime_invalid_manifest_is_rejected() {
    let err = NativeRuntime::<BadManifest>::with_log_buffer(&LogBuffer::default())
        .err()
        .unwrap();
    assert!(matches!(err, HostError::InvalidManifest(_)), "{err:?}");
}

#[test]
fn runtime_invalid_output_proposal_for_a_foreign_type() {
    invalid(native::<ForeignType>().plan(&ctx()), "someone-else/thing");
}

#[test]
fn runtime_invalid_output_duplicate_keys() {
    invalid(native::<DuplicateKeys>().plan(&ctx()), "duplicate");
}

#[test]
fn runtime_invalid_output_empty_key() {
    invalid(native::<EmptyKey>().plan(&ctx()), "empty key");
}

#[test]
fn runtime_invalid_output_non_finite_numbers() {
    invalid(native::<NanField>().plan(&ctx()), "distance");
    invalid(native::<InfField>().plan(&ctx()), "distance");
}

#[test]
fn runtime_invalid_output_spans_and_warning_ids() {
    let rt = native::<BadSpans>();
    invalid(rt.plan(&ctx()), "inverted");
    invalid(rt.check(&ctx(), None), "empty item id");
    invalid(
        rt.timing_one("badspans/pad", &item("badspans/thing")),
        "inverted",
    );
}

#[test]
fn runtime_logs_are_captured_with_plugin_id_and_level() {
    let buffer = LogBuffer::new(10);
    let rt = NativeRuntime::<Chatty>::new(Arc::new(buffer.clone())).unwrap();
    rt.plan(&ctx()).unwrap();
    let lines = buffer.lines("chatty");
    let got: Vec<_> = lines
        .iter()
        .map(|l| (l.level, l.message.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (Level::Debug, "d 1"),
            (Level::Info, "i"),
            (Level::Warn, "w"),
            (Level::Error, "e")
        ]
    );
    assert!(buffer.lines("other").is_empty());
}

#[test]
fn runtime_logs_go_to_a_custom_sink() {
    use std::sync::Mutex;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = Arc::clone(&seen);
    let sink = move |plugin: &str, level: Level, msg: &str| {
        s.lock()
            .unwrap()
            .push((plugin.to_owned(), level, msg.to_owned()));
    };
    let rt = NativeRuntime::<Chatty>::new(Arc::new(sink)).unwrap();
    rt.plan(&ctx()).unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 4);
    assert_eq!(
        seen[0],
        ("chatty".to_owned(), Level::Debug, "d 1".to_owned())
    );
}

#[test]
fn runtime_logging_outside_a_call_is_not_captured() {
    let buffer = LogBuffer::new(10);
    let rt = NativeRuntime::<Chatty>::new(Arc::new(buffer.clone())).unwrap();
    rt.plan(&ctx()).unwrap();
    diurna_sdk::log::info!("after the call");
    assert_eq!(buffer.lines("chatty").len(), 4);
}

/// Implements every hook with output that would show if it were called, and
/// declares none: the host must not call them.
struct Silent;
impl Plugin for Silent {
    const HOOKS: &'static [diurna_sdk::Hook] = &[];

    fn describe() -> Info {
        // No extension, which `Info::validate` would tie to the `Timing` hook.
        Info::new("silent", "Silent", "0.1.0")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Err("plan was called".into())
    }
    fn check(_: &Context) -> Vec<Warning> {
        panic!("check was called");
    }
    fn summarize(_: &Context, _: &View) -> Vec<Stat> {
        vec![Stat::new("summarize was called", "1")]
    }
    fn validate(_: &Owner, _: &Field) -> Vec<Problem> {
        vec![Problem::new("validate was called")]
    }
    fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
        vec![Some(FieldValue::Flag(true)); values.len()]
    }
}

#[test]
fn runtime_undeclared_hooks_are_never_called() {
    let reg = Registry::new();
    reg.register(native::<Silent>()).unwrap();
    let stored = Stored {
        owner: Owner::Setting,
        key: "k".into(),
        value: FieldValue::Text("old".into()),
    };
    let field = Field::new("k", FieldValue::Number(1.0));

    assert_eq!(reg.plan("silent", 0, &ctx()).unwrap().value, []);
    assert_eq!(reg.check("silent", 0, &ctx(), None).unwrap().value, []);
    assert_eq!(
        reg.summarize("silent", 0, &ctx(), &view()).unwrap().value,
        []
    );
    assert_eq!(
        reg.validate("silent", 0, &Owner::Setting, &field).unwrap(),
        diurna_host::Reply::Skipped
    );
    assert_eq!(
        reg.upgrade("silent", 0, &[stored]).unwrap(),
        diurna_host::Reply::Skipped
    );
    // Nothing ran, so nothing failed or was served stale.
    assert_eq!(reg.health("silent").unwrap(), diurna_host::Health::Healthy);
}

/// Declares `Upgrade` but answers with the wrong number of values.
struct ShortAnswer;
impl Plugin for ShortAnswer {
    const HOOKS: &'static [diurna_sdk::Hook] = &[Hook::Upgrade];

    fn describe() -> Info {
        Info::new("shortanswer", "Short answer", "0.1.0")
    }
    fn upgrade(_: &[Stored]) -> Vec<Option<FieldValue>> {
        Vec::new()
    }
}

#[test]
fn runtime_upgrade_with_the_wrong_number_of_answers_is_invalid_output() {
    let rt = native::<ShortAnswer>();
    let stored = Stored {
        owner: Owner::Setting,
        key: "k".into(),
        value: FieldValue::Text("old".into()),
    };
    invalid(rt.upgrade(&[stored]), "asked about 1");
}
