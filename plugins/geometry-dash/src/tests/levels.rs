//! Which sessions the current level is read from.

use super::*;

#[test]
fn gd_current_level_ignores_sessions_older_than_the_history() {
    // Today is 2026-10-19. A session 120 days back is outside the 90 days the
    // plugin asks for; the host adds it to the context when it is on screen.
    let old = played_rows("old", "2026-06-21", 45, &[("Old Level", 0.0, 80.0, None)]);
    let c = ctx(vec![old]);
    let june = view(ViewKind::Month, "2026-06-01", "2026-06-30");
    let stats = GeometryDash::summarize(&c, &june);
    // The view's own lines show it ...
    assert!(
        stats.iter().any(|s| s.label == "Level: Old Level"),
        "{stats:?}"
    );
    assert_eq!(value_of(&stats, "GD sessions, in Jun 2026"), "45m of 45m");
    // ... but where you stand is read from the history only.
    assert_eq!(value_of(&stats, "Current level"), "none yet");
    assert_eq!(
        value_of(&GeometryDash::summarize(&c, &october()), "Current level"),
        "none yet"
    );
}
