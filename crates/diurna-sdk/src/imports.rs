//! The imports a plugin component may have.
//!
//! A `wasm32-wasip2` component built from Rust std imports a small WASI
//! baseline (`wasi:io`, `wasi:clocks`, `wasi:cli`, a random seed) next to the
//! plugin world's own `host` interface. The host satisfies the WASI part with
//! a deny-all context (no files, environment, network or real clock), and
//! rejects a component importing anything else, such as `wasi:filesystem`,
//! `wasi:sockets` or `wasi:http`. Interfaces are also pinned to the supported
//! versions (WASI `0.2.x`, `diurna:plugin` `0.2.x`). This module is
//! the one list the host, the xtask validator and the tests share.

/// Interfaces a plugin component may import, as `namespace:package/interface`
/// without a version ([`is_allowed_import`] checks the version separately).
pub const ALLOWED_IMPORTS: &[&str] = &[
    "diurna:plugin/host",
    "diurna:plugin/types",
    "wasi:io/poll",
    "wasi:io/error",
    "wasi:io/streams",
    "wasi:clocks/monotonic-clock",
    "wasi:clocks/wall-clock",
    "wasi:cli/stdin",
    "wasi:cli/stdout",
    "wasi:cli/stderr",
    "wasi:cli/environment",
    "wasi:cli/exit",
    "wasi:cli/terminal-input",
    "wasi:cli/terminal-output",
    "wasi:cli/terminal-stdin",
    "wasi:cli/terminal-stdout",
    "wasi:cli/terminal-stderr",
    "wasi:random/insecure-seed",
];

/// Version prefix of the WASI interfaces a plugin may import (`wasi:*`, WASI
/// preview 2: `0.2.x`).
const WASI_VERSION_PREFIX: &str = "0.2.";

/// Version prefix of the `diurna:plugin` interfaces the host supports: the
/// current minor of the WIT contract (`0.2.x`; no older one, DECISIONS D66).
const PLUGIN_VERSION_PREFIX: &str = "0.2.";

/// Whether a component import such as `wasi:io/streams@0.2.6` is allowed.
///
/// The name must be versioned (`namespace:package/interface@x.y.z`, as a
/// component's imports always are), match an entry of [`ALLOWED_IMPORTS`]
/// exactly, and carry a supported version: `0.2.x`, for `wasi:*` and
/// `diurna:plugin/*`. A bare name without a version, a pre-release or
/// build suffix, or any other version is rejected, as is anything that is not
/// an interface name at all (such as a bare function or type import).
///
/// ```
/// assert!(diurna_sdk::is_allowed_import("wasi:io/streams@0.2.6"));
/// assert!(!diurna_sdk::is_allowed_import("diurna:plugin/host@0.1.0"));
/// assert!(!diurna_sdk::is_allowed_import("wasi:filesystem/types@0.2.6"));
/// assert!(!diurna_sdk::is_allowed_import("wasi:io/streams@0.3.0"));
/// assert!(diurna_sdk::is_allowed_import("diurna:plugin/host@0.2.0"));
/// assert!(!diurna_sdk::is_allowed_import("diurna:plugin/host@0.3.0"));
/// assert!(!diurna_sdk::is_allowed_import("wasi:io/streams"));
/// ```
pub fn is_allowed_import(name: &str) -> bool {
    let Some((interface, version)) = name.split_once('@') else {
        return false;
    };
    let prefix = if interface.starts_with("wasi:") {
        WASI_VERSION_PREFIX
    } else {
        PLUGIN_VERSION_PREFIX
    };
    let patch_is_number = version
        .strip_prefix(prefix)
        .is_some_and(|patch| !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit()));
    patch_is_number && ALLOWED_IMPORTS.contains(&interface)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_allow_the_baseline_and_nothing_else() {
        assert!(is_allowed_import("wasi:cli/stdout@0.2.6"));
        assert!(is_allowed_import("wasi:random/insecure-seed@0.2.0"));
        assert!(is_allowed_import("diurna:plugin/types@0.2.7"));
        assert!(!is_allowed_import("diurna:plugin/types@0.1.7"));
        assert!(is_allowed_import("diurna:plugin/host@0.2.0"));
        assert!(is_allowed_import("diurna:plugin/types@0.2.3"));
        for bad in [
            "wasi:filesystem/types@0.2.6",
            "wasi:sockets/tcp@0.2.6",
            "wasi:http/outgoing-handler@0.2.6",
            "wasi:random/random@0.2.6",
            "wasi:cli/stdoutx@0.2.6",
            "other:plugin/host@0.1.0",
        ] {
            assert!(!is_allowed_import(bad), "{bad}");
        }
    }

    #[test]
    fn imports_require_a_supported_version() {
        for bad in [
            "wasi:io/streams",
            "diurna:plugin/host",
            "wasi:io/streams@0.3.0",
            "wasi:io/streams@0.1.0",
            "wasi:io/streams@1.2.0",
            "wasi:io/streams@0.2.",
            "wasi:io/streams@0.2.6-rc.1",
            "wasi:io/streams@0.2.x",
            "diurna:plugin/host@0.3.0",
            "diurna:plugin/host@1.0.0",
            "diurna:plugin/host@0.1.0+build",
            "<function f>",
            "<unnamed interface>",
            "",
        ] {
            assert!(!is_allowed_import(bad), "{bad}");
        }
    }
}
