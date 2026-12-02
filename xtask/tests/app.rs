//! `cargo xtask app`, `run` and `dev`: the plugin step is tested against a
//! tempdir; the npm and tauri steps are never run here, and nothing
//! touches the real app data folder.
//!
//! Needs the `wasm32-wasip2` target like `build.rs`; `DIURNA_SKIP_WASM=1`
//! skips the tests that build plugins.

mod common;

use std::fs;

use xtask::app;

#[test]
fn xtask_app_builds_and_installs_every_plugin_into_the_dir() {
    if common::built().is_none() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins");
    // `app` installs what `build_plugins` builds (the `plugin` profile).
    let built = xtask::build::build_plugins().unwrap();
    let installed = app::install_built(&built, &dir).unwrap();

    let crates = xtask::build::plugin_crates().unwrap();
    assert_eq!(
        installed.len(),
        crates.len(),
        "one install per plugin crate"
    );
    let mut ids: Vec<&str> = installed.iter().map(|i| i.id.as_str()).collect();
    ids.sort_unstable();
    for id in ["running", "sample"] {
        assert!(ids.contains(&id), "{id} in {ids:?}");
    }
    for plugin in &installed {
        assert_eq!(plugin.path, dir.join(format!("{}.wasm", plugin.id)));
        assert!(plugin.path.is_file());
        assert_eq!(plugin.replaced, None);
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), installed.len());

    // Installing again replaces what is there and reports the old version.
    let first = &common::built().unwrap()[0];
    let again = app::install_built(std::slice::from_ref(first), &dir).unwrap();
    assert!(again[0].replaced.is_some());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), installed.len());
}

#[test]
fn xtask_app_install_built_stops_at_the_first_bad_component() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let bad = tmp.path().join("bad.wasm");
    fs::write(&bad, common::filesystem_importer()).unwrap();
    let dir = tmp.path().join("plugins");
    let err = app::install_built(&[bad, sample], &dir).unwrap_err();
    let text = format!("{err:#}");
    assert!(text.contains("bad.wasm"), "{text}");
    assert!(
        !dir.exists(),
        "the good component after the bad one is not installed"
    );
}

#[test]
fn xtask_install_built_rolls_back_on_failure() {
    let Some(sample) = common::built_plugin("diurna_sample_plugin.wasm") else {
        return;
    };
    let running = common::built_plugin("diurna_running_plugin.wasm").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let bad = tmp.path().join("bad.wasm");
    fs::write(&bad, common::filesystem_importer()).unwrap();

    // Two good components install, the third fails: neither stays behind.
    let dir = tmp.path().join("fresh");
    let err = app::install_built(&[sample.clone(), running, bad.clone()], &dir).unwrap_err();
    assert!(format!("{err:#}").contains("bad.wasm"), "{err:#}");
    let left: Vec<_> = fs::read_dir(&dir).unwrap().collect();
    assert!(left.is_empty(), "rolled back, but {left:?} remain");

    // A file the install replaced comes back as it was.
    let dir = tmp.path().join("existing");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("sample.wasm"), b"junk from an older build").unwrap();
    app::install_built(&[sample, bad], &dir).unwrap_err();
    assert_eq!(
        fs::read(dir.join("sample.wasm")).unwrap(),
        b"junk from an older build"
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}

#[test]
fn xtask_app_binary_is_the_bin_of_the_app_crate() {
    let manifest =
        fs::read_to_string(xtask::build::workspace_root().join("app/src-tauri/Cargo.toml"))
            .unwrap();
    let bin = manifest.split("[[bin]]").nth(1).expect("a [[bin]] table");
    let name = bin
        .lines()
        .find_map(|line| line.strip_prefix("name = "))
        .expect("the bin has a name")
        .trim()
        .trim_matches('"');
    let target = xtask::build::workspace_root().join("target");
    for (debug, profile) in [(false, "release"), (true, "debug")] {
        let binary = app::app_binary(debug);
        assert_eq!(binary.parent().unwrap(), target.join(profile));
        assert_eq!(binary.file_stem().unwrap(), name);
    }
}

/// A UI folder with a lock file and an installed `node_modules` holding npm's
/// copy of it; the lock file is an hour newer than the copy if `lock_newer`,
/// an hour older otherwise.
fn ui_with_node_modules(lock_newer: bool) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let modules = tmp.path().join("node_modules");
    fs::create_dir(&modules).unwrap();
    let lock = tmp.path().join("package-lock.json");
    let installed = modules.join(".package-lock.json");
    fs::write(&lock, "{}").unwrap();
    fs::write(&installed, "{}").unwrap();
    let now = std::time::SystemTime::now();
    let (lock_time, installed_time) = if lock_newer {
        (now, now - std::time::Duration::from_secs(3600))
    } else {
        (now - std::time::Duration::from_secs(3600), now)
    };
    fs::File::options()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(lock_time)
        .unwrap();
    fs::File::options()
        .write(true)
        .open(&installed)
        .unwrap()
        .set_modified(installed_time)
        .unwrap();
    tmp
}

#[test]
fn xtask_app_installs_node_modules_when_missing() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(app::needs_npm_ci(tmp.path()));
}

#[test]
fn xtask_app_keeps_up_to_date_node_modules() {
    let ui = ui_with_node_modules(false);
    assert!(!app::needs_npm_ci(ui.path()));
}

#[test]
fn xtask_app_reinstalls_node_modules_when_the_lock_file_is_newer() {
    let ui = ui_with_node_modules(true);
    assert!(app::needs_npm_ci(ui.path()));
}

#[test]
fn xtask_app_reinstalls_node_modules_without_the_npm_lock_copy() {
    let ui = ui_with_node_modules(false);
    fs::remove_file(ui.path().join("node_modules/.package-lock.json")).unwrap();
    assert!(app::needs_npm_ci(ui.path()));
}

#[test]
fn xtask_app_rejects_unknown_flags_with_usage() {
    let out = common::run(&["app".as_ref(), "--nope".as_ref()]);
    assert_eq!(out.status.code(), Some(2));
    let err = common::stderr(&out);
    assert!(err.contains("--nope") && err.contains("usage"), "{err}");
}
