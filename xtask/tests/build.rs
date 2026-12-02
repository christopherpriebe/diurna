//! `cargo xtask build-plugins`: finds every crate under `plugins/` and builds
//! it for `wasm32-wasip2`.
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the build tests fail
//! with that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.

mod common;

#[test]
fn xtask_build_discovers_the_crates_under_plugins() {
    let names: Vec<String> = xtask::build::plugin_crates()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert!(
        names.contains(&"diurna-sample-plugin".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"diurna-running-plugin".to_owned()),
        "{names:?}"
    );
    assert!(names.iter().all(|n| n != "xtask" && n != "diurna-host"));
}

#[test]
fn xtask_build_plugins_produces_a_wasm_per_plugin() {
    let Some(built) = common::built() else { return };
    for file in ["diurna_sample_plugin.wasm", "diurna_running_plugin.wasm"] {
        let path = built
            .iter()
            .find(|p| p.file_name().is_some_and(|n| n == file))
            .unwrap_or_else(|| panic!("build-plugins did not produce {file}"));
        assert!(path.is_file(), "{}", path.display());
        // One reproducible profile for every build of a plugin.
        assert!(
            path.starts_with(
                xtask::build::workspace_root()
                    .join("target")
                    .join("wasm32-wasip2")
                    .join("plugin")
            ),
            "{}",
            path.display()
        );
    }
    assert!(built
        .iter()
        .all(|p| p.extension().is_some_and(|e| e == "wasm")));
}

#[test]
fn xtask_build_plugins_command_prints_the_paths() {
    let Some(built) = common::built() else { return };
    let out = common::run(&["build-plugins".as_ref()]);
    assert!(out.status.success(), "{}", common::stderr(&out));
    let printed = common::stdout(&out);
    for path in built {
        assert!(printed.contains(&path.display().to_string()), "{printed}");
    }
}

#[test]
fn xtask_build_plugin_profile_is_small_and_stripped() {
    let manifest =
        std::fs::read_to_string(xtask::build::workspace_root().join("Cargo.toml")).unwrap();
    let profile = manifest
        .split("[profile.plugin]")
        .nth(1)
        .expect("a [profile.plugin] table")
        .split("\n[")
        .next()
        .unwrap();
    for line in [
        "inherits = \"release\"",
        "strip = true",
        "lto = true",
        "opt-level = \"s\"",
    ] {
        assert!(profile.contains(line), "{line} in {profile}");
    }
    assert_eq!(diurna_wasm_build::PLUGIN_PROFILE, "plugin");
}
