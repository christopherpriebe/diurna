//! The single registration entry point.

#![cfg(feature = "host")]

use std::sync::Arc;

use diurna_builtin::register_builtins;
use diurna_host::{HostError, LogBuffer, Registry};

#[test]
fn builtin_register_all_registers_core_sleep_and_overhead() {
    let registry = Registry::new();
    register_builtins(&registry, Arc::new(LogBuffer::default())).unwrap();
    let ids: Vec<_> = registry.list().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, ["core", "core-sleep", "core-overhead"]);
}

#[test]
fn builtin_register_twice_is_a_duplicate_error() {
    let registry = Registry::new();
    register_builtins(&registry, Arc::new(LogBuffer::default())).unwrap();
    let err = register_builtins(&registry, Arc::new(LogBuffer::default())).unwrap_err();
    assert!(
        matches!(&err, HostError::DuplicatePlugin(id) if id == "core"),
        "unexpected error: {err:?}"
    );
}
