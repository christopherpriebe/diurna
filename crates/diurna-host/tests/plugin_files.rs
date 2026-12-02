//! `plugin_files`: loading the plugins folder (a good component, a broken
//! file, two files with one id) and the install that app and xtask share.

mod common;

use std::fs;
use std::sync::Arc;

use diurna_host::plugin_files::{
    component_path, install_bytes, install_validated, scan_folder, InstallError, Replaced,
    SkipReason, SkippedFile, MAX_COMPONENT_BYTES,
};
use diurna_host::{LogBuffer, LogSink, WasmEngine, WasmLoadError};
use diurna_sdk::Info;

fn sink() -> Arc<dyn LogSink> {
    Arc::new(LogBuffer::default())
}

/// The sample built from the tree; `None` when `DIURNA_SKIP_WASM=1`.
fn sample() -> Option<&'static [u8]> {
    diurna_wasm_build::build_plugin_cached("sample", "diurna_sample_plugin.wasm")
}

#[test]
fn plugin_files_load_a_component_and_report_a_broken_file() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("sample.wasm"), wasm).unwrap();
    fs::write(tmp.path().join("broken.wasm"), b"not a component").unwrap();
    let engine = WasmEngine::new().unwrap();

    let resolved = scan_folder(&engine, tmp.path(), &sink())
        .unwrap()
        .resolve(|_| Ok(()));
    let loaded: Vec<_> = resolved
        .loaded
        .iter()
        .map(|f| (f.id.as_str(), f.file.as_str()))
        .collect();
    assert_eq!(loaded, [("sample", "sample.wasm")]);
    assert_eq!(resolved.skipped.len(), 1);
    assert_eq!(resolved.skipped[0].file, "broken.wasm");
    assert!(
        matches!(&resolved.skipped[0].reason, SkipReason::Invalid(r) if r.contains("not a valid"))
    );
}

#[test]
fn plugin_files_two_files_with_one_id_load_the_one_named_after_it() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    // `a-copy.wasm` sorts before `sample.wasm`, but the id's own name wins.
    fs::write(tmp.path().join("a-copy.wasm"), wasm).unwrap();
    fs::write(tmp.path().join("sample.wasm"), wasm).unwrap();
    let engine = WasmEngine::new().unwrap();

    let resolved = scan_folder(&engine, tmp.path(), &sink())
        .unwrap()
        .resolve(|_| Ok(()));
    assert_eq!(resolved.loaded.len(), 1);
    assert_eq!(resolved.loaded[0].file, "sample.wasm");
    assert_eq!(
        resolved.skipped,
        [SkippedFile {
            file: "a-copy.wasm".into(),
            reason: SkipReason::Duplicate {
                id: "sample".into(),
                kept: "sample.wasm".into()
            }
        }]
    );
}

#[test]
fn plugin_files_without_a_file_named_after_the_id_the_first_by_name_wins() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    for name in ["c.wasm", "b.wasm", "d.wasm"] {
        fs::write(tmp.path().join(name), wasm).unwrap();
    }
    let engine = WasmEngine::new().unwrap();

    let resolved = scan_folder(&engine, tmp.path(), &sink())
        .unwrap()
        .resolve(|_| Ok(()));
    let loaded: Vec<_> = resolved.loaded.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(loaded, ["b.wasm"]);
    let skipped: Vec<_> = resolved.skipped.iter().map(|s| s.file.as_str()).collect();
    assert_eq!(skipped, ["c.wasm", "d.wasm"]);
}

#[test]
fn plugin_files_a_refused_preferred_file_does_not_hide_one_that_would_load() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    for name in ["sample.wasm", "other.wasm", "zzz.wasm"] {
        fs::write(tmp.path().join(name), wasm).unwrap();
    }
    let engine = WasmEngine::new().unwrap();

    // The app refuses the preferred file; the next by name loads, and the
    // one after it is a duplicate of that one, not of the refused file.
    let resolved = scan_folder(&engine, tmp.path(), &sink())
        .unwrap()
        .resolve(|file| {
            if file.file == "sample.wasm" {
                Err("refused for a test".into())
            } else {
                Ok(())
            }
        });
    let loaded: Vec<_> = resolved.loaded.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(loaded, ["other.wasm"]);
    assert_eq!(
        resolved.skipped,
        [
            SkippedFile {
                file: "sample.wasm".into(),
                reason: SkipReason::Refused {
                    id: "sample".into(),
                    reason: "refused for a test".into()
                }
            },
            SkippedFile {
                file: "zzz.wasm".into(),
                reason: SkipReason::Duplicate {
                    id: "sample".into(),
                    kept: "other.wasm".into()
                }
            },
        ]
    );

    // If every candidate is refused, every one says so and none is a duplicate.
    let all = scan_folder(&engine, tmp.path(), &sink())
        .unwrap()
        .resolve(|_| Err("no".into()));
    assert!(all.loaded.is_empty());
    assert!(all
        .skipped
        .iter()
        .all(|s| matches!(&s.reason, SkipReason::Refused { id, .. } if id == "sample")));
    assert_eq!(all.skipped.len(), 3);
}

#[test]
fn plugin_files_install_names_the_file_after_the_id_and_reports_the_replaced_version() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins");
    let engine = WasmEngine::new().unwrap();

    let first = install_bytes(&engine, &dir, &[], wasm).unwrap();
    assert_eq!((first.id.as_str(), first.replaced), ("sample", None));
    assert_eq!(first.path, dir.join("sample.wasm"));
    // The file holds the bytes that were validated, all of them.
    assert_eq!(fs::read(&first.path).unwrap(), wasm);

    let again = install_bytes(&engine, &dir, &[], wasm).unwrap();
    assert_eq!(
        again.replaced,
        Some(Replaced::Version(again.version.clone()))
    );
    assert_eq!(fs::read(&again.path).unwrap(), wasm);
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        1,
        "no temporary file is left"
    );
}

#[test]
fn plugin_files_install_refuses_a_reserved_id_before_writing() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins");
    let engine = WasmEngine::new().unwrap();
    let err = install_bytes(&engine, &dir, &["sample"], wasm).unwrap_err();
    assert_eq!(err, InstallError::Reserved("sample".into()));
    assert!(!dir.exists());
}

#[test]
fn plugin_files_install_refuses_a_folder_in_the_way_before_writing() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins");
    fs::create_dir_all(dir.join("sample.wasm")).unwrap();
    let engine = WasmEngine::new().unwrap();

    let err = install_bytes(&engine, &dir, &[], wasm).unwrap_err();
    assert!(
        matches!(&err, InstallError::NotAFile(p) if p.ends_with("sample.wasm")),
        "{err:?}"
    );
    assert!(err.to_string().contains("is not a file"));
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        1,
        "nothing was written"
    );
}

#[test]
fn plugin_files_install_refuses_bytes_that_are_not_a_component_before_writing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins");
    let engine = WasmEngine::new().unwrap();

    let err = install_bytes(&engine, &dir, &[], b"junk").unwrap_err();
    assert!(
        matches!(err, InstallError::Invalid(WasmLoadError::Compile(_))),
        "{err:?}"
    );
    assert!(!dir.exists(), "not even the folder is created");
}

#[test]
fn plugin_files_install_refuses_a_file_that_holds_another_plugin_and_leaves_it_alone() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins");
    fs::create_dir_all(&dir).unwrap();
    // `other.wasm` holds the sample, whose id is `sample`.
    let in_the_way = component_path(&dir, "other");
    fs::write(&in_the_way, wasm).unwrap();
    let engine = WasmEngine::new().unwrap();

    // A component that validated as the plugin `other` is to be installed.
    let info = Info::new("other", "Other", "0.1.0");
    let replacement = b"the replacement bytes";
    let err = install_validated(&engine, &dir, &[], &info, replacement).unwrap_err();
    assert_eq!(
        err,
        InstallError::Occupied {
            path: in_the_way.display().to_string(),
            found: "sample".into(),
            id: "other".into(),
        }
    );
    assert!(err
        .to_string()
        .contains("holds the plugin `sample`, not `other`"));
    assert_eq!(
        fs::read(&in_the_way).unwrap(),
        wasm,
        "the file is unchanged"
    );
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        1,
        "nothing else is written"
    );
}

#[test]
fn plugin_files_scan_reports_a_file_over_the_component_cap() {
    let tmp = tempfile::tempdir().unwrap();
    // Sparse: it takes no disk, and the scan must not read it whole.
    fs::File::create(tmp.path().join("huge.wasm"))
        .unwrap()
        .set_len(MAX_COMPONENT_BYTES + 1)
        .unwrap();
    let engine = WasmEngine::new().unwrap();

    let scan = scan_folder(&engine, tmp.path(), &sink()).unwrap();
    assert!(scan.groups.is_empty());
    assert_eq!(scan.invalid.len(), 1);
    assert_eq!(scan.invalid[0].file, "huge.wasm");
    let SkipReason::Invalid(reason) = &scan.invalid[0].reason else {
        panic!("a too-big file is invalid");
    };
    assert!(reason.contains("is bigger than 67108864 bytes"), "{reason}");
}
