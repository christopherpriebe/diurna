//! What the host needs besides `FieldDef::check` on write paths: normalising
//! a value to the declared form (`FieldDef::normalise`), telling whether a
//! stored value is of the kind the field declares today (`FieldKind::holds`),
//! and asking a manifest which hooks it provides (`Info::provides`).

use diurna_sdk::prelude::*;

fn text(s: &str) -> CellValue {
    CellValue::Text(s.into())
}

fn choices(values: &[&str]) -> FieldValue {
    FieldValue::Choices(values.iter().map(|s| (*s).to_owned()).collect())
}

#[test]
fn sdk_normalise_choices_follow_the_declared_order() {
    let def = FieldDef::setting("days", Kind::choices(["mon", "tue", "wed"]));
    let mut value = choices(&["wed", "mon"]);
    def.normalise(&mut value);
    assert_eq!(value, choices(&["mon", "wed"]));
    // Already in order: untouched.
    def.normalise(&mut value);
    assert_eq!(value, choices(&["mon", "wed"]));
    // Other kinds are left alone.
    let mut number = FieldValue::Number(3.0);
    def.normalise(&mut number);
    assert_eq!(number, FieldValue::Number(3.0));
}

#[test]
fn sdk_normalise_rows_put_cells_in_column_order_and_sort_choices_cells() {
    let def = FieldDef::setting(
        "plan",
        Kind::rows()
            .column(ColumnDef::new("name", CellKind::text()).required())
            .column(ColumnDef::new(
                "days",
                CellKind::choices(["mon", "tue", "wed"]),
            )),
    );
    let mut value = FieldValue::Rows(vec![Row::new()
        .cell("days", CellValue::Choices(vec!["wed".into(), "mon".into()]))
        .cell("extra", CellValue::Flag(true))
        .cell("name", text("a"))]);
    def.normalise(&mut value);
    let FieldValue::Rows(rows) = &value else {
        panic!("rows stay rows");
    };
    let keys: Vec<_> = rows[0].cells.iter().map(|c| c.key.as_str()).collect();
    // Declared columns first, an undeclared cell last.
    assert_eq!(keys, ["name", "days", "extra"]);
    assert_eq!(
        rows[0].get("days"),
        Some(&CellValue::Choices(vec!["mon".into(), "wed".into()]))
    );
    assert!(def.check(&value).is_ok());
}

#[test]
fn sdk_kind_holds_tells_the_variant_a_kind_stores() {
    let number = FieldKind::from(Kind::number());
    assert!(number.holds(&FieldValue::Number(1.0)));
    assert!(!number.holds(&FieldValue::Text("1".into())));
    // Bounds are not looked at: only the variant.
    let bounded = FieldKind::from(Kind::number().range(0.0, 1.0));
    assert!(bounded.holds(&FieldValue::Number(99.0)));
    assert!(FieldKind::from(Kind::rows()).holds(&FieldValue::Rows(vec![])));
    assert!(!FieldKind::from(Kind::rows()).holds(&FieldValue::Text(String::new())));
    assert!(FieldKind::Time.holds(&FieldValue::Time(5)));
    assert!(!FieldKind::Time.holds(&FieldValue::Duration(5)));
    assert!(FieldKind::choices(["a"]).holds(&FieldValue::Choices(vec![])));
    assert!(!FieldKind::choices(["a"]).holds(&FieldValue::Choice("a".into())));
    assert!(FieldKind::Flag.holds(&FieldValue::Flag(true)));
    assert!(FieldKind::Day.holds(&FieldValue::Day(Date::new(2026, 10, 13).unwrap())));
    assert!(FieldKind::Segments.holds(&FieldValue::Segments(vec![])));
    assert!(FieldKind::reference("p/c").holds(&FieldValue::Ref("k".into())));
}

#[test]
fn sdk_info_provides_reads_the_declared_hooks() {
    let info = Info::new("p", "P", "1").hooks([Hook::Plan, Hook::Validate]);
    assert!(info.provides(Hook::Plan));
    assert!(info.provides(Hook::Validate));
    assert!(!info.provides(Hook::Check));
    assert!(!Info::new("q", "Q", "1").provides(Hook::Timing));
}
