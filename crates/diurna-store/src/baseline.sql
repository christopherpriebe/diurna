-- The baseline schema, applied to a new database at `user_version` 1 by
-- src/schema.rs. The undo triggers are not here: src/undo/generator.rs writes
-- them from the tables' column lists and schema.rs runs them after this file.
--
-- Dates are `YYYY-MM-DD` text, times are minutes from midnight.

CREATE TABLE items (
    id            TEXT PRIMARY KEY NOT NULL CHECK (id <> ''),
    type_id       TEXT NOT NULL CHECK (type_id <> ''),
    title         TEXT NOT NULL,
    date          TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    start_min     INTEGER NOT NULL CHECK (start_min >= 0),
    dur_min       INTEGER NOT NULL CHECK (dur_min >= 0),
    -- The repeat rule (the spellings of `diurna_core::Rule`); NULL for a one-off.
    recur         TEXT CHECK (recur IS NULL OR recur IN ('daily', 'weekdays', 'weekly')),
    until         TEXT CHECK (until IS NULL OR until GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- NULL for user-created items, the proposal key otherwise. Not unique:
    -- splitting a series copies it.
    source        TEXT CHECK (source IS NULL OR source <> ''),
    -- A running timer: occurrence date and start time in epoch ms.
    running_date  TEXT CHECK (running_date IS NULL OR running_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    running_since INTEGER,
    CHECK ((running_date IS NULL) = (running_since IS NULL))
);
CREATE INDEX items_date ON items(date);
CREATE INDEX items_source ON items(source);
-- At most one item runs at a time.
CREATE UNIQUE INDEX items_one_running ON items((1)) WHERE running_since IS NOT NULL;

CREATE TABLE item_exceptions (
    series_id   TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    date        TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    kind        TEXT NOT NULL CHECK (kind IN ('skip', 'detached')),
    -- Id of the one-off item that replaced this occurrence (no foreign key:
    -- deleting the detached copy must not resurrect the occurrence).
    detached_id TEXT,
    PRIMARY KEY (series_id, date),
    CHECK (
        (kind = 'skip' AND detached_id IS NULL)
        OR (kind = 'detached' AND detached_id IS NOT NULL AND detached_id <> '')
    )
) WITHOUT ROWID;
CREATE INDEX item_exceptions_detached ON item_exceptions(detached_id);
-- For the range query of `Store::occurrences`.
CREATE INDEX item_exceptions_date ON item_exceptions(date);

CREATE TABLE item_actuals (
    item_id   TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    date      TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    start_min INTEGER NOT NULL,
    end_min   INTEGER NOT NULL,
    PRIMARY KEY (item_id, date),
    CHECK (end_min > start_min)
) WITHOUT ROWID;
-- For the range query of `Store::occurrences`.
CREATE INDEX item_actuals_date ON item_actuals(date);

CREATE TABLE item_fields (
    item_id    TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    date       TEXT CHECK (date IS NULL OR date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    plugin     TEXT NOT NULL CHECK (plugin <> ''),
    key        TEXT NOT NULL CHECK (key <> ''),
    phase      TEXT NOT NULL CHECK (phase IN ('plan', 'actual')),
    value_json TEXT NOT NULL CHECK (json_valid(value_json))
);
-- NULL dates never collide in a plain UNIQUE, so fold them to ''.
CREATE UNIQUE INDEX item_fields_unique
    ON item_fields(item_id, COALESCE(date, ''), plugin, key, phase);
CREATE INDEX item_fields_plugin ON item_fields(plugin);

CREATE TABLE item_notes (
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    date    TEXT CHECK (date IS NULL OR date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    body    TEXT NOT NULL
);
CREATE UNIQUE INDEX item_notes_unique ON item_notes(item_id, COALESCE(date, ''));

CREATE TABLE plugin_settings (
    plugin     TEXT NOT NULL CHECK (plugin <> ''),
    key        TEXT NOT NULL CHECK (key <> ''),
    value_json TEXT NOT NULL CHECK (json_valid(value_json)),
    PRIMARY KEY (plugin, key)
) WITHOUT ROWID;

CREATE TABLE dismissed_proposals (
    plugin       TEXT NOT NULL CHECK (plugin <> ''),
    key          TEXT NOT NULL CHECK (key <> ''),
    dismissed_at INTEGER NOT NULL,
    PRIMARY KEY (plugin, key)
) WITHOUT ROWID;

CREATE TABLE todos (
    id           TEXT PRIMARY KEY NOT NULL CHECK (id <> ''),
    text         TEXT NOT NULL,
    done         INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0, 1)),
    block_id     TEXT REFERENCES items(id),
    block_date   TEXT CHECK (block_date IS NULL OR block_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- Creation order. 0 is the "assign me" default: the trigger below replaces
    -- it with the next number, so real positions start at 1.
    position     INTEGER NOT NULL DEFAULT 0,
    -- When the todo is due; NULL for none.
    due          TEXT CHECK (due IS NULL OR due GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- 0 low, 1 normal, 2 high; NULL inherits from the parent (normal at the root).
    priority     INTEGER CHECK (priority IS NULL OR priority IN (0, 1, 2)),
    -- The user's guess in minutes, at most a day.
    estimate_min INTEGER CHECK (estimate_min IS NULL OR estimate_min BETWEEN 1 AND 1440),
    -- Epoch ms when it was completed. NULL when open; a done row may have NULL
    -- too, but an open row never has a value.
    done_at      INTEGER CHECK (done = 1 OR done_at IS NULL),
    -- The todo this one is a part of; deleting the parent deletes its subtree.
    parent_id    TEXT REFERENCES todos(id) ON DELETE CASCADE CHECK (parent_id IS NULL OR parent_id <> id),
    CHECK ((block_id IS NULL) = (block_date IS NULL))
);
CREATE INDEX todos_block ON todos(block_id);
CREATE INDEX todos_parent ON todos(parent_id);
CREATE UNIQUE INDEX todos_position ON todos(position);
CREATE TRIGGER todos_assign_position AFTER INSERT ON todos WHEN NEW.position = 0
BEGIN
    UPDATE todos SET position = (SELECT MAX(position) FROM todos) + 1 WHERE id = NEW.id;
END;
-- Deleting a block leaves the todo behind, unattached. A trigger rather than
-- ON DELETE SET NULL so that block_date is cleared together with block_id.
CREATE TRIGGER todos_unattach_deleted_block AFTER DELETE ON items
BEGIN
    UPDATE todos SET block_id = NULL, block_date = NULL WHERE block_id = OLD.id;
END;

-- Shallow guards for the todo trees. The store checks cycles and the 32-level
-- cap on every write (set_todo_parent, add_task); these triggers are a second
-- line of defence, and they are flat because the SQL parser of older SQLite
-- versions (the sqlite3 shipped with macOS) rejects deeply nested subqueries
-- with 'parser stack overflow', so no tool linked against them could open the
-- database at all. They refuse two todos being each other's parent, the cycle
-- a stray UPDATE is most likely to make. (A todo being its own parent is
-- refused by the CHECK on parent_id.) A longer cycle, or a deeper tree,
-- written around the store is not caught here.
--
-- A parent row that does not exist yet reads as NULL and passes, so undo
-- replay may restore children before their parent (foreign keys are deferred).
CREATE TRIGGER todos_no_mutual_parents_insert BEFORE INSERT ON todos
WHEN NEW.parent_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'todo tree cycle')
    WHERE NEW.id = (SELECT parent_id FROM todos WHERE id = NEW.parent_id);
END;
CREATE TRIGGER todos_no_mutual_parents_update BEFORE UPDATE OF parent_id ON todos
WHEN NEW.parent_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'todo tree cycle')
    WHERE NEW.id = (SELECT parent_id FROM todos WHERE id = NEW.parent_id);
END;

-- Occurrences a todo was refused for ('Not in this block').
CREATE TABLE todo_fill_skips (
    todo_id TEXT NOT NULL REFERENCES todos(id) ON DELETE CASCADE,
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    date    TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    PRIMARY KEY (todo_id, item_id, date)
) WITHOUT ROWID;

-- One row per entry of a collection a plugin owns. `collection` is the full
-- id (`<plugin>/<local>`), `key` the entry's stable key, `fields_json` the
-- JSON list of its fields and `position` its place in the list (ascending).
-- Rows are kept when the owning plugin is uninstalled.
CREATE TABLE collection_entries (
    collection  TEXT NOT NULL CHECK (collection <> ''),
    key         TEXT NOT NULL CHECK (key <> ''),
    plugin      TEXT NOT NULL CHECK (plugin <> ''),
    fields_json TEXT NOT NULL CHECK (json_valid(fields_json)),
    position    INTEGER NOT NULL,
    PRIMARY KEY (collection, key)
) WITHOUT ROWID;
CREATE INDEX collection_entries_order ON collection_entries(collection, position);

-- The application's own preferences (the theme), as text. Unlike the user
-- tables it has no undo triggers: a preference is not a calendar edit.
CREATE TABLE app_settings (
    key   TEXT PRIMARY KEY NOT NULL CHECK (key <> ''),
    value TEXT NOT NULL
) WITHOUT ROWID;

-- Full-text search. One FTS5 table with the trigram tokenizer (case
-- insensitive, matches any substring of 3 or more characters) holds a row per
-- item title, per note (series note: `day` NULL; day note: the date) and per
-- todo. Triggers on the three source tables keep it in step, so no write path
-- can forget it.
CREATE VIRTUAL TABLE search_fts USING fts5(
    text,
    kind UNINDEXED,   -- 'title', 'note' or 'todo'
    ref_id UNINDEXED, -- items.id for titles and notes, todos.id for todos
    day UNINDEXED,    -- the date of a day note, otherwise NULL
    tokenize = 'trigram'
);

-- The search row map and the search triggers, from here to the end marker.
-- `schema.rs` runs this section on its own to bring a database made before D77
-- (no map, triggers that scan the index) to this shape, so keep it to the map
-- table, its index and the search triggers, and keep the two marker lines
-- exactly as they are.
-- search-row-map:begin
-- The row map. FTS5 finds a row quickly only by rowid; `kind`, `ref_id` and
-- `day` are UNINDEXED columns, so looking a row up by them scans the whole
-- index on every edit. `search_fts_rows` is an ordinary table whose rowid is
-- the FTS row's rowid, with a B-tree index on the lookup key, so the UPDATE
-- and DELETE triggers below find their row by an index search and then by
-- rowid. Derived data like `search_fts` itself: only these triggers write it,
-- and it is left out of the undo log (undo replays fire the triggers).
CREATE TABLE search_fts_rows (
    rowid  INTEGER PRIMARY KEY,
    kind   TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    day    TEXT
);
CREATE INDEX search_fts_rows_ref ON search_fts_rows (ref_id, kind, day);

-- Inside a trigger `last_insert_rowid()` is the row the trigger just inserted,
-- here the new FTS row.
CREATE TRIGGER search_items_insert AFTER INSERT ON items
BEGIN
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.title, 'title', NEW.id, NULL);
    INSERT INTO search_fts_rows (rowid, kind, ref_id, day) VALUES (last_insert_rowid(), 'title', NEW.id, NULL);
END;
CREATE TRIGGER search_items_update AFTER UPDATE OF title ON items
BEGIN
    UPDATE search_fts SET text = NEW.title
    WHERE rowid = (SELECT rowid FROM search_fts_rows WHERE ref_id = OLD.id AND kind = 'title' AND day IS NULL);
END;
CREATE TRIGGER search_items_delete AFTER DELETE ON items
BEGIN
    DELETE FROM search_fts
    WHERE rowid IN (SELECT rowid FROM search_fts_rows WHERE ref_id = OLD.id AND kind = 'title' AND day IS NULL);
    DELETE FROM search_fts_rows WHERE ref_id = OLD.id AND kind = 'title' AND day IS NULL;
END;

-- Deleting an item cascades to its notes, which fires this trigger too.
CREATE TRIGGER search_notes_insert AFTER INSERT ON item_notes
BEGIN
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.body, 'note', NEW.item_id, NEW.date);
    INSERT INTO search_fts_rows (rowid, kind, ref_id, day) VALUES (last_insert_rowid(), 'note', NEW.item_id, NEW.date);
END;
CREATE TRIGGER search_notes_update AFTER UPDATE ON item_notes
BEGIN
    DELETE FROM search_fts
    WHERE rowid IN (SELECT rowid FROM search_fts_rows WHERE ref_id = OLD.item_id AND kind = 'note' AND day IS OLD.date);
    DELETE FROM search_fts_rows WHERE ref_id = OLD.item_id AND kind = 'note' AND day IS OLD.date;
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.body, 'note', NEW.item_id, NEW.date);
    INSERT INTO search_fts_rows (rowid, kind, ref_id, day) VALUES (last_insert_rowid(), 'note', NEW.item_id, NEW.date);
END;
CREATE TRIGGER search_notes_delete AFTER DELETE ON item_notes
BEGIN
    DELETE FROM search_fts
    WHERE rowid IN (SELECT rowid FROM search_fts_rows WHERE ref_id = OLD.item_id AND kind = 'note' AND day IS OLD.date);
    DELETE FROM search_fts_rows WHERE ref_id = OLD.item_id AND kind = 'note' AND day IS OLD.date;
END;

CREATE TRIGGER search_todos_insert AFTER INSERT ON todos
BEGIN
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.text, 'todo', NEW.id, NULL);
    INSERT INTO search_fts_rows (rowid, kind, ref_id, day) VALUES (last_insert_rowid(), 'todo', NEW.id, NULL);
END;
CREATE TRIGGER search_todos_update AFTER UPDATE OF text ON todos
BEGIN
    UPDATE search_fts SET text = NEW.text
    WHERE rowid = (SELECT rowid FROM search_fts_rows WHERE ref_id = OLD.id AND kind = 'todo' AND day IS NULL);
END;
CREATE TRIGGER search_todos_delete AFTER DELETE ON todos
BEGIN
    DELETE FROM search_fts
    WHERE rowid IN (SELECT rowid FROM search_fts_rows WHERE ref_id = OLD.id AND kind = 'todo' AND day IS NULL);
    DELETE FROM search_fts_rows WHERE ref_id = OLD.id AND kind = 'todo' AND day IS NULL;
END;
-- search-row-map:end

-- Undo history (see src/undo.rs): the steps, the inverse statements logged
-- under them, and the one row that says which step is being recorded.
CREATE TABLE undo_steps (
    step  INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL
);
CREATE TABLE undo_log (
    seq  INTEGER PRIMARY KEY AUTOINCREMENT,
    step INTEGER NOT NULL REFERENCES undo_steps(step) ON DELETE CASCADE,
    sql  TEXT NOT NULL
);
CREATE INDEX undo_log_step ON undo_log(step);
-- `open_step` is the step being recorded, NULL when none is open.
CREATE TABLE undo_state (
    id        INTEGER PRIMARY KEY CHECK (id = 1),
    open_step INTEGER
);
INSERT INTO undo_state (id, open_step) VALUES (1, NULL);
