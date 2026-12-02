//! Parsing of the string-typed arguments that cross the Tauri boundary.
//!
//! Dates, edit scopes and repeat rules arrive as strings (see [`super::dto`]),
//! so that a bad one is reported as an [`ApiError`] with code
//! [`ErrorCode::Invalid`](super::ErrorCode::Invalid) instead of a decoding
//! failure that Tauri would reject before any of this code runs. Every
//! function here fails that way.

use diurna_core::{Date, Rule};
use diurna_sdk::Phase;
use diurna_store::{EditScope, Priority};

use super::error::ApiError;

/// Parses a `YYYY-MM-DD` date.
pub fn date(s: &str) -> Result<Date, ApiError> {
    Ok(Date::parse(s)?)
}

/// Parses an optional `YYYY-MM-DD` date.
pub fn opt_date(s: Option<&str>) -> Result<Option<Date>, ApiError> {
    s.map(date).transpose()
}

/// Parses a repeat rule: `"daily"`, `"weekdays"` or `"weekly"`.
pub fn rule(s: &str) -> Result<Rule, ApiError> {
    Ok(s.parse::<Rule>()?)
}

/// Parses an optional repeat rule.
pub fn opt_rule(s: Option<&str>) -> Result<Option<Rule>, ApiError> {
    s.map(rule).transpose()
}

/// Parses an edit scope: `"this"`, `"future"` or `"all"`.
pub fn scope(s: &str) -> Result<EditScope, ApiError> {
    match s {
        "this" => Ok(EditScope::This),
        "future" => Ok(EditScope::Future),
        "all" => Ok(EditScope::All),
        other => Err(ApiError::invalid(format!(
            "unknown edit scope {other:?}, expected \"this\", \"future\" or \"all\""
        ))),
    }
}

/// Parses an optional todo priority: `"low"`, `"normal"` or `"high"`.
pub fn opt_priority(s: Option<&str>) -> Result<Option<Priority>, ApiError> {
    s.map(|p| {
        p.parse::<Priority>()
            .map_err(|e| ApiError::invalid(e.to_string()))
    })
    .transpose()
}

/// Parses the phase a plugin field value is written in: `"plan"` or
/// `"actual"`.
pub fn phase(s: &str) -> Result<Phase, ApiError> {
    match s {
        "plan" => Ok(Phase::Plan),
        "actual" => Ok(Phase::Actual),
        other => Err(ApiError::invalid(format!(
            "unknown phase {other:?}, expected \"plan\" or \"actual\""
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::ErrorCode;

    #[test]
    fn dates_and_rules_parse_or_are_invalid() {
        assert_eq!(date("2026-10-11").ok(), Date::new(2026, 10, 11).ok());
        assert_eq!(date("11/10/2026").unwrap_err().code, ErrorCode::Invalid);
        assert_eq!(opt_date(None).ok(), Some(None));
        assert_eq!(opt_rule(Some("weekly")).ok(), Some(Some(Rule::Weekly)));
        assert_eq!(rule("hourly").unwrap_err().code, ErrorCode::Invalid);
    }

    #[test]
    fn priorities_parse_or_are_invalid() {
        assert_eq!(opt_priority(None).ok(), Some(None));
        assert_eq!(opt_priority(Some("high")).ok(), Some(Some(Priority::High)));
        let err = opt_priority(Some("urgent")).unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.contains("urgent"), "{}", err.message);
    }

    #[test]
    fn phases_parse_or_are_invalid() {
        assert_eq!(phase("plan").ok(), Some(Phase::Plan));
        assert_eq!(phase("actual").ok(), Some(Phase::Actual));
        assert_eq!(phase("both").unwrap_err().code, ErrorCode::Invalid);
    }

    #[test]
    fn scopes_parse_or_are_invalid() {
        assert!(matches!(scope("this"), Ok(EditScope::This)));
        assert!(matches!(scope("future"), Ok(EditScope::Future)));
        assert!(matches!(scope("all"), Ok(EditScope::All)));
        let err = scope("sometimes").unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.contains("sometimes"), "{}", err.message);
    }
}
