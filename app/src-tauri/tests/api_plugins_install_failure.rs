//! An install whose last step fails leaves nothing behind
//! (`api_plugins_install_failure_*`): the file is written before the plugin
//! is swapped in, so a refused swap must take the file back. And the
//! permissions a plugin names that the host does not know are reported in its
//! log only once it is registered (`api_plugins_unknown_permission_*`), so a
//! refused install or a losing duplicate writes nothing into any log.

mod common;

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use diurna_app::api::ErrorCode;
use diurna_host::{CallError, Level, PluginRuntime};
use diurna_sdk::{Attachment, Context, Info, Item, Proposal, Stat, Warning};

use common::{assert_code, db_with_plugin_files, db_with_plugins};

/// The warnings about unknown permissions in the log of plugin `id`.
fn permission_warnings(db: &diurna_app::commands::Db, id: &str) -> Vec<String> {
    db.host()
        .logs()
        .lines(id)
        .into_iter()
        .filter(|l| l.level == Level::Warn && l.message.contains("permission"))
        .map(|l| l.message)
        .collect()
}

/// A runtime that passes the install's checks and is then refused by the
/// registry: its manifest is clean the first time it is read (the install
/// reads it once, up front) and names a protected id afterwards.
struct Flaky {
    clean: Info,
    refused: Info,
    reads: AtomicUsize,
}

impl Flaky {
    fn new(id: &str) -> Self {
        Flaky {
            clean: Info::new(id, "Flaky", "9.9.9").permission("flaky:bogus"),
            refused: Info::new("core-sleep", "Flaky", "9.9.9").permission("flaky:bogus"),
            reads: AtomicUsize::new(0),
        }
    }
}

impl PluginRuntime for Flaky {
    fn info(&self) -> &Info {
        if self.reads.fetch_add(1, Ordering::SeqCst) == 0 {
            &self.clean
        } else {
            &self.refused
        }
    }
    fn timing(
        &self,
        _: &str,
        items: &[Item],
        _: &[diurna_sdk::Field],
    ) -> Result<Vec<Vec<Attachment>>, CallError> {
        Ok(vec![vec![]; items.len()])
    }
    fn plan(&self, _: &Context) -> Result<Vec<Proposal>, CallError> {
        Ok(vec![])
    }
    fn check(
        &self,
        _: &Context,
        _: Option<(diurna_sdk::Date, diurna_sdk::Date)>,
    ) -> Result<Vec<Warning>, CallError> {
        Ok(vec![])
    }
    fn summarize(&self, _: &Context, _: &diurna_sdk::View) -> Result<Vec<Stat>, CallError> {
        Ok(vec![])
    }
    fn validate(
        &self,
        _: &diurna_sdk::Owner,
        _: &diurna_sdk::Field,
    ) -> Result<Vec<diurna_sdk::Problem>, CallError> {
        Ok(vec![])
    }
    fn upgrade(
        &self,
        values: &[diurna_sdk::Stored],
    ) -> Result<Vec<Option<diurna_sdk::FieldValue>>, CallError> {
        Ok(vec![None; values.len()])
    }
    fn parse(&self, _: &diurna_sdk::ParseInput) -> Result<Vec<diurna_sdk::Reading>, CallError> {
        Ok(vec![])
    }
    fn prepare(
        &self,
        _: &diurna_sdk::Invocation,
    ) -> Result<Result<diurna_sdk::Prepared, String>, CallError> {
        Ok(Err("no commands".into()))
    }
}

#[test]
fn api_plugins_install_failure_leaves_no_file() {
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    let db = db_with_plugins(&plugins);
    let before: Vec<String> = db
        .host()
        .registry()
        .list()
        .into_iter()
        .map(|s| s.id)
        .collect();

    let err = assert_code(
        db.host()
            .install_runtime(&db.lock_store(), Flaky::new("flaky"), b"component", 0),
        ErrorCode::Internal,
    );
    assert!(err.message.contains("core-sleep"), "{}", err.message);
    assert!(
        !plugins.join("flaky.wasm").exists(),
        "the file just written is gone"
    );
    let after: Vec<String> = db
        .host()
        .registry()
        .list()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(after, before);
    assert!(db.host().unloaded().is_empty());
    assert!(
        db.host().logs().lines("flaky").is_empty(),
        "a refused install logs nothing"
    );
}

#[test]
fn api_plugins_install_failure_puts_the_replaced_file_back() {
    let Some(wasm) = common::sample_component() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("sample.wasm"), wasm).unwrap();
    let db = db_with_plugins(&plugins);
    let version = db.host().registry().info("sample").unwrap().version;

    assert_code(
        db.host()
            .install_runtime(&db.lock_store(), Flaky::new("sample"), b"component", 0),
        ErrorCode::Internal,
    );
    assert_eq!(
        fs::read(plugins.join("sample.wasm")).unwrap(),
        wasm,
        "the file it replaced is back"
    );
    assert_eq!(
        db.host().registry().info("sample").unwrap().version,
        version,
        "the running plugin was not swapped"
    );
}

#[test]
fn api_plugins_unknown_permission_is_logged_once_the_plugin_is_registered() {
    let Some(wasm) = common::sample_component() else {
        return;
    };
    // From the plugins folder at start: the sample names `sample:bogus`.
    let (db, tmp) = db_with_plugin_files(&[("sample.wasm", wasm)]);
    let warnings = permission_warnings(&db, "sample");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("`sample:bogus`") && warnings[0].contains("not granted"));
    // `net:example.org` is known (and not granted), so it is not reported.
    assert!(!warnings[0].contains("net:"));

    // Installed from a file: reported when it is swapped in.
    let other = db_with_plugins(&tmp.path().join("other"));
    let source = tmp.path().join("sample.wasm");
    api_install(&other, &source);
    assert_eq!(permission_warnings(&other, "sample").len(), 1);
}

/// Installs the file at `path` through the api.
fn api_install(db: &diurna_app::commands::Db, path: &std::path::Path) {
    diurna_app::api::install_plugin(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        path.to_str().unwrap(),
    )
    .unwrap();
}

#[test]
fn api_plugins_a_losing_duplicate_writes_nothing_to_the_log_of_the_one_that_loaded() {
    let Some(wasm) = common::sample_component() else {
        return;
    };
    let (db, _tmp) = db_with_plugin_files(&[("sample.wasm", wasm), ("a-copy.wasm", wasm)]);
    assert_eq!(db.host().unloaded().len(), 1, "a-copy.wasm is a duplicate");
    assert_eq!(permission_warnings(&db, "sample").len(), 1);
}

#[test]
fn api_plugins_a_refused_install_does_not_report_unknown_permissions() {
    // Only covers the install path: the native `Flaky` runtime never reports at
    // load, and the refusal comes before any load. That loading writes nothing
    // is guarded by `wasm_runtime_unknown_permission_is_reported` in
    // `crates/diurna-host/tests/wasm_runtime.rs`.
    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_plugins(&tmp.path().join("plugins"));
    let impostor = Flaky::new("core-sleep");
    assert_code(
        db.host()
            .install_runtime(&db.lock_store(), impostor, b"component", 0),
        ErrorCode::Invalid,
    );
    assert_eq!(permission_warnings(&db, "core-sleep"), Vec::<String>::new());
}
