//! Types of the `validate` and `upgrade` hooks: the WIT `validator` and
//! `migrate` interfaces.
//!
//! The host calls [`Plugin::validate`](crate::Plugin::validate) on app writes
//! of the plugin's own fields and settings, after its own
//! [`FieldDef::check`](crate::FieldDef::check); a [`Problem`] refuses the write
//! and is shown under the cell or row. [`Plugin::upgrade`](crate::Plugin::upgrade)
//! converts stored values whose kind no longer matches the declaration.

use serde::{Deserialize, Serialize};

use crate::types::FieldValue;

/// What a value belongs to. WIT: `validator.owner`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    /// A field of the item type with this full id.
    ItemType(String),
    /// A field of the extension with this full id.
    Extension(String),
    /// A plugin setting.
    Setting,
    /// A field of an entry of the collection with this full id.
    Collection(String),
}

/// Something wrong with a value. WIT: `validator.problem`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let whole = Problem::new("Pick at least one day");
/// assert_eq!((whole.row, whole.column), (None, None));
///
/// let cell = Problem::cell(2, "start", "Start is after the end");
/// assert_eq!((cell.row, cell.column.as_deref()), (Some(2), Some("start")));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// The zero-based row of a rows field the problem is in.
    pub row: Option<u32>,
    /// The column key within the row.
    pub column: Option<String>,
    /// Shown to the user.
    pub message: String,
}

impl Problem {
    /// A problem with the value as a whole.
    pub fn new(message: impl Into<String>) -> Self {
        Problem {
            row: None,
            column: None,
            message: message.into(),
        }
    }

    /// A problem with one cell of a rows value.
    pub fn cell(row: u32, column: impl Into<String>, message: impl Into<String>) -> Self {
        Problem {
            row: Some(row),
            column: Some(column.into()),
            message: message.into(),
        }
    }
}

/// A stored value to upgrade. WIT: `migrate.stored`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    /// What the value belongs to.
    pub owner: Owner,
    /// The field key.
    pub key: String,
    /// The value in its stored (old) form.
    pub value: FieldValue,
}

impl Stored {
    /// The text of the value if it belongs to field `key` of the item type
    /// `type_id` (a full id) and is stored as text: the old form an
    /// [`upgrade`](crate::Plugin::upgrade) of a text field that became rows
    /// starts from. `None` for any other value.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let stored = Stored {
    ///     owner: Owner::ItemType("gym/session".into()),
    ///     key: "sets".into(),
    ///     value: FieldValue::Text("bench 3x5".into()),
    /// };
    /// assert_eq!(stored.item_type_text("gym/session", "sets"), Some("bench 3x5"));
    /// assert_eq!(stored.item_type_text("gym/session", "notes"), None);
    /// assert_eq!(stored.item_type_text("gym/other", "sets"), None);
    /// ```
    pub fn item_type_text(&self, type_id: &str, key: &str) -> Option<&str> {
        match (&self.owner, &self.value) {
            (Owner::ItemType(owner), FieldValue::Text(text))
                if owner == type_id && self.key == key =>
            {
                Some(text)
            }
            _ => None,
        }
    }
}
