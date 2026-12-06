//! `cargo xtask install`: validates, then copies into the plugins folder as
//! `<plugin id>.wasm`. Every test installs into a tempdir; none touches the
//! real app data folder.

mod common;

use std::fs;

use xtask::install::{install, Replaced};

#[test]
fn xtask_install_copies_as_the_plugin_id_and_creates_the_folder() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("nested").join("plugins");
    let installed = install(&sample, &dir).unwrap();
    assert_eq!(installed.id, "sample");
    assert_eq!(installed.replaced, None);
    assert_eq!(installed.path, dir.join("sample.wasm"));
    assert_eq!(
        fs::read(&installed.path).unwrap(),
        fs::read(&sample).unwrap()
    );
    let files: Vec<_> = fs::read_dir(&dir).unwrap().collect();
    assert_eq!(files.len(), 1, "no temporary files left behind");
}

#[test]
fn xtask_install_replaces_the_same_plugin_and_reports_the_old_version() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    install(&sample, tmp.path()).unwrap();
    let again = install(&sample, tmp.path()).unwrap();
    let replaced = again
        .replaced
        .clone()
        .expect("the first install is replaced");
    assert_eq!(replaced, Replaced::Version(again.version.clone()));
    assert!(again.to_string().contains("sample"));
    assert!(again
        .to_string()
        .contains(&format!("{0} -> {0}", again.version)));
}

#[test]
fn xtask_install_refuses_to_overwrite_a_different_plugin() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let Some(running) = common::built_plugin("diurna_running_plugin.wasm") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    // `sample.wasm` that is really the running plugin.
    let clash = tmp.path().join("sample.wasm");
    fs::copy(&running, &clash).unwrap();
    let err = install(&sample, tmp.path()).unwrap_err();
    assert_eq!(
        format!("{err:#}"),
        format!(
            "{} holds the plugin `running`, not `sample`; remove it first if you mean to replace it",
            clash.display()
        )
    );
    assert_eq!(fs::read(&clash).unwrap(), fs::read(&running).unwrap());
}

#[test]
fn xtask_install_replaces_an_unreadable_file_of_the_same_name() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("sample.wasm"), b"truncated").unwrap();
    let installed = install(&sample, tmp.path()).unwrap();
    let replaced = installed.replaced.clone().expect("replaced");
    assert!(matches!(&replaced, Replaced::Invalid(reason) if reason.contains("not a valid")));
    let text = installed.to_string();
    assert!(
        text.contains("invalid") && text.contains("not a valid"),
        "{text}"
    );
    assert_eq!(
        fs::read(tmp.path().join("sample.wasm")).unwrap(),
        fs::read(&sample).unwrap()
    );
}

#[test]
fn xtask_install_writes_nothing_for_an_invalid_component() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = tmp.path().join("bad.wasm");
    fs::write(&bad, common::filesystem_importer()).unwrap();
    let dir = tmp.path().join("plugins");
    assert!(install(&bad, &dir).is_err());
    assert!(!dir.exists(), "validation comes before any write");
}

#[test]
fn xtask_install_command_takes_the_dir_option() {
    let Some(running) = common::built_plugin("diurna_running_plugin.wasm") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let out = common::run(&[
        "install".as_ref(),
        running.as_os_str(),
        "--dir".as_ref(),
        tmp.path().as_os_str(),
    ]);
    assert!(out.status.success(), "{}", common::stderr(&out));
    assert!(tmp.path().join("running.wasm").is_file());
    assert!(common::stdout(&out).contains("running"));
}

#[test]
fn xtask_install_default_dir_is_the_apps_plugins_folder() {
    let dir = xtask::install::default_plugins_dir(false).unwrap();
    assert!(dir.ends_with("app.diurna/plugins") || dir.ends_with(r"app.diurna\plugins"));
    if cfg!(target_os = "macos") {
        assert!(dir
            .to_string_lossy()
            .contains("Library/Application Support"));
    }
}

#[test]
fn xtask_install_default_dir_of_a_debug_build_is_the_dev_folder() {
    let dir = xtask::install::default_plugins_dir(true).unwrap();
    assert!(dir.ends_with("app.diurna-dev/plugins") || dir.ends_with(r"app.diurna-dev\plugins"));
}
