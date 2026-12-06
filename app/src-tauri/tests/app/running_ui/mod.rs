//! Support for `api_plugins_running.rs`: [`Ui`], a model of the plugin state
//! the front end holds, and the helpers that read the occupancy it keeps.
//!
//! [`Ui`] mirrors the merge rules of `app/ui/src/lib/pluginState.ts`
//! (`applyUpdate`, `applyResult`, `occupancyFor`) so the tests see what the UI
//! would draw. Only that merge is modelled; everything it is fed (commands,
//! `plugins:update` events) comes from the real app and driver.

use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use diurna_core::Date;
use serde_json::{json, Value};

use crate::ipc_contract::harness::Harness;
use crate::ipc_contract::{fixture, result_check};

/// The id of the running plugin.
pub const RUNNING: &str = "running";
/// How long a test waits for an event it expects.
pub const WAIT: Duration = Duration::from_secs(20);
/// The days the tests have on screen: first day and the day after the last.
pub const WINDOW: (&str, &str) = ("2026-10-11", "2026-10-18");

/// Calls a command that must succeed.
pub fn call(harness: &Harness, command: &str, args: Value) -> Value {
    harness
        .invoke(command, &args)
        .unwrap_or_else(|err| panic!("{command} failed: {err}"))
}

/// Checks `value` against the contract fixture's type expression `spec`.
pub fn assert_contract(spec: &str, value: &Value, at: &str) {
    let mut errors = Vec::new();
    let mut seen = result_check::Seen::default();
    result_check::check_result(
        &fixture::contract(),
        spec,
        value,
        at,
        &mut seen,
        &mut errors,
    );
    assert!(errors.is_empty(), "{errors:#?}");
}

/// The plugin state the way the UI holds it, merged by the rules of
/// `app/ui/src/lib/pluginState.ts` (`applyUpdate`, `applyResult`,
/// `occupancyFor`).
pub struct Ui {
    /// The last revision applied; -1 before the first update.
    pub revision: i64,
    /// The proposals on offer, by plugin and key.
    pub proposals: BTreeMap<(String, String), Value>,
    occupancy: Value,
    /// Warnings of every plugin, as of its latest check.
    warnings: Vec<Value>,
    /// The `PluginStats` of every plugin, as of its latest summary.
    stats: Vec<Value>,
    /// The ids of the plugins listed by the latest update.
    plugins: Vec<String>,
    /// Every proposal an update added or changed: (revision, plugin, key).
    pub offered: Vec<(i64, String, String)>,
}

/// The plugin and key of a proposal or a proposal reference.
fn id_of(proposal: &Value) -> (String, String) {
    let text = |name: &str| proposal[name].as_str().expect("a string").to_owned();
    (text("plugin"), text("key"))
}

/// The strings of the array `value`.
fn strings(value: &Value) -> Vec<String> {
    let items = value.as_array().expect("a list");
    items
        .iter()
        .map(|s| s.as_str().expect("a string").to_owned())
        .collect()
}

impl Ui {
    /// The UI after `plugin_state`, which replaces the proposals.
    pub fn start(harness: &Harness) -> Ui {
        let mut ui = Ui {
            revision: -1,
            proposals: BTreeMap::new(),
            occupancy: Value::Null,
            warnings: Vec::new(),
            stats: Vec::new(),
            plugins: Vec::new(),
            offered: Vec::new(),
        };
        let state = call(harness, "plugin_state", json!({}));
        assert_contract("PluginsUpdate", &state, "plugin_state");
        assert!(ui.apply(&state, true));
        ui
    }

    /// Applies a proposal diff: removed ones go, added and updated ones
    /// replace or join by plugin and key.
    fn apply_diff(&mut self, diff: &Value, revision: i64) {
        for kind in ["added", "updated"] {
            for proposal in diff[kind].as_array().expect("a list") {
                let key = id_of(proposal);
                self.offered.push((revision, key.0.clone(), key.1.clone()));
                self.proposals.insert(key, proposal.clone());
            }
        }
        for gone in diff["removed"].as_array().expect("a list") {
            self.proposals.remove(&id_of(gone));
        }
    }

    /// Applies the result of `accept_proposal` (its revision and proposal
    /// diff), unless the state is already newer.
    pub fn apply_result(&mut self, result: &Value) {
        let revision = result["revision"].as_i64().expect("a revision");
        if revision < self.revision {
            return;
        }
        self.revision = revision;
        self.apply_diff(&result["diff"], revision);
    }

    /// Merges an update; false if it is older than the state (dropped). With
    /// `full` (`plugin_state`) the proposals are replaced.
    fn apply(&mut self, update: &Value, full: bool) -> bool {
        let revision = update["revision"].as_i64().expect("a revision");
        if revision < self.revision {
            return false;
        }
        let (checked, planned) = (strings(&update["checked"]), strings(&update["planned"]));
        let listed: Vec<String> = update["plugins"]
            .as_array()
            .expect("plugins")
            .iter()
            .map(|p| p["id"].as_str().expect("an id").to_owned())
            .collect();
        let gone: Vec<String> = if listed.is_empty() {
            Vec::new()
        } else {
            let all = self.plugins.iter();
            all.filter(|id| !listed.contains(id)).cloned().collect()
        };
        let keep = |own: &Value, dropped: &[String]| {
            let plugin = own["plugin"].as_str().expect("a plugin").to_owned();
            !dropped.contains(&plugin) && !gone.contains(&plugin)
        };
        self.warnings.retain(|w| keep(w, &checked));
        self.warnings
            .extend(update["warnings"].as_array().expect("warnings").clone());
        self.stats.retain(|s| keep(s, &planned));
        self.stats
            .extend(update["stats"].as_array().expect("stats").clone());
        if !update["occupancy"].is_null() {
            self.occupancy = update["occupancy"].clone();
        }
        self.plugins = listed;
        if full {
            self.proposals.clear();
        }
        self.apply_diff(&update["proposals"], revision);
        self.revision = revision;
        true
    }

    /// Applies events until `done` holds, within [`WAIT`]; returns how many
    /// events it applied.
    pub fn until(
        &mut self,
        harness: &Harness,
        events: &Receiver<String>,
        done: impl Fn(&Ui) -> bool,
    ) -> usize {
        let deadline = Instant::now() + WAIT;
        let mut applied = 0;
        while !done(self) {
            let left = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_default();
            let payload = events.recv_timeout(left).unwrap_or_else(|_| {
                panic!(
                    "no matching plugins:update event after {applied}; {}",
                    self.summary(harness)
                )
            });
            let update: Value = serde_json::from_str(&payload).expect("a JSON payload");
            assert_contract("PluginsUpdate", &update, "update");
            applied += usize::from(self.apply(&update, false));
        }
        applied
    }

    /// Whether the plugins have settled and the UI holds where they ended: no
    /// recompute is running or due, and the UI has applied the update of the
    /// last one.
    ///
    /// A single update can be a legitimate step on the way: a recompute plans
    /// every planner of its batch against the standing proposals from before
    /// it (D22), so when sleep and running are planned together the ghosts
    /// avoid the nights of the previous round (none, on the first), and the
    /// feedback round that follows places them again. Only the settled state
    /// is planned against the proposals the UI holds.
    ///
    /// Holding the store lock keeps the driver out (it holds the lock for the
    /// whole of a recompute), so what the host says cannot move while it is
    /// read. When this is false, an update is still on its way: the one of the
    /// recompute that bumped the revision, or of the one that is due.
    pub fn settled(&self, harness: &Harness) -> bool {
        let _store = harness.db().lock_store();
        let host = harness.db().host();
        host.next_due_ms().is_none()
            && i64::try_from(host.revision()).is_ok_and(|r| r == self.revision)
    }

    /// What the UI holds and how the plugin is doing, for a failure message.
    pub fn summary(&self, harness: &Harness) -> String {
        let keys: Vec<_> = self
            .proposals
            .keys()
            .map(|(p, k)| format!("{p}:{k}"))
            .collect();
        let listed = call(harness, "list_plugins", json!({}));
        let health = listed
            .as_array()
            .and_then(|all| all.iter().find(|p| p["id"] == RUNNING))
            .map(|p| p["health"].to_string());
        let logs = call(harness, "plugin_logs", json!({ "plugin": RUNNING }));
        let logs: Vec<String> = logs
            .as_array()
            .map(|lines| {
                let tail = lines.iter().rev().take(5).rev();
                tail.map(|l| format!("{}: {}", l["level"], l["message"]))
                    .collect()
            })
            .unwrap_or_default();
        format!(
            "revision {}, proposals {keys:?}, warnings {:?}, stats {:?}, health {health:?}, log {logs:?}",
            self.revision,
            self.running(&self.warnings),
            self.running(&self.stats),
        )
    }

    /// The entries of `list` (warnings or stats) of the running plugin.
    pub fn running<'a>(&self, list: &'a [Value]) -> Vec<&'a Value> {
        list.iter().filter(|e| e["plugin"] == RUNNING).collect()
    }

    /// The warnings of every plugin, as of its latest check.
    pub fn warnings(&self) -> &[Value] {
        &self.warnings
    }

    /// The lines of the running plugin's stats.
    pub fn stat_lines(&self) -> Vec<&Value> {
        self.running(&self.stats)
            .into_iter()
            .flat_map(|s| s["stats"].as_array().expect("lines"))
            .collect()
    }

    /// The running plugin's ghosts.
    pub fn ghosts(&self) -> Vec<&Value> {
        self.proposals
            .iter()
            .filter(|((plugin, _), p)| plugin == RUNNING && p["mode"] == "ghost")
            .map(|(_, p)| p)
            .collect()
    }

    /// The occupancy entry of the running plugin's proposal `key`.
    pub fn occupancy_of_proposal(&self, key: &str) -> Option<&Value> {
        self.entry(&format!("proposal:{RUNNING}:{key}"))
    }

    /// The occupancy entry with `context_id`, if the occupancy covers the
    /// days on screen ([`WINDOW`]): until the next run replaces an older
    /// window the UI draws none.
    pub fn entry(&self, context_id: &str) -> Option<&Value> {
        let covers = self.occupancy["from"].as_str()? <= WINDOW.0
            && self.occupancy["to"].as_str()? >= WINDOW.1;
        if !covers {
            return None;
        }
        self.occupancy["items"]
            .as_array()?
            .iter()
            .find(|e| e["context_id"] == context_id)
    }
}

/// Minutes since the epoch day 0 of `date` plus `minute` of that day.
pub fn absolute(date: &Value, minute: &Value) -> i64 {
    let day = Date::parse(date.as_str().expect("a date")).expect("a valid date");
    day.to_epoch_days() * 1440 + minute.as_i64().expect("minutes")
}

/// The absolute `(start, end)` of `span` on `date`.
pub fn absolute_span(date: &Value, span: &Value) -> (i64, i64) {
    (absolute(date, &span["start"]), absolute(date, &span["end"]))
}

/// Whether the attachments of the proposal's entry are a warm-up of `warmup`
/// minutes before its plan and a cool-down of `cooldown` minutes after it.
pub fn has_prep(entry: &Value, warmup: i64, cooldown: i64) -> bool {
    let planned = &entry["planned"];
    let (start, end) = (planned["start"].as_i64(), planned["end"].as_i64());
    let attachments = entry["attachments"].as_array().expect("attachments");
    let span_of = |label: &str| {
        let found = attachments.iter().find(|a| a["label"] == label);
        found.map(|a| (a["span"]["start"].as_i64(), a["span"]["end"].as_i64()))
    };
    let occupied = (
        entry["occupied"]["start"].as_i64(),
        entry["occupied"]["end"].as_i64(),
    );
    attachments.len() == 2
        && attachments.iter().all(|a| a["plugin"] == RUNNING)
        && span_of("Warm-up") == Some((start.map(|s| s - warmup), start))
        && span_of("Cool-down") == Some((end, end.map(|e| e + cooldown)))
        && occupied == (start.map(|s| s - warmup), end.map(|e| e + cooldown))
}
