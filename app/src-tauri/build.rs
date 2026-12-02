//! Build script: runs `tauri-build` and makes sure a frontend exists to embed.
//!
//! In a development build (no `custom-protocol` feature, which is what plain
//! `cargo build`/`cargo test` and `tauri dev` use) `generate_context!` loads
//! the UI from `devUrl` and embeds nothing, so there is nothing to arrange.
//!
//! In a build that embeds the UI (`tauri build`, or
//! `--features tauri/custom-protocol`) the macro reads every file in
//! `build.frontendDist` (`../ui/dist`) at compile time and panics if the
//! directory is missing, as it is on a clean checkout. So when `../ui/dist`
//! does not exist, this script points `frontendDist` at the committed
//! `fallback/index.html` through the `TAURI_CONFIG` merge override that both
//! `tauri-build` and the macro honour. A real `ui/dist` wins as soon as it
//! exists. If the Tauri CLI already set `TAURI_CONFIG`, it is left alone.
//! (`tauri-build` itself writes the generated capability schemas to
//! `gen/schemas`, which is git-ignored.)
//!
//! Cargo treats a missing `rerun-if-changed` path as always stale, so while an
//! embedding build has no `ui/dist` this script (and the crate) rebuilds each
//! time. That is deliberate: it guarantees the fallback is never left
//! embedded after the UI has been built. Development builds do not watch the
//! path at all.

use std::path::Path;

fn main() {
    if !tauri_build::is_dev() {
        println!("cargo:rerun-if-changed=../ui/dist");
        println!("cargo:rerun-if-changed=fallback");
        println!("cargo:rerun-if-env-changed=TAURI_CONFIG");
        if !Path::new("../ui/dist").is_dir() && std::env::var_os("TAURI_CONFIG").is_none() {
            let patch = r#"{"build":{"frontendDist":"fallback"}}"#;
            std::env::set_var("TAURI_CONFIG", patch);
            // The macro runs inside rustc, so it needs the variable there too.
            println!("cargo:rustc-env=TAURI_CONFIG={patch}");
        }
    }
    tauri_build::build();
}
