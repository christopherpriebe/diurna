//! Checks that `wit/diurna-plugin.wit` (0.2) parses and has the shape the
//! architecture doc documents.

use std::path::PathBuf;

use wit_parser::{Resolve, WorldItem};

fn wit_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../wit/diurna-plugin.wit")
}

fn load_from(path: PathBuf) -> (Resolve, wit_parser::PackageId) {
    let mut resolve = Resolve::default();
    let (pkg, _) = resolve
        .push_path(&path)
        .unwrap_or_else(|e| panic!("{} should parse: {e}", path.display()));
    (resolve, pkg)
}

fn load() -> (Resolve, wit_parser::PackageId) {
    load_from(wit_path())
}

/// Names of the interfaces among a world's imports or exports.
fn interface_names<'a>(
    resolve: &Resolve,
    items: impl Iterator<Item = &'a WorldItem>,
) -> Vec<String> {
    let mut names: Vec<String> = items
        .filter_map(|item| match item {
            WorldItem::Interface { id, .. } => resolve.interfaces[*id].name.clone(),
            _ => None,
        })
        .collect();
    names.sort_unstable();
    names
}

fn func_names(resolve: &Resolve, interface: &str) -> Vec<String> {
    let iface = resolve
        .interfaces
        .iter()
        .find(|(_, i)| i.name.as_deref() == Some(interface))
        .map(|(_, i)| i)
        .unwrap_or_else(|| panic!("interface {interface} missing"));
    iface.functions.keys().cloned().collect()
}

#[test]
fn wit_package_is_diurna_plugin_0_2_0() {
    let (resolve, pkg) = load();
    let name = &resolve.packages[pkg].name;
    assert_eq!(name.namespace, "diurna");
    assert_eq!(name.name, "plugin");
    assert_eq!(name.to_string(), "diurna:plugin@0.2.0");
}

#[test]
fn wit_declares_the_documented_interfaces() {
    let (resolve, pkg) = load();
    let mut names: Vec<&str> = resolve.packages[pkg]
        .interfaces
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "commands",
            "extension",
            "host",
            "manifest",
            "migrate",
            "parser",
            "planner",
            "rules",
            "stats",
            "types",
            "validator"
        ]
    );
}

#[test]
fn wit_world_base_imports_host_and_exports_only_the_manifest() {
    let (resolve, pkg) = load();
    let world = &resolve.worlds[*resolve.packages[pkg]
        .worlds
        .get("base")
        .expect("world `base` exists")];
    assert_eq!(
        interface_names(&resolve, world.imports.values()),
        ["host", "types"]
    );
    assert_eq!(
        interface_names(&resolve, world.exports.values()),
        ["manifest"]
    );
    assert_eq!(world.exports.len(), 1, "no non-interface exports");
}

#[test]
fn wit_world_plugin_exports_the_manifest_and_the_seven_optional_interfaces() {
    let (resolve, pkg) = load();
    let world = &resolve.worlds[*resolve.packages[pkg]
        .worlds
        .get("plugin")
        .expect("world `plugin` exists")];

    // `types` is imported implicitly because the exports use its types; the
    // only interface the world asks for itself is `host`.
    assert_eq!(
        interface_names(&resolve, world.imports.values()),
        ["host", "types"]
    );
    assert_eq!(
        interface_names(&resolve, world.exports.values()),
        [
            "commands",
            "extension",
            "manifest",
            "migrate",
            "parser",
            "planner",
            "rules",
            "stats",
            "validator"
        ]
    );
    assert_eq!(world.exports.len(), 9, "no non-interface exports");
}

#[test]
fn wit_hook_functions_exist() {
    let (resolve, _) = load();
    for (interface, func) in [
        ("manifest", "describe"),
        ("extension", "timing"),
        ("planner", "plan"),
        ("rules", "check"),
        ("stats", "summarize"),
        ("parser", "parse"),
        ("commands", "prepare"),
        ("validator", "validate"),
        ("migrate", "upgrade"),
        ("host", "log"),
    ] {
        assert_eq!(
            func_names(&resolve, interface),
            [func],
            "interface {interface}"
        );
    }
}

#[test]
fn wit_file_matches_the_architecture_doc_listing() {
    let doc_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/plugin-architecture.md");
    let doc = std::fs::read_to_string(doc_path).expect("architecture doc is readable");
    let after_fence = doc
        .split_once("```wit\n")
        .expect("doc has a ```wit block")
        .1;
    let listing = after_fence
        .split_once("```")
        .expect("```wit block is closed")
        .0;
    let file = std::fs::read_to_string(wit_path()).expect("wit file is readable");
    assert_eq!(
        file, listing,
        "wit/diurna-plugin.wit drifted from the listing in docs/plugin-architecture.md"
    );
}
