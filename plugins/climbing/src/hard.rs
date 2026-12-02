//! Which sessions are hard.
//!
//! A session is hard in a discipline when its hardest send or project is
//! within the discipline's [`hard band`](Discipline::hard_band) of the hardest
//! send so far (including the session's own): one V grade for boulders, two
//! steps of the route table for routes. A discipline with no send so far has
//! nothing to be easy against, so any climb in it is hard.
//!
//! A session with no climbs logged (not played yet, or played and not logged
//! yet) is judged by its `target` grades. A session in the past that was not
//! played never happened and is not hard.

use diurna_sdk::prelude::*;

use crate::climbs::Status;
use crate::grade::{Discipline, Grade, Scales};
use crate::model::Session;

/// Why a session is hard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hard {
    /// The climb that makes it hard, in the preferred scale: "V5 sent",
    /// "V5 project" or "target V5".
    pub what: String,
}

/// The candidates a session is judged by: the grades of its climbs with how
/// they went; without climbs (not logged yet), its targets, unless it is a
/// session in the past that was not played, which never happened.
fn candidates(session: &Session, today: Date) -> Vec<(Grade, Option<Status>)> {
    if !session.climbs.is_empty() {
        session
            .climbs
            .iter()
            .map(|c| (c.grade, Some(c.status)))
            .collect()
    } else if session.played || session.date >= today {
        session.targets.iter().map(|g| (*g, None)).collect()
    } else {
        Vec::new()
    }
}

/// For each of `sessions` (in time order), whether it is hard.
pub(crate) fn hard_sessions(
    sessions: &[Session],
    today: Date,
    scales: &Scales,
) -> Vec<Option<Hard>> {
    // The hardest send so far, by discipline (Discipline::ALL order).
    let mut best: [Option<usize>; 2] = [None, None];
    sessions
        .iter()
        .map(|session| {
            for climb in &session.climbs {
                let slot = &mut best[climb.grade.discipline as usize];
                if climb.status == Status::Sent {
                    *slot = (*slot).max(Some(climb.grade.rank));
                }
            }
            let all = candidates(session, today);
            Discipline::ALL
                .iter()
                .find_map(|d| hard_in(*d, &all, best[*d as usize], scales))
        })
        .collect()
}

/// Whether the hardest of the `candidates` in `discipline` is hard against
/// `best`, the hardest send rank so far in the discipline, if any.
fn hard_in(
    discipline: Discipline,
    candidates: &[(Grade, Option<Status>)],
    best: Option<usize>,
    scales: &Scales,
) -> Option<Hard> {
    let top = candidates
        .iter()
        .filter(|(g, _)| g.discipline == discipline)
        .max_by_key(|(g, _)| g.rank)?;
    let hard = match best {
        Some(reference) => top.0.rank + discipline.hard_band() >= reference,
        None => true,
    };
    hard.then(|| Hard {
        what: describe(top, scales),
    })
}

/// "V5 sent", "V5 project" or "target V5".
fn describe(&(grade, status): &(Grade, Option<Status>), scales: &Scales) -> String {
    let label = grade.label(scales);
    match status {
        Some(status) => format!("{label} {}", status.word()),
        None => format!("target {label}"),
    }
}
