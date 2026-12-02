//! `cargo xtask check`: the steps of the gate, listed without running them.

use xtask::check::{
    clean_reason, dir_size, parse_df_available, steps, CleanReason, Step, CLEAN_THRESHOLD_BYTES,
    MIN_CLEANABLE_BYTES, MIN_FREE_BYTES,
};

const GIB: u64 = 1024 * 1024 * 1024;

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
    assert_eq!(CLEAN_THRESHOLD_BYTES, 25 * GIB);
    for free in [None, Some(MIN_FREE_BYTES), Some(500 * GIB)] {
        assert_eq!(clean_reason(CLEAN_THRESHOLD_BYTES, free), None, "{free:?}");
        assert_eq!(
            clean_reason(CLEAN_THRESHOLD_BYTES + 1, free),
            Some(CleanReason::Oversized),
            "{free:?}"
        );
    }
}

#[test]
fn xtask_check_cleans_a_target_when_free_space_is_low() {
    assert_eq!(MIN_FREE_BYTES, 4 * GIB);
    assert_eq!(MIN_CLEANABLE_BYTES, GIB);
    let low = Some(MIN_FREE_BYTES - 1);
    let low_reason = CleanReason::LowDiskSpace {
        free: MIN_FREE_BYTES - 1,
    };
    // A target of at least MIN_CLEANABLE_BYTES is cleaned; a smaller one is not.
    assert_eq!(clean_reason(MIN_CLEANABLE_BYTES, low), Some(low_reason));
    assert_eq!(clean_reason(MIN_CLEANABLE_BYTES - 1, low), None);
    assert_eq!(clean_reason(0, low), None);
    // Exactly MIN_FREE_BYTES is enough; one byte under is not.
    assert_eq!(clean_reason(5 * GIB, Some(MIN_FREE_BYTES)), None);
    assert_eq!(clean_reason(5 * GIB, low), Some(low_reason));
    assert_eq!(
        clean_reason(5 * GIB, Some(0)),
        Some(CleanReason::LowDiskSpace { free: 0 })
    );
    // Oversized wins over low space.
    assert_eq!(
        clean_reason(CLEAN_THRESHOLD_BYTES + 1, low),
        Some(CleanReason::Oversized)
    );
    // Unknown free space behaves as before.
    assert_eq!(clean_reason(5 * GIB, None), None);
}

#[test]
fn xtask_check_parses_gnu_df_output() {
    let out = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n\
               /dev/sda1        490000000 300000000 123456     71% /\n";
    assert_eq!(parse_df_available(out), Some(123_456 * 1024));
    assert_eq!(parse_df_available(out), Some(126_418_944));
}

#[test]
fn xtask_check_parses_bsd_df_output() {
    let out = "Filesystem   1024-blocks      Used Available Capacity  Mounted on\n\
               /dev/disk3s1s1   488245288  15067240 123456   11%  /\n";
    assert_eq!(parse_df_available(out), Some(126_418_944));
}

#[test]
fn xtask_check_parses_df_output_with_spaces_in_names() {
    let name = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                my fancy disk 1000 400 600 40% /\n";
    assert_eq!(parse_df_available(name), Some(600 * 1024));
    let mount = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                 /dev/sdb1 1000 400 600 40% /mnt/my backup 99%\n";
    assert_eq!(parse_df_available(mount), Some(600 * 1024));
    let both = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                //srv/a share 1000 400 600 40% /Volumes/a share\n";
    assert_eq!(parse_df_available(both), Some(600 * 1024));
}

#[test]
fn xtask_check_rejects_unusable_df_output() {
    assert_eq!(parse_df_available(""), None);
    assert_eq!(
        parse_df_available("Filesystem 1024-blocks Used Available Capacity Mounted on\n"),
        None
    );
    assert_eq!(parse_df_available("not df output at all"), None);
    assert_eq!(parse_df_available("header\nfoo bar baz\n"), None);
    assert_eq!(parse_df_available("header\n/dev/x 1 2 lots 3% /\n"), None);
    // The Capacity column is first, so there is no Available before it.
    assert_eq!(parse_df_available("header\n/dev/x 3% /\n"), None);
    // Too few columns before the Capacity column.
    assert_eq!(parse_df_available("header\n/dev/x 600 40% /\n"), None);
    // KiB x 1024 overflowing u64 is rejected, not wrapped.
    assert_eq!(
        parse_df_available("header\n/dev/x 1 2 18446744073709551615 3% /\n"),
        None
    );
}

#[test]
fn xtask_check_parses_df_output_with_a_percent_in_the_filesystem_name() {
    assert_eq!(
        parse_df_available("header\na 12 34% 1000 400 600 40% /\n"),
        Some(600 * 1024)
    );
}

#[test]
fn xtask_check_reads_a_negative_available_as_no_free_space() {
    // df prints a negative Available past the reserved blocks, with a Capacity
    // over 100%.
    assert_eq!(
        parse_df_available("header\n/dev/x 1000 1100 -1234 103% /\n"),
        Some(0)
    );
}

#[cfg(unix)]
#[test]
fn xtask_check_reads_the_free_space_of_a_folder() {
    use xtask::check::free_space;

    let tmp = tempfile::tempdir().unwrap();
    assert!(free_space(tmp.path()).is_some_and(|bytes| bytes > 0));
    assert_eq!(free_space(&tmp.path().join("missing")), None);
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
