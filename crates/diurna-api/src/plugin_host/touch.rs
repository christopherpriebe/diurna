//! [`Touch`]: the item types a command changed, reported to the host.

use std::collections::BTreeSet;

use diurna_host::Change;

use super::PluginHost;

/// The item types touched by a command, collected while it runs and reported
/// to the host when it has succeeded (see
/// `Db::run_changing` in the app crate).
#[derive(Debug, Default)]
pub struct Touch {
    types: BTreeSet<String>,
    everything: bool,
}

impl Touch {
    /// Notes item types.
    pub fn types<I, S>(&mut self, type_ids: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.types.extend(type_ids.into_iter().map(Into::into));
    }

    /// Notes the type of the stored item `id`, as it is right now. Call it
    /// before the change for what the item was and after for what it became.
    /// An unknown id or a failed read notes nothing.
    pub fn item(&mut self, store: &diurna_store::Store, id: &str) {
        if let Ok(Some(item)) = store.get_item(id) {
            self.types.insert(item.type_id);
        }
    }

    /// Notes the type of the stored item `id` and the types of its detached
    /// copies, for a command that deletes a series: the copies go with it,
    /// and a "this day" type change may have given one another type than the
    /// series has. Call it before the change. An unknown id notes nothing; if
    /// the copies cannot be read, the delete may still remove them, so
    /// [`Touch::everything`] is noted instead of guessing.
    pub fn item_and_copies(&mut self, store: &diurna_store::Store, id: &str) {
        self.item(store, id);
        match store.detached_types(id) {
            Ok(types) => self.types.extend(types),
            Err(_) => self.everything(),
        }
    }

    /// Notes that anything may have changed (undo).
    pub fn everything(&mut self) {
        self.everything = true;
    }

    /// Whether [`Touch::everything`] was called.
    pub fn is_everything(&self) -> bool {
        self.everything
    }

    /// Reports what was noted to `host` as a change at `now_ms` (epoch
    /// milliseconds): everything is marked dirty after [`Touch::everything`],
    /// else the plugins that read the noted types are. Nothing noted reports
    /// nothing.
    pub fn report(self, host: &PluginHost, now_ms: u64) {
        if self.everything {
            // Undo may have reverted settings, which timing reads.
            host.forget_all_timing();
            host.mark_all(now_ms);
        } else if !self.types.is_empty() {
            host.on_change(&Change::item(self.types), now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_reports_types_once_and_everything_as_mark_all() {
        let host = PluginHost::new(0).unwrap();
        let _ = host.lock().scheduler.due(10_000);

        Touch::default().report(&host, 20_000);
        assert_eq!(
            host.next_due_ms(),
            None,
            "nothing touched, nothing reported"
        );

        let mut touch = Touch::default();
        touch.types(["core/event", "core/event"]);
        touch.report(&host, 20_000);
        assert_eq!(host.next_due_ms(), Some(20_150));
    }
}
