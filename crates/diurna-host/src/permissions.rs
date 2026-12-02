//! Permissions a plugin names in its manifest.
//!
//! The host grants none today (architecture doc, "Permissions, versioning and
//! failures"): a plugin gets `host.log` and nothing else, so every name in the
//! manifest's `permissions` is only *requested*. [`unknown`] lists the names
//! this host does not know (anything but the `net:<host>` shape it expects to
//! support one day), and [`report_unknown`] logs each one to the plugin's log,
//! so a typo or a permission from a newer host is visible rather than
//! silently ignored. Either way the permission is requested, not granted.
//!
//! Reporting is the caller's job, after the plugin has been registered: a
//! runtime that is built but never registered (a losing duplicate, a refused
//! install) must not write into the log of the plugin that holds the id.

use diurna_sdk::Info;

use crate::logs::{Level, LogSink};

/// What a requested permission name means to this host. For classifying names
/// only: nothing here grants anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Permission {
    /// `net:<host>`: network access to one host. Known, but not supported
    /// yet, so it is not granted.
    Net,
    /// A name this host does not know.
    Unknown,
}

/// Classifies a permission name: `net:` followed by a host (no whitespace or
/// `/`) is [`Permission::Net`]; anything else is [`Permission::Unknown`].
fn parse(name: &str) -> Permission {
    match name.strip_prefix("net:") {
        Some(host)
            if !host.is_empty() && !host.contains(|c: char| c.is_whitespace() || c == '/') =>
        {
            Permission::Net
        }
        _ => Permission::Unknown,
    }
}

/// The permissions in `info` this host does not know, in manifest order.
///
/// # Examples
///
/// ```
/// use diurna_host::permissions::unknown;
/// use diurna_sdk::Info;
///
/// let info = Info::new("p", "P", "0.1.0")
///     .permission("net:www.strava.com")
///     .permission("files");
/// assert_eq!(unknown(&info), ["files"]);
/// ```
pub fn unknown(info: &Info) -> Vec<&str> {
    info.permissions
        .iter()
        .map(String::as_str)
        .filter(|name| parse(name) == Permission::Unknown)
        .collect()
}

/// Logs a warning to `sink`, under the plugin's id, for each unknown
/// permission in `info`. Call it once the plugin is registered (see the module
/// docs); the host that loads plugins does.
pub fn report_unknown(info: &Info, sink: &dyn LogSink) {
    for name in unknown(info) {
        sink.log(
            &info.id,
            Level::Warn,
            &format!("permission `{name}` is not known to this host; requested, not granted"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_net_needs_a_plain_host() {
        assert_eq!(parse("net:example.org"), Permission::Net);
        for bad in ["net:", "net:a b", "net:a/b", "NET:a", "net", "fs:/"] {
            assert_eq!(parse(bad), Permission::Unknown, "{bad}");
        }
    }

    #[test]
    fn permissions_unknown_lists_only_the_unrecognised_in_order() {
        let info = Info::new("p", "P", "0.1.0")
            .permission("zzz")
            .permission("net:example.org")
            .permission("aaa");
        assert_eq!(unknown(&info), ["zzz", "aaa"]);
    }
}
