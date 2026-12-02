---
paths:
  - "**/Cargo.toml"
  - "Cargo.lock"
  - "app/ui/package.json"
  - "app/ui/package-lock.json"
---

# Dependencies

- A new dependency is a design decision: say why the standard library or an
  existing dependency doesn't cover it, and prefer one that is well known,
  maintained and small. The plugins under `plugins/` depend only on
  `diurna-sdk`; an external crate there needs a stated reason, since it
  ships inside every `.wasm`.
- Rust: `cargo add name -p <crate>`. Versions used by more than one crate
  go in `[workspace.dependencies]` and are referenced as
  `name.workspace = true`. Never edit `Cargo.lock` by hand.
- UI: `npm --prefix app/ui install name` (`-D` for tooling). Never edit
  `package-lock.json` by hand.
- `wasmtime`, `wasmtime-wasi`, `wit-parser`, `wit-component` and the guest
  `wit-bindgen` move together. Follow D19 and "Upgrading wasmtime" in
  `docs/design-notes.md`, and record the new versions there.
- Every direct dependency is listed with its reason in the "Dependencies"
  section of `README.md`. Update that table in the same change.
