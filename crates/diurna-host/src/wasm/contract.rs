//! Which contract a component speaks and whether it keeps the promises of its
//! manifest.
//!
//! The host binds one contract, `diurna:plugin@0.2` (the package version is
//! the contract version, see "Versioning rules" in
//! `docs/designs/wit-0.2-design.md`; there is no support for older ones, D66).
//! The one a component speaks is the version of its `diurna:plugin/manifest`
//! export: the host looks at the export names of the compiled component,
//! before instantiating anything. Patch versions do not matter (`0.2.7` is
//! `0.2`); anything else is [`WasmLoadError::UnsupportedContract`]. A future
//! 0.3 adds a variant here and its own bindings.
//!
//! A manifest declares the hooks the plugin provides. Each needs the
//! interface of the same name, and a declared hook whose interface is not
//! exported is a load error ([`check_hooks`]); an exported interface that is
//! not declared is never called (the runtime checks `Info::provides`).

use diurna_sdk::Info;

use super::WasmLoadError;

/// The interface the host looks for to tell the contract.
const MANIFEST: &str = "diurna:plugin/manifest@";

/// The contracts the host loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Contract {
    /// The current `diurna:plugin@0.2`: only the manifest is required.
    V0_2,
}

impl Contract {
    /// The contract as `major.minor`, e.g. `"0.2"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Contract::V0_2 => "0.2",
        }
    }

    /// The contract a version string (`"0.2.0"`) belongs to, if the host loads
    /// it.
    fn of_version(version: &str) -> Option<Contract> {
        match version.split('.').take(2).collect::<Vec<_>>()[..] {
            ["0", "2"] => Some(Contract::V0_2),
            _ => None,
        }
    }
}

/// The contract of a component and the exact version of its manifest export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Detected {
    /// What the host binds.
    pub(super) contract: Contract,
    /// The version in the export name, e.g. `"0.2.0"`.
    pub(super) version: String,
}

/// Finds the contract in the export names of a component.
///
/// # Errors
///
/// [`WasmLoadError::UnsupportedContract`] if the manifest is exported at a
/// version the host does not load (or at two); [`WasmLoadError::Instantiate`]
/// if there is no manifest export at all, i.e. the component is not a plugin.
pub(super) fn detect(exports: &[String]) -> Result<Detected, WasmLoadError> {
    let versions: Vec<&str> = exports
        .iter()
        .filter_map(|name| name.strip_prefix(MANIFEST))
        .collect();
    match versions[..] {
        [] => Err(WasmLoadError::Instantiate(
            "the component does not export `diurna:plugin/manifest` (it is not a Diurna plugin)"
                .to_owned(),
        )),
        [version] => Contract::of_version(version)
            .map(|contract| Detected {
                contract,
                version: version.to_owned(),
            })
            .ok_or_else(|| WasmLoadError::UnsupportedContract(version.to_owned())),
        _ => Err(WasmLoadError::UnsupportedContract(versions.join(" and "))),
    }
}

/// Checks that every hook `info` declares has its interface among `exports`,
/// at the minor version of `contract`.
///
/// # Errors
///
/// [`WasmLoadError::HookNotExported`] for the first declared hook without its
/// interface.
pub(super) fn check_hooks(
    contract: Contract,
    info: &Info,
    exports: &[String],
) -> Result<(), WasmLoadError> {
    for &hook in &info.hooks {
        let (name, interface) = (hook.name(), hook.interface());
        let prefix = format!("diurna:plugin/{interface}@");
        let exported = exports.iter().any(|export| {
            export
                .strip_prefix(&prefix)
                .and_then(Contract::of_version)
                .is_some_and(|found| found == contract)
        });
        if !exported {
            return Err(WasmLoadError::HookNotExported {
                hook: name,
                interface: format!("{prefix}{}.x", contract.as_str()),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_sdk::Hook;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn wasm_contract_is_the_version_of_the_manifest_export() {
        let found = detect(&names(&[
            "diurna:plugin/manifest@0.2.0",
            "diurna:plugin/rules@0.2.0",
        ]));
        assert_eq!(
            found,
            Ok(Detected {
                contract: Contract::V0_2,
                version: "0.2.0".to_owned()
            })
        );
        // Patch versions of a supported minor are the same contract.
        assert_eq!(
            detect(&names(&["diurna:plugin/manifest@0.2.9"]))
                .unwrap()
                .contract,
            Contract::V0_2
        );
    }

    #[test]
    fn wasm_contract_other_versions_are_unsupported_and_say_so() {
        for version in ["0.1.0", "0.3.0", "0.0.1", "1.0.0"] {
            let name = format!("diurna:plugin/manifest@{version}");
            let err = detect(&names(&[&name])).unwrap_err();
            assert_eq!(err, WasmLoadError::UnsupportedContract(version.to_owned()));
            assert_eq!(
                err.to_string(),
                format!("contract {version} unsupported; this host loads 0.2")
            );
        }
        let both = detect(&names(&[
            "diurna:plugin/manifest@0.1.0",
            "diurna:plugin/manifest@0.2.0",
        ]));
        assert_eq!(
            both,
            Err(WasmLoadError::UnsupportedContract(
                "0.1.0 and 0.2.0".to_owned()
            ))
        );
    }

    #[test]
    fn wasm_contract_a_component_without_a_manifest_is_not_a_plugin() {
        let err = detect(&names(&["wasi:cli/run@0.2.6"])).unwrap_err();
        assert!(matches!(err, WasmLoadError::Instantiate(m) if m.contains("not a Diurna plugin")));
    }

    #[test]
    fn wasm_contract_declared_hooks_need_their_interface_at_the_same_minor() {
        let info = Info::new("p", "P", "1").hooks([Hook::Plan, Hook::Upgrade]);
        let ok = names(&[
            "diurna:plugin/manifest@0.2.0",
            "diurna:plugin/planner@0.2.0",
            "diurna:plugin/migrate@0.2.0",
        ]);
        assert_eq!(check_hooks(Contract::V0_2, &info, &ok), Ok(()));

        let missing = names(&[
            "diurna:plugin/manifest@0.2.0",
            "diurna:plugin/planner@0.2.0",
        ]);
        let err = check_hooks(Contract::V0_2, &info, &missing).unwrap_err();
        assert_eq!(
            err,
            WasmLoadError::HookNotExported {
                hook: "upgrade",
                interface: "diurna:plugin/migrate@0.2.x".to_owned()
            }
        );
        assert!(err.to_string().contains("`upgrade`"), "{err}");

        // An interface of another minor does not count.
        let other = names(&["diurna:plugin/planner@0.1.0", "diurna:plugin/migrate@0.2.0"]);
        assert!(check_hooks(Contract::V0_2, &info, &other).is_err());
    }

    #[test]
    fn wasm_contract_every_hook_names_its_interface() {
        let interfaces: Vec<_> = Hook::ALL.iter().map(|h| h.interface()).collect();
        assert_eq!(
            interfaces,
            [
                "extension",
                "planner",
                "rules",
                "stats",
                "parser",
                "commands",
                "validator",
                "migrate"
            ]
        );
    }
}
