//! Entries of plugin collections: the typed side of `collection_entries`.
//!
//! A plugin declares collections in its manifest ([`diurna_sdk::CollectionDef`]); the user
//! (or, later, a command of the plugin) fills them with entries, each a list
//! of fields under a stable key. The store keeps the entries in the order the
//! user arranged them, and refuses an entry that breaks the collection's
//! rules, inside the same transaction that writes it, so the check cannot
//! race another writer:
//!
//! - **`unique`**: for each field named in [`CollectionRules::unique`], no two
//!   entries of the collection may hold an equal value. An entry without the
//!   field takes no part, so an optional identifier (a level ID) can be left
//!   blank on several entries. Equal means equal after decoding: `1` and `1.0`
//!   are the same number, and text compares exactly.
//! - **`max_entries`**: adding an entry to a full collection is refused.
//!   Editing one is not adding.
//!
//! Whether the fields are the ones the collection declares and fit their
//! kinds is the host's check, made before the store is called (like item
//! fields, see the crate docs). Every change is one undo step. Uninstalling
//! the owning plugin does not touch the entries.

use diurna_sdk::{Entry, Field, FieldValue};
use rusqlite::{params, Connection, OptionalExtension};

use crate::fields::check_write;
use crate::items::new_id;
use crate::{Store, StoreError};

/// What the store checks when an entry is put: the collection's `unique`
/// fields and its entry limit. Built from the collection's manifest entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionRules {
    /// Keys of the fields whose values must differ between entries.
    pub unique: Vec<String>,
    /// Most entries the collection may hold.
    pub max_entries: u32,
}

impl CollectionRules {
    /// Rules with these `unique` field keys and entry limit.
    pub fn new(unique: impl IntoIterator<Item = impl Into<String>>, max_entries: u32) -> Self {
        CollectionRules {
            unique: unique.into_iter().map(Into::into).collect(),
            max_entries,
        }
    }
}

/// The entries' fields as stored: the JSON list of `{key, value}`.
fn encode_fields(fields: &[Field]) -> Result<String, StoreError> {
    serde_json::to_string(fields)
        .map_err(|e| StoreError::InvalidPluginData(format!("cannot encode entry: {e}")))
}

/// Reads stored fields back; `collection` and `key` name the row if it is bad.
fn decode_fields(collection: &str, key: &str, json: &str) -> Result<Vec<Field>, StoreError> {
    serde_json::from_str(json).map_err(|e| StoreError::MalformedValue {
        table: "collection_entries",
        key: format!("{collection}/{key}"),
        detail: e.to_string(),
    })
}

/// The entry of a `(key, fields_json)` row.
fn entry_of(collection: &str, key: String, json: &str) -> Result<Entry, StoreError> {
    let fields = decode_fields(collection, &key, json)?;
    Ok(Entry { key, fields })
}

/// The entries of `(key, fields_json)` rows, in the order given.
fn entries_of(collection: &str, rows: Vec<(String, String)>) -> Result<Vec<Entry>, StoreError> {
    rows.into_iter()
        .map(|(key, json)| entry_of(collection, key, &json))
        .collect()
}

/// Fails if another entry of `collection` (not `key`) holds the same value in
/// a `unique` field as `fields`.
fn check_unique(
    conn: &Connection,
    collection: &str,
    rules: &CollectionRules,
    key: &str,
    fields: &[Field],
) -> Result<(), StoreError> {
    let wanted: Vec<(&str, &FieldValue)> = rules
        .unique
        .iter()
        .filter_map(|k| {
            fields
                .iter()
                .find(|f| f.key == *k)
                .map(|f| (k.as_str(), &f.value))
        })
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut stmt = conn.prepare_cached(
        "SELECT key, fields_json FROM collection_entries WHERE collection = ?1 AND key <> ?2",
    )?;
    let mut rows = stmt.query(params![collection, key])?;
    while let Some(row) = rows.next()? {
        let (other, json): (String, String) = (row.get(0)?, row.get(1)?);
        let theirs = decode_fields(collection, &other, &json)?;
        for (field, value) in &wanted {
            if theirs.iter().any(|f| f.key == *field && f.value == **value) {
                return Err(StoreError::NotUnique {
                    collection: collection.to_owned(),
                    field: (*field).to_owned(),
                    existing: other,
                });
            }
        }
    }
    Ok(())
}

/// The keys of `collection` in list order.
fn keys_in_order(conn: &Connection, collection: &str) -> Result<Vec<String>, StoreError> {
    let mut stmt = conn.prepare_cached(
        "SELECT key FROM collection_entries WHERE collection = ?1 ORDER BY position, key",
    )?;
    let keys = stmt
        .query_map([collection], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(keys)
}

/// Encodes `fields` and checks them like [`Store::put_collection_entry`] does
/// before it opens a step; returns the JSON.
pub(crate) fn check_entry(
    plugin: &str,
    collection: &str,
    key: Option<&str>,
    fields: &[Field],
) -> Result<String, StoreError> {
    if plugin.is_empty() || collection.is_empty() || key == Some("") {
        return Err(StoreError::InvalidPluginData(
            "the plugin, collection and key must not be empty".into(),
        ));
    }
    for field in fields {
        check_write(collection, &field.key, &field.value)?;
    }
    encode_fields(fields)
}

/// The body of a put, inside an open step: checks `rules` and writes the entry
/// `key`. Returns true if it replaced an existing entry.
pub(crate) fn put_entry_in(
    conn: &Connection,
    plugin: &str,
    collection: &str,
    rules: &CollectionRules,
    key: &str,
    fields: &[Field],
    json: &str,
) -> Result<bool, StoreError> {
    check_unique(conn, collection, rules, key, fields)?;
    let updated = conn.execute(
        "UPDATE collection_entries SET plugin = ?3, fields_json = ?4
         WHERE collection = ?1 AND key = ?2",
        params![collection, key, plugin, json],
    )?;
    if updated > 0 {
        return Ok(true);
    }
    let held: i64 = conn.query_row(
        "SELECT COUNT(*) FROM collection_entries WHERE collection = ?1",
        [collection],
        |r| r.get(0),
    )?;
    if held >= i64::from(rules.max_entries) {
        return Err(StoreError::CollectionFull {
            collection: collection.to_owned(),
            max: rules.max_entries,
        });
    }
    conn.execute(
        "INSERT INTO collection_entries (collection, key, plugin, fields_json, position)
         VALUES (?1, ?2, ?3, ?4,
             (SELECT COALESCE(MAX(position), 0) + 1 FROM collection_entries WHERE collection = ?1))",
        params![collection, key, plugin, json],
    )?;
    Ok(false)
}

/// Deletes an entry inside an open step; returns whether there was one.
pub(crate) fn delete_entry_in(
    conn: &Connection,
    collection: &str,
    key: &str,
) -> Result<bool, StoreError> {
    let removed = conn.execute(
        "DELETE FROM collection_entries WHERE collection = ?1 AND key = ?2",
        params![collection, key],
    )?;
    Ok(removed > 0)
}

impl Store {
    /// The entries of `collection`, in the order the user arranged them.
    /// A collection nobody has put an entry in is empty.
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedValue`] if a stored entry cannot be read;
    /// [`StoreError::Sqlite`] on database failure.
    pub fn list_collection_entries(&self, collection: &str) -> Result<Vec<Entry>, StoreError> {
        // A negative `LIMIT` is no limit in SQLite.
        entries_of(collection, self.read_rows(collection, -1)?)
    }

    /// The first `cap` entries of `collection` in list order, and whether that
    /// is all of them (`false` if there are more): what the host puts in a
    /// plugin's context.
    ///
    /// # Errors
    ///
    /// As [`Store::list_collection_entries`].
    pub fn collection_snapshot(
        &self,
        collection: &str,
        cap: usize,
    ) -> Result<(Vec<Entry>, bool), StoreError> {
        // One more than asked for tells whether there are more.
        let limit = i64::try_from(cap.saturating_add(1)).unwrap_or(i64::MAX);
        let mut rows = self.read_rows(collection, limit)?;
        let complete = rows.len() <= cap;
        rows.truncate(cap);
        Ok((entries_of(collection, rows)?, complete))
    }

    /// Up to `limit` `(key, fields_json)` rows of `collection` in list order
    /// (all of them if `limit` is negative).
    fn read_rows(&self, collection: &str, limit: i64) -> Result<Vec<(String, String)>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT key, fields_json FROM collection_entries WHERE collection = ?1
             ORDER BY position, key LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![collection, limit], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// The entry `key` of `collection`, if there is one.
    ///
    /// # Errors
    ///
    /// As [`Store::list_collection_entries`].
    pub fn get_collection_entry(
        &self,
        collection: &str,
        key: &str,
    ) -> Result<Option<Entry>, StoreError> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT fields_json FROM collection_entries WHERE collection = ?1 AND key = ?2",
                params![collection, key],
                |r| r.get(0),
            )
            .optional()?;
        json.map(|json| entry_of(collection, key.to_owned(), &json))
            .transpose()
    }

    /// Whether `collection` has an entry with this key.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn collection_entry_exists(&self, collection: &str, key: &str) -> Result<bool, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM collection_entries WHERE collection = ?1 AND key = ?2",
                params![collection, key],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Puts an entry into `collection`, owned by `plugin`: with a `key` that
    /// exists, its fields are replaced and its place kept; otherwise a new
    /// entry is added at the end, under `key` or, without one, under a
    /// generated stable key. Returns the stored entry.
    ///
    /// The `rules` are checked first (see the module docs). Saving an entry
    /// unchanged changes nothing and leaves no undo step.
    ///
    /// This is one undo step, labelled `Add entry` or `Edit entry`.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for an empty plugin, collection or
    /// key or a number that is not finite; [`StoreError::NotUnique`] and
    /// [`StoreError::CollectionFull`] for a rule broken;
    /// [`StoreError::Sqlite`] on database failure. Nothing is written then.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_sdk::{Field, FieldValue};
    /// use diurna_store::{CollectionRules, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let rules = CollectionRules::new(["level_id"], 1000);
    /// let name = |n: &str| vec![Field::new("name", FieldValue::Text(n.into()))];
    /// let a = store.put_collection_entry("gd", "gd/levels", &rules, None, &name("Bloodbath"))?;
    /// store.put_collection_entry("gd", "gd/levels", &rules, None, &name("Sonic Wave"))?;
    /// store.move_collection_entry("gd/levels", &a.key, 1)?;
    /// let titles: Vec<_> = store
    ///     .list_collection_entries("gd/levels")?
    ///     .into_iter()
    ///     .map(|e| e.fields[0].value.clone())
    ///     .collect();
    /// assert_eq!(titles[0], FieldValue::Text("Sonic Wave".into()));
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn put_collection_entry(
        &mut self,
        plugin: &str,
        collection: &str,
        rules: &CollectionRules,
        key: Option<&str>,
        fields: &[Field],
    ) -> Result<Entry, StoreError> {
        let json = check_entry(plugin, collection, key, fields)?;
        let key = key.map_or_else(new_id, str::to_owned);
        let tx = self.begin_step("Add entry")?;
        if put_entry_in(&tx, plugin, collection, rules, &key, fields, &json)? {
            tx.set_label("Edit entry")?;
        }
        tx.commit()?;
        Ok(Entry {
            key,
            fields: fields.to_vec(),
        })
    }

    /// Deletes the entry `key` of `collection` and returns whether there was
    /// one. Deleting a missing entry is not an error and leaves no undo step.
    ///
    /// Other values may still refer to the entry by key (a `ref` field); the
    /// store leaves them as they are, and undoing the delete heals them (D54).
    ///
    /// This is one undo step, labelled `Delete entry`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn delete_collection_entry(
        &mut self,
        collection: &str,
        key: &str,
    ) -> Result<bool, StoreError> {
        let tx = self.begin_step("Delete entry")?;
        let removed = delete_entry_in(&tx, collection, key)?;
        tx.commit()?;
        Ok(removed)
    }

    /// Moves the entry `key` to place `to` (0 is the first) in its
    /// collection's list; a place past the end means the end. Moving an entry
    /// to where it is changes nothing and leaves no undo step.
    ///
    /// This is one undo step, labelled `Move entry`.
    ///
    /// # Errors
    ///
    /// [`StoreError::EntryNotFound`] if the collection has no such entry;
    /// [`StoreError::Sqlite`] on database failure.
    pub fn move_collection_entry(
        &mut self,
        collection: &str,
        key: &str,
        to: usize,
    ) -> Result<(), StoreError> {
        // The order is read inside the step, so what is read is what is
        // rewritten. A refused or empty move drops the step with its
        // transaction.
        let tx = self.begin_step("Move entry")?;
        let mut order = keys_in_order(&tx, collection)?;
        let Some(from) = order.iter().position(|k| k == key) else {
            return Err(StoreError::EntryNotFound {
                collection: collection.to_owned(),
                key: key.to_owned(),
            });
        };
        let to = to.min(order.len() - 1);
        if to == from {
            return Ok(());
        }
        let moved = order.remove(from);
        order.insert(to, moved);
        for (index, key) in order.iter().enumerate() {
            let position = i64::try_from(index + 1).unwrap_or(i64::MAX);
            tx.execute(
                "UPDATE collection_entries SET position = ?3
                 WHERE collection = ?1 AND key = ?2 AND position <> ?3",
                params![collection, key, position],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
