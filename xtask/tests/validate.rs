//! `cargo xtask validate`: accepts the real plugins, rejects everything the
//! host would refuse to load, with a message that says why.

mod common;

use diurna_host::WasmLoadError;

fn wasm_error(bytes: &[u8]) -> WasmLoadError {
    xtask::validate::validate_bytes(bytes)
        .expect_err("should be rejected")
        .downcast::<WasmLoadError>()
        .expect("the host's own error")
}

#[test]
fn xtask_validate_accepts_every_in_tree_plugin_and_reports_contract_0_2() {
    let Some(built) = common::built() else { return };
    let mut names: Vec<String> = built
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "diurna_climbing_plugin.wasm",
            "diurna_geometry_dash_plugin.wasm",
            "diurna_running_plugin.wasm",
            "diurna_sample_plugin.wasm",
        ],
        "the tree builds the four plugins"
    );
    for path in built {
        let bytes = std::fs::read(path).unwrap();
        let inspection = xtask::validate::validate_bytes(&bytes)
            .unwrap_or_else(|e| panic!("{} should validate: {e:#}", path.display()));
        assert_eq!(inspection.contract_version, "0.2.0", "{}", path.display());
        let text = xtask::validate::describe(&inspection);
        assert!(
            text.contains("contract    diurna:plugin@0.2.0"),
            "{}:\n{text}",
            path.display()
        );
    }
    for (file, id, name) in [
        ("diurna_sample_plugin.wasm", "sample", "Sample"),
        ("diurna_running_plugin.wasm", "running", "Running"),
    ] {
        let path = common::built_plugin(file).expect("built");
        check_summary(&path, id, name);
    }
}

fn check_summary(path: &std::path::Path, id: &str, name: &str) {
    let bytes = std::fs::read(path).unwrap();
    let inspection = xtask::validate::validate_bytes(&bytes).unwrap();
    assert_eq!(inspection.info.id, id);
    assert_eq!(inspection.info.name, name);
    let text = xtask::validate::describe(&inspection);
    for needle in [
        id,
        name,
        inspection.info.version.as_str(),
        "diurna:plugin/host@0.2.",
        "contract    diurna:plugin@0.2.0",
        "hooks       timing, plan, check, summarize",
    ] {
        assert!(text.contains(needle), "`{needle}` missing from:\n{text}");
    }
}

#[test]
fn xtask_validate_rejects_bytes_that_are_not_a_component() {
    assert!(matches!(wasm_error(b"hello"), WasmLoadError::Compile(_)));
    let core_module = wat::parse_str("(module)").unwrap();
    assert!(matches!(
        wasm_error(&core_module),
        WasmLoadError::Compile(_)
    ));
}

#[test]
fn xtask_validate_rejects_a_disallowed_import() {
    let err = wasm_error(&common::filesystem_importer());
    assert_eq!(
        err,
        WasmLoadError::DisallowedImports(vec!["wasi:filesystem/types@0.2.6".to_owned()])
    );
}

#[test]
fn xtask_validate_rejects_a_component_of_another_world() {
    let empty = wat::parse_str("(component)").unwrap();
    assert!(matches!(wasm_error(&empty), WasmLoadError::Instantiate(_)));
}

#[test]
fn xtask_validate_rejects_a_bad_manifest() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let bytes = common::sample_with_bad_manifest(&sample);
    assert!(matches!(wasm_error(&bytes), WasmLoadError::Manifest(_)));
}

#[test]
fn xtask_validate_rejects_an_export_at_another_minor_version() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let bytes = common::patched(&sample, "manifest@0.2.0", "manifest@0.3.0");
    let err = wasm_error(&bytes);
    assert_eq!(err, WasmLoadError::UnsupportedContract("0.3.0".to_owned()));
    assert_eq!(
        err.to_string(),
        "contract 0.3.0 unsupported; this host loads 0.2"
    );
}

#[test]
fn xtask_validate_rejects_a_renamed_export() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let bytes = common::patched(&sample, "planner@0.2.0", "plannex@0.2.0");
    // `planner` is optional, so a renamed one is a missing interface that the
    // manifest still declares.
    assert_eq!(
        wasm_error(&bytes),
        WasmLoadError::HookNotExported {
            hook: "plan",
            interface: "diurna:plugin/planner@0.2.x".to_owned()
        }
    );
}

#[test]
fn xtask_validate_accepts_an_export_at_a_later_patch_version() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let bytes = common::patched(&sample, "manifest@0.2.0", "manifest@0.2.9");
    let inspection = xtask::validate::validate_bytes(&bytes).unwrap();
    assert_eq!(inspection.info.id, "sample");
}

#[test]
fn xtask_validate_command_prints_the_summary_and_exits_zero() {
    let Some(path) = common::built_plugin("diurna_running_plugin.wasm") else {
        return;
    };
    let out = common::run(&["validate".as_ref(), path.as_os_str()]);
    assert!(out.status.success(), "{}", common::stderr(&out));
    let text = common::stdout(&out);
    assert!(text.contains("running"), "{text}");
    assert!(text.contains("Running"), "{text}");
}

#[test]
fn xtask_validate_command_fails_with_a_clear_message() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.wasm");
    std::fs::write(&bad, common::filesystem_importer()).unwrap();
    let out = common::run(&["validate".as_ref(), bad.as_os_str()]);
    assert!(!out.status.success());
    let err = common::stderr(&out);
    assert!(err.contains("wasi:filesystem/types@0.2.6"), "{err}");
    assert!(err.contains("bad.wasm"), "{err}");

    let missing = common::run(&[
        "validate".as_ref(),
        dir.path().join("nope.wasm").as_os_str(),
    ]);
    assert!(!missing.status.success());
    assert!(common::stderr(&missing).contains("nope.wasm"));

    let usage = common::run(&["validate".as_ref()]);
    assert!(!usage.status.success());
    assert!(common::stderr(&usage).contains("usage"));
}

#[test]
fn xtask_validate_reads_components_by_the_apps_rules() {
    // A folder is not a component file (the app refuses it the same way).
    let dir = tempfile::tempdir().unwrap();
    let err = xtask::validate::validate_file(dir.path()).unwrap_err();
    assert!(
        err.downcast_ref::<diurna_host::plugin_files::ReadError>()
            .is_some_and(|e| matches!(e, diurna_host::plugin_files::ReadError::NotAFile(_))),
        "{err:#}"
    );
}

#[test]
fn xtask_validate_summary_lists_collections_reads_commands_and_parse_keywords() {
    use diurna_host::{Contract, Inspection};
    use diurna_sdk::prelude::*;

    let info = Info::new("lib", "Library", "1.2.3")
        .collection(CollectionDef::new("books", "Books", "title"))
        .collection(CollectionDef::new("shelves", "Shelves", "name"))
        .reads("other/levels")
        .parse_keywords(["read", "book"])
        .command(CommandDef::new("upgrade", "Link books"))
        .command(CommandDef::new("tidy", "Tidy the shelves"));
    let inspection = Inspection {
        info,
        imports: Vec::new(),
        exports: Vec::new(),
        contract: Contract::V0_2,
        contract_version: "0.2.0".to_owned(),
    };
    let text = xtask::validate::describe(&inspection);
    for line in [
        "collections lib/books, lib/shelves",
        "reads       other/levels",
        "commands    upgrade, tidy",
        "keywords    read, book",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "`{line}` missing from:\n{text}"
        );
    }
    // A plugin with none of them says so.
    let bare = Inspection {
        info: Info::new("bare", "Bare", "0.1.0"),
        ..inspection
    };
    let text = xtask::validate::describe(&bare);
    for line in [
        "collections none",
        "reads       none",
        "commands    none",
        "keywords    none",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "`{line}` missing from:\n{text}"
        );
    }
}
