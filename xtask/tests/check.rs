//! `cargo xtask check`: the steps of the gate, listed without running them.

use xtask::check::{dir_size, needs_clean, steps, Step, CLEAN_THRESHOLD_BYTES};

fn plugins() -> Vec<String> {
    ["sample", "running", "geometry-dash", "climbing"]
        .map(|p| format!("diurna-{p}-plugin"))
        .to_vec()
}

/// The command line of a step, as one string. `cargo` is the path in `$CARGO`
/// under `cargo test`, so only the program's file name is shown.
fn line(step: &Step) -> String {
    let program = std::path::Path::new(&step.program)
        .file_name()
        .map_or(step.program.clone(), |n| n.to_string_lossy().into_owned());
    format!("{program} {}", step.args.join(" "))
}

fn find<'a>(steps: &'a [Step], command: &str) -> &'a Step {
    steps
        .iter()
        .find(|s| line(s) == command)
        .unwrap_or_else(|| {
            panic!(
                "no step `{command}` in {:#?}",
                steps.iter().map(line).collect::<Vec<_>>()
            )
        })
}

#[test]
fn xtask_check_steps_cover_the_gate() {
    let all = steps(&plugins(), false);
    for command in [
        "cargo build --workspace",
        "cargo build --workspace --all-features",
        "cargo test --workspace",
        "cargo test -p diurna-sdk --features guest",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "cargo fmt --check",
        "cargo doc --workspace --no-deps",
        "npm --prefix app/ui run build",
        "npm --prefix app/ui run test",
        "npm --prefix app/ui run e2e",
    ] {
        find(&all, command);
    }
    // The wasm32 clippy names the SDK and every plugin.
    let wasm = find(
        &all,
        "cargo clippy --target wasm32-wasip2 -p diurna-sdk -p diurna-sample-plugin -p diurna-running-plugin \
         -p diurna-geometry-dash-plugin -p diurna-climbing-plugin -- -D warnings",
    );
    assert!(wasm.name.contains("wasm32"), "{}", wasm.name);
    // Rustdoc warnings fail the step.
    let doc = find(&all, "cargo doc --workspace --no-deps");
    assert!(doc
        .env
        .contains(&("RUSTDOCFLAGS".to_owned(), "-D warnings".to_owned())));
    // Every step has a distinct name, so a failure can be named.
    let mut names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len());
    // The gate never turns incremental compilation off.
    assert!(all
        .iter()
        .flat_map(|s| &s.env)
        .all(|(key, _)| key != "CARGO_INCREMENTAL"));
}

#[test]
fn xtask_check_quick_skips_the_all_features_build_and_the_ui() {
    let quick = steps(&plugins(), true);
    let lines: Vec<String> = quick.iter().map(line).collect();
    assert!(
        !lines.iter().any(|l| l.contains("--all-features")),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.starts_with("npm")), "{lines:?}");
    assert!(quick.iter().all(|s| !s.ui));
    // Everything else is still there.
    assert_eq!(quick.len() + 4, steps(&plugins(), false).len());
    find(&quick, "cargo test --workspace");
    find(&quick, "cargo fmt --check");
}

#[test]
fn xtask_check_cleans_only_a_target_over_the_threshold() {
    assert_eq!(CLEAN_THRESHOLD_BYTES, 25 * 1024 * 1024 * 1024);
    assert!(!needs_clean(CLEAN_THRESHOLD_BYTES));
    assert!(needs_clean(CLEAN_THRESHOLD_BYTES + 1));
}

#[test]
fn xtask_check_measures_a_directory_by_walking_it() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(dir_size(&tmp.path().join("missing")), 0);
    std::fs::create_dir_all(tmp.path().join("a/b")).unwrap();
    std::fs::write(tmp.path().join("one"), [0u8; 100]).unwrap();
    std::fs::write(tmp.path().join("a/two"), [0u8; 20]).unwrap();
    std::fs::write(tmp.path().join("a/b/three"), [0u8; 3]).unwrap();
    assert_eq!(dir_size(tmp.path()), 123);
}
