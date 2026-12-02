//! A component that exports only `diurna:plugin/manifest@0.2.0`, the `base`
//! world: the smallest valid 0.2 plugin, and so a component with a hook
//! interface missing. Built at test time from a hand-written core module and
//! `wit-component`, so no `wasm32` target is needed.
#![allow(dead_code)]

use std::path::Path;

use wit_component::{embed_component_metadata, ComponentEncoder, StringEncoding};
use wit_parser::Resolve;

/// The hook numbers of `manifest.hook`, in declaration order.
pub const TIMING: u8 = 0;
pub const PLAN: u8 = 1;
pub const CHECK: u8 = 2;
pub const SUMMARIZE: u8 = 3;
pub const PARSE: u8 = 4;
pub const COMMAND: u8 = 5;
pub const VALIDATE: u8 = 6;
pub const UPGRADE: u8 = 7;

/// What `plan` of [`base_component_with_planner`] answers with, as an error.
pub const PLANNER_ANSWER: &str = "plan was called";

/// The bytes of a component of the `base` world whose manifest has id `id`,
/// version `1.0.0` and declares `hooks` (hook numbers above). Everything else
/// in the manifest is empty.
pub fn base_component(id: &str, hooks: &[u8]) -> Vec<u8> {
    build(id, hooks, Extra::Nothing)
}

/// Like [`base_component`], and the component also exports `planner`, whose
/// `plan` answers `Err(PLANNER_ANSWER)` whenever it is called: for proving
/// that an exported interface the manifest does not declare is never called.
pub fn base_component_with_planner(id: &str, hooks: &[u8]) -> Vec<u8> {
    build(id, hooks, Extra::Planner)
}

/// A component that exports `commands` and `migrate` and burns about
/// `6 * iterations` units of fuel in each of `prepare` and `upgrade` before
/// declining (`prepare` answers `Err(`[`BURNER_ANSWER`]`)`) or keeping the
/// one value it is asked about (`upgrade` always answers one `none`, so it
/// must be asked about exactly one value). It declares the `command` and
/// `upgrade` hooks. For proving which budget a call runs under.
pub fn burner_component(id: &str, iterations: u32) -> Vec<u8> {
    build(id, &[COMMAND, UPGRADE], Extra::Burner(iterations))
}

/// What `prepare` of [`burner_component`] declines with.
pub const BURNER_ANSWER: &str = "nothing to do";

/// What a component built by `build` exports besides `manifest`.
#[derive(Clone, Copy)]
enum Extra {
    Nothing,
    Planner,
    Burner(u32),
}

fn build(id: &str, hooks: &[u8], extra: Extra) -> Vec<u8> {
    let with_planner = matches!(extra, Extra::Planner);
    // Linear memory: the strings, the hooks, then the 104-byte return area of
    // `describe` (13 string-or-list fields of a pointer and a length).
    let mut memory: Vec<u8> = Vec::new();
    let mut place = |bytes: &[u8]| -> (u32, u32) {
        let at = u32::try_from(memory.len()).expect("small");
        memory.extend_from_slice(bytes);
        (at, u32::try_from(bytes.len()).expect("small"))
    };
    let id_at = place(id.as_bytes());
    let name_at = place(id.as_bytes());
    let version_at = place(b"1.0.0");
    let hooks_at = place(hooks);
    let answer_at = place(match extra {
        Extra::Burner(_) => BURNER_ANSWER.as_bytes(),
        _ => PLANNER_ANSWER.as_bytes(),
    });
    while !memory.len().is_multiple_of(4) {
        memory.push(0);
    }
    // result<list<proposal>, string> as `plan` returns it: tag 1 (error) in
    // the first word, then the string.
    let plan_ret = u32::try_from(memory.len()).expect("small");
    memory.extend_from_slice(&1u32.to_le_bytes());
    memory.extend_from_slice(&answer_at.0.to_le_bytes());
    memory.extend_from_slice(&answer_at.1.to_le_bytes());
    while !memory.len().is_multiple_of(4) {
        memory.push(0);
    }
    // list<option<field-value>> as `upgrade` of the burner returns it: a
    // pointer to one element and the count 1. The element is zeroed room,
    // which reads as `none` whatever its size.
    let upgrade_ret = if matches!(extra, Extra::Burner(_)) {
        while !memory.len().is_multiple_of(8) {
            memory.push(0);
        }
        let at = u32::try_from(memory.len()).expect("small");
        memory.extend_from_slice(&(at + 8).to_le_bytes());
        memory.extend_from_slice(&1u32.to_le_bytes());
        memory.extend_from_slice(&[0; 64]);
        at
    } else {
        0
    };
    let ret = u32::try_from(memory.len()).expect("small");
    let empty = (0u32, 0u32);
    // id, name, version, item-types, extensions, settings, history.ranges,
    // permissions, hooks, collections, reads, parse-keywords, commands.
    for (ptr, len) in [
        id_at, name_at, version_at, empty, empty, empty, empty, empty, hooks_at, empty, empty,
        empty, empty,
    ] {
        memory.extend_from_slice(&ptr.to_le_bytes());
        memory.extend_from_slice(&len.to_le_bytes());
    }
    let data: String = memory.iter().map(|b| format!("\\{b:02x}")).collect();
    // `plan` takes the context, which flattens to 13 words, and returns a
    // pointer to the result.
    let planner = if with_planner {
        format!(
            r#"(func (export "diurna:plugin/planner@0.2.0#plan")
                (param i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i32)
                i32.const {plan_ret})"#
        )
    } else {
        String::new()
    };
    let burner = if let Extra::Burner(iterations) = extra {
        // `commands` and `migrate` use types of `planner` and `validator`,
        // which the world must then export too (else they would be imports
        // the host does not allow); the stubs are never called.
        // `prepare` takes the invocation, too large to be passed in
        // registers, so it is one pointer; `upgrade` takes the list.
        format!(
            r#"(func $burn (param $n i32)
                (loop $again
                    (local.set $n (i32.sub (local.get $n) (i32.const 1)))
                    (br_if $again (local.get $n))))
            (func (export "diurna:plugin/planner@0.2.0#plan")
                (param i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i32)
                i32.const {plan_ret})
            (func (export "diurna:plugin/validator@0.2.0#validate")
                (param i32 i32 i32 i32 i32 i32 i64 i32) (result i32)
                i32.const {upgrade_ret})
            (func (export "diurna:plugin/commands@0.2.0#prepare") (param i32) (result i32)
                (call $burn (i32.const {iterations}))
                i32.const {plan_ret})
            (func (export "diurna:plugin/migrate@0.2.0#upgrade") (param i32 i32) (result i32)
                (call $burn (i32.const {iterations}))
                i32.const {upgrade_ret})"#
        )
    } else {
        String::new()
    };
    let wat = format!(
        r#"(module
            (memory (export "memory") 1)
            (data (i32.const 0) "{data}")
            (func (export "diurna:plugin/manifest@0.2.0#describe") (result i32)
                i32.const {ret})
            (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
                i32.const 0)
            {planner}
            {burner})"#
    );
    let mut module = wat::parse_str(wat).expect("the core module is valid text");

    let mut resolve = Resolve::default();
    let wit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../wit");
    let (package, _) = resolve.push_dir(&wit).expect("the WIT parses");
    let world = if let Some((name, exports)) = test_world(extra) {
        let source = format!(
            "package local:test;\nworld {name} {{\n  include diurna:plugin/base@0.2.0;\n{exports}}}\n"
        );
        let test = resolve
            .push_str(format!("{name}.wit"), &source)
            .expect("the test world parses");
        resolve
            .select_world(&[test], Some(name))
            .expect("the test world")
    } else {
        resolve
            .select_world(&[package], Some("base"))
            .expect("the base world")
    };
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8, false)
        .expect("metadata embeds");
    ComponentEncoder::default()
        .validate(true)
        .module(&module)
        .expect("the module is a plugin core module")
        .encode()
        .expect("the component encodes")
}

/// The name and exports of the extra world a component with `extra` is
/// built for; `None` for the plain `base` world.
fn test_world(extra: Extra) -> Option<(&'static str, &'static str)> {
    match extra {
        Extra::Nothing => None,
        Extra::Planner => Some((
            "with-planner",
            "  export diurna:plugin/planner@0.2.0;\n",
        )),
        Extra::Burner(_) => Some((
            "with-burner",
            "  export diurna:plugin/planner@0.2.0;\n  export diurna:plugin/validator@0.2.0;\n  export diurna:plugin/commands@0.2.0;\n  export diurna:plugin/migrate@0.2.0;\n",
        )),
    }
}
