//! Finds the store's public mutators by reading its source.
//!
//! A mutator is a public function that opens an undo step, which in the source
//! is a function containing a `begin_step(` call. `tests/undo.rs` uses the
//! list to require a round-trip case for each one, so a new mutator cannot
//! ship without proof that one undo restores it.
//!
//! The same scan also lists every public `&mut self` function
//! ([`mutating_methods`]), so that `tests/undo.rs` can require each to open a
//! step, to call one that does, or to be named on an explicit allowlist.
//!
//! It also lists the public `&self` functions whose body runs a write or opens
//! a transaction ([`shared_writers`]), so that a writer declared as `&self`
//! cannot escape the same check.
//!
//! This is a line scanner, not a parser. It is exact for the way the store is
//! written (one declaration per line, `fn` items at any indent) and fails
//! loudly, in [`undo_step_openers`], where it cannot tell.

use std::fs;
use std::path::{Path, PathBuf};

/// The name of every public function in the store's `src/` that opens an undo
/// step, sorted and without duplicates.
///
/// The undo module itself is skipped: it defines `begin_step`.
///
/// # Panics
///
/// If a `begin_step(` call sits outside a public function (in a private or
/// `pub(crate)` helper). The helper's public callers would be missed, so the
/// scan refuses instead of guessing; name them here once that happens.
pub fn undo_step_openers() -> Vec<String> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for path in rust_files(&src) {
        if path.starts_with(src.join("undo")) || path == src.join("undo.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        // The function a line belongs to is the last one declared above it.
        let mut current = None;
        for line in source.lines() {
            if let Some(declaration) = declared(line) {
                current = Some(declaration);
            }
            if line.trim_start().starts_with("//") || !line.contains("begin_step(") {
                continue;
            }
            match &current {
                Some((name, true)) => found.push(name.clone()),
                other => panic!(
                    "{}: begin_step is called outside a public function ({other:?}); \
                     cover the public callers of this helper with roundtrip! cases \
                     (and extend this scan to name them)",
                    path.display()
                ),
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Every `.rs` file below `dir`, recursively.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

/// The name and visibility of the function a line declares: any
/// `[pub[(..)]] [const|async|unsafe]* fn name`; public only for a bare `pub`.
fn declared(line: &str) -> Option<(String, bool)> {
    let mut rest = line.trim_start();
    let mut public = false;
    if let Some(after) = rest.strip_prefix("pub") {
        if let Some(restricted) = after.strip_prefix('(') {
            // `pub(crate)`, `pub(super)`, `pub(in path)`: not public.
            rest = restricted[restricted.find(')')? + 1..].trim_start();
        } else if after.starts_with(char::is_whitespace) {
            public = true;
            rest = after.trim_start();
        } else {
            return None;
        }
    }
    loop {
        let before = rest;
        for qualifier in ["const", "async", "unsafe"] {
            if let Some(after) = rest.strip_prefix(qualifier) {
                if after.starts_with(char::is_whitespace) {
                    rest = after.trim_start();
                }
            }
        }
        if rest == before {
            break;
        }
    }
    let rest = rest.strip_prefix("fn")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let name: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    Some((name, public))
}

/// A public method of the store and what its body does.
#[derive(Debug, Clone)]
pub struct MutatingMethod {
    /// The function's name.
    pub name: String,
    /// Whether its body calls `begin_step(`.
    pub opens_step: bool,
    /// The body, from the declaration to the closing brace.
    pub body: String,
}

/// Every public function in the store's `src/` that takes `&mut self`,
/// sorted by name. The undo module is skipped, as for [`undo_step_openers`].
///
/// The body of a method is read as running to the next line that is exactly
/// four spaces and a closing brace, which is how `rustfmt` closes a method of
/// an `impl` block.
///
/// # Panics
///
/// If a method's body is not closed that way.
pub fn mutating_methods() -> Vec<MutatingMethod> {
    public_methods("&mut self")
}

/// Every public `&self` function in the store's `src/` whose body runs
/// `.execute(`, `execute_batch(` or any `transaction`, sorted by name: a
/// writer that does not need `&mut self`. The undo module is skipped.
///
/// Comment lines are ignored. Same body rules and panics as
/// [`mutating_methods`].
pub fn shared_writers() -> Vec<MutatingMethod> {
    public_methods("&self")
        .into_iter()
        .filter(|m| writes_directly(&m.body))
        .collect()
}

/// Whether a method body runs `.execute(`, `execute_batch(` or any
/// `transaction` itself, ignoring comment lines.
pub fn writes_directly(body: &str) -> bool {
    body.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .any(|l| {
            l.contains(".execute(") || l.contains("execute_batch(") || l.contains("transaction")
        })
}

/// Whether a method body only delegates to an undo-step opener: it calls
/// `self.<opener>(` for one of `openers` and writes nothing itself (see
/// [`writes_directly`]), so a method that also writes outside the step does
/// not count.
pub fn delegates_to_opener(body: &str, openers: &[&str]) -> bool {
    !writes_directly(body)
        && openers
            .iter()
            .any(|opener| body.contains(&format!("self.{opener}(")))
}

/// Every public function in the store's `src/` whose signature contains
/// `receiver`, sorted by name.
fn public_methods(receiver: &str) -> Vec<MutatingMethod> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for path in rust_files(&src) {
        if path.starts_with(src.join("undo")) {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = source.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some((name, true)) = declared(line) else {
                continue;
            };
            // The signature runs to the line that opens the body.
            let Some(open) = (i..lines.len()).find(|&j| lines[j].trim_end().ends_with('{')) else {
                continue;
            };
            if !lines[i..=open].iter().any(|l| l.contains(receiver)) {
                continue;
            }
            let close = (open..lines.len())
                .find(|&j| lines[j] == "    }")
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the body of {name} does not end in `    }}`",
                        path.display()
                    )
                });
            let body = lines[i..=close].join("\n");
            found.push(MutatingMethod {
                name,
                opens_step: body.contains("begin_step("),
                body,
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}
