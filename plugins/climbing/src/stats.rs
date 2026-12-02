//! The stat lines: session time in the view, then per discipline the hardest
//! send, the grade pyramid and the open projects.

use diurna_sdk::prelude::*;

use crate::climbs::Status;
use crate::grade::{Discipline, Grade, Scales};
use crate::model::{sessions, Session, SESSION_TYPE_ID};
use crate::settings::Settings;

/// Days of history the stats cover; the plugin asks the host for this many.
pub(crate) const HISTORY_DAYS: u32 = 90;
/// Days after today the plugin asks the host for.
pub(crate) const HISTORY_DAYS_AHEAD: u32 = 14;
/// Grades shown in a pyramid: the hardest ones with sends.
const PYRAMID_ROWS: usize = 4;
/// Grades listed under projects: the hardest open ones.
const PROJECT_GRADES: usize = 3;
/// The longest pyramid bar: when a row has more sends than this, the bars
/// scale to the largest row (the count after the bar stays exact).
const MAX_BAR: u32 = 12;
/// Separates the rows of a pyramid. The sidebar collapses new lines, so rows
/// are told apart by this instead.
const ROW_SEPARATOR: &str = " \u{b7} ";
/// One block of a pyramid bar.
const BLOCK: char = '\u{2587}';

/// The days the stat lines cover.
struct Scope<'a> {
    /// The range on screen, which the time line and the hardest send in the
    /// view follow.
    view: &'a View,
    /// The view in words ("this week"), for the hardest-send line.
    when: String,
    /// The days the history lines cover: the plugin's history request, from
    /// [`HISTORY_DAYS`] days before today to [`HISTORY_DAYS_AHEAD`] after. The
    /// host adds the items of the view on top, which must not change them.
    history: (Date, Date),
}

impl<'a> Scope<'a> {
    /// The scope of a `summarize` call on `view`.
    fn new(ctx: &Context, view: &'a View) -> Scope<'a> {
        let day = |offset: i64| ctx.today.add_days(offset).unwrap_or(ctx.today);
        Scope {
            view,
            when: view.phrase(ctx.today),
            history: (
                day(-i64::from(HISTORY_DAYS)),
                day(i64::from(HISTORY_DAYS_AHEAD)),
            ),
        }
    }

    /// Whether `date` is in the history range.
    fn in_history(&self, date: Date) -> bool {
        date >= self.history.0 && date <= self.history.1
    }
}

/// The stat lines. The time line and the hardest send "this week" cover the
/// range on screen (`view`); the pyramids and projects are over the history
/// the plugin asked for. A discipline with no climb in the history gets no
/// lines.
pub(crate) fn summarize(ctx: &Context, settings: &Settings, view: &View) -> Vec<Stat> {
    let all = sessions(ctx);
    let scope = Scope::new(ctx, view);
    let mut stats = vec![ctx.time_stat("Climbing sessions", SESSION_TYPE_ID, view)];
    let mut any = false;
    for discipline in Discipline::ALL {
        let history = History::of(&all, discipline, &scope);
        if history.is_empty() {
            continue;
        }
        any = true;
        stats.extend(history.stats(&settings.scales, &scope.when));
    }
    if !any {
        stats.push(Stat::new("Hardest send", "no sends logged yet"));
    }
    stats
}

/// What the sessions of the history logged in one discipline.
struct History {
    /// The discipline the lines are for.
    discipline: Discipline,
    /// Sends per rank over the history.
    sends: Vec<u32>,
    /// The hardest send rank in the view.
    best_in_view: Option<usize>,
    /// Open projects per rank: sessions and attempts since the last send at
    /// that rank.
    open: Vec<(u32, u32)>,
    /// Whether any climb was logged.
    any: bool,
}

impl History {
    /// Walks the played sessions in time order.
    fn of(sessions: &[Session], discipline: Discipline, scope: &Scope) -> History {
        let n = discipline.count();
        let mut history = History {
            discipline,
            sends: vec![0; n],
            best_in_view: None,
            open: vec![(0, 0); n],
            any: false,
        };
        for session in sessions.iter().filter(|s| s.played) {
            history.add(session, scope);
        }
        history
    }

    /// Adds one session. A session in the view counts for the hardest send of
    /// the view; one in the history range counts for the rest. Its projects
    /// open first, then its sends close every project of the same grade, this
    /// session's included.
    fn add(&mut self, session: &Session, scope: &Scope) {
        let in_history = scope.in_history(session.date);
        let climbs = || {
            session
                .climbs
                .iter()
                .filter(|c| c.grade.discipline == self.discipline)
        };
        let mut projected = vec![0u32; self.open.len()];
        let mut sent = Vec::new();
        for climb in climbs() {
            self.any |= in_history;
            let rank = climb.grade.rank;
            match climb.status {
                Status::Project => projected[rank] = projected[rank].saturating_add(climb.count),
                Status::Sent => {
                    sent.push(rank);
                    if in_history {
                        self.sends[rank] = self.sends[rank].saturating_add(climb.count);
                    }
                    if scope.view.contains(session.date) {
                        self.best_in_view = self.best_in_view.max(Some(rank));
                    }
                }
            }
        }
        if !in_history {
            return;
        }
        for (rank, attempts) in projected.into_iter().enumerate().filter(|(_, a)| *a > 0) {
            self.open[rank].0 = self.open[rank].0.saturating_add(1);
            self.open[rank].1 = self.open[rank].1.saturating_add(attempts);
        }
        for rank in sent {
            self.open[rank] = (0, 0);
        }
    }

    /// Whether nothing was logged in the discipline.
    fn is_empty(&self) -> bool {
        !self.any
    }

    /// The grade of `rank`, shown in the preferred scale.
    fn label(&self, rank: usize, scales: &Scales) -> String {
        Grade::new(self.discipline, rank).label(scales)
    }

    /// The hardest send of the history.
    fn best(&self) -> Option<usize> {
        self.sends.iter().rposition(|n| *n > 0)
    }

    /// The discipline's lines: hardest send (`when` names the view), pyramid
    /// and open projects.
    fn stats(&self, scales: &Scales, when: &str) -> Vec<Stat> {
        let name = self.discipline.name();
        let title = name[..1].to_uppercase() + &name[1..];
        let mut stats = Vec::new();
        let hardest = match self.best() {
            Some(best) => format!(
                "{} {}, {} in {HISTORY_DAYS} days",
                self.best_in_view
                    .map_or_else(|| "none".to_owned(), |r| self.label(r, scales)),
                when,
                self.label(best, scales)
            ),
            None => "no sends yet".to_owned(),
        };
        stats.push(Stat::new(format!("Hardest {name} send"), hardest));
        if self.best().is_some() {
            stats.push(Stat::new(
                format!("{title} pyramid ({HISTORY_DAYS} days)"),
                self.pyramid(scales),
            ));
        }
        if let Some(projects) = self.projects(scales) {
            stats.push(Stat::new(format!("{title} projects"), projects));
        }
        stats
    }

    /// The hardest grades with sends, hardest first, one `V5 ▇▇ 2` row each.
    /// A bar has a block per send until the largest row passes [`MAX_BAR`];
    /// then the bars scale to it, `ceil(n * 12 / largest)` blocks and at least
    /// one.
    fn pyramid(&self, scales: &Scales) -> String {
        let rows: Vec<(usize, u32)> = (0..self.sends.len())
            .rev()
            .filter(|rank| self.sends[*rank] > 0)
            .take(PYRAMID_ROWS)
            .map(|rank| (rank, self.sends[rank]))
            .collect();
        let largest = rows.iter().map(|(_, n)| *n).max().unwrap_or(0);
        rows.into_iter()
            .map(|(rank, n)| {
                let blocks = if largest <= MAX_BAR {
                    n
                } else {
                    (u64::from(n) * u64::from(MAX_BAR)).div_ceil(u64::from(largest)) as u32
                };
                let bar = BLOCK.to_string().repeat(blocks as usize);
                format!("{} {bar} {n}", self.label(rank, scales))
            })
            .collect::<Vec<_>>()
            .join(ROW_SEPARATOR)
    }

    /// The hardest grades still open, "V6 in 3 sessions (4 attempts)".
    fn projects(&self, scales: &Scales) -> Option<String> {
        let plural = |n: u32, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let parts: Vec<String> = (0..self.open.len())
            .rev()
            .filter(|rank| self.open[*rank].0 > 0)
            .take(PROJECT_GRADES)
            .map(|rank| {
                let (sessions, attempts) = self.open[rank];
                let tries = if attempts == sessions {
                    String::new()
                } else {
                    format!(" ({})", plural(attempts, "attempt"))
                };
                format!(
                    "{} in {}{tries}",
                    self.label(rank, scales),
                    plural(sessions, "session")
                )
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}
