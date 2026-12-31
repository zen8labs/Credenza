//! The tables, and how a database gets them.

use rusqlite::{Connection, TransactionBehavior};

use crate::OpenError;

/// What takes a database from each version of the schema to the next, the first from
/// nothing. Never changed once released: a database has been through them.
const STEPS: &[&str] = &[
    // Settings that are a single value.
    "CREATE TABLE setting (
        name TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT, WITHOUT ROWID;",
    // The items something is kept for, and the user's favorites among them.
    "CREATE TABLE item (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        path TEXT NOT NULL,
        title TEXT NOT NULL
    ) STRICT;
    CREATE TABLE favorite (
        item INTEGER PRIMARY KEY REFERENCES item,
        position INTEGER NOT NULL
    ) STRICT;",
    // What online services answered. `fetched` is in seconds since the Unix epoch.
    "CREATE TABLE answer (
        key TEXT PRIMARY KEY,
        fetched INTEGER NOT NULL,
        text TEXT NOT NULL
    ) STRICT;",
    // How players are set up for a type, a collection or an item.
    "CREATE TABLE player_setting (
        scope TEXT NOT NULL,
        name TEXT NOT NULL,
        value TEXT NOT NULL,
        PRIMARY KEY (scope, name)
    ) STRICT, WITHOUT ROWID;",
    // What the user entered about items. No value means that there is nothing.
    "CREATE TABLE item_edit (
        item INTEGER NOT NULL REFERENCES item,
        field TEXT NOT NULL,
        value TEXT,
        PRIMARY KEY (item, field)
    ) STRICT, WITHOUT ROWID;",
    // The same about collections, by the names their items give them.
    "CREATE TABLE collection_edit (
        collection TEXT NOT NULL,
        field TEXT NOT NULL,
        value TEXT,
        PRIMARY KEY (collection, field)
    ) STRICT, WITHOUT ROWID;",
    // Which entry of an online service an item or a collection is. Without one, it is none
    // that the service has.
    "CREATE TABLE chosen_match (
        scope TEXT NOT NULL,
        service TEXT NOT NULL,
        entry TEXT,
        title TEXT NOT NULL,
        PRIMARY KEY (scope, service)
    ) STRICT, WITHOUT ROWID;",
    // The items the user does not want to see.
    "CREATE TABLE hidden (
        item INTEGER PRIMARY KEY REFERENCES item
    ) STRICT;",
    // Where the buttons of a gamepad are, by its model, as the user said.
    "CREATE TABLE gamepad_mapping (
        model TEXT PRIMARY KEY,
        mapping TEXT NOT NULL
    ) STRICT, WITHOUT ROWID;",
    // What was played, in seconds since the Unix epoch. `ended` is missing while it is
    // being played, and where nobody saw the end. `ticket` is not used any more.
    "CREATE TABLE session (
        id INTEGER PRIMARY KEY,
        item INTEGER NOT NULL REFERENCES item,
        started INTEGER NOT NULL,
        ended INTEGER,
        ticket TEXT UNIQUE
    ) STRICT;",
    // How far comics were read, and when that was, in seconds since the Unix epoch.
    "CREATE TABLE reading (
        item INTEGER PRIMARY KEY REFERENCES item,
        page INTEGER NOT NULL,
        pages INTEGER NOT NULL,
        finished INTEGER NOT NULL,
        time INTEGER NOT NULL
    ) STRICT;",
    // How far videos were watched, in seconds, and when that was, in seconds since the Unix
    // epoch.
    "CREATE TABLE watching (
        item INTEGER PRIMARY KEY REFERENCES item,
        position INTEGER NOT NULL,
        length INTEGER NOT NULL,
        finished INTEGER NOT NULL,
        time INTEGER NOT NULL
    ) STRICT;",
    // What the user has instead of values of a theme, for each type it is used for.
    "CREATE TABLE theme_field (
        kind TEXT NOT NULL,
        theme TEXT NOT NULL,
        name TEXT NOT NULL,
        value TEXT NOT NULL,
        PRIMARY KEY (kind, theme, name)
    ) STRICT, WITHOUT ROWID;",
    // The emulators the user added. The last three are scripts.
    "CREATE TABLE emulator (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        program TEXT NOT NULL,
        arguments TEXT NOT NULL,
        before TEXT,
        started TEXT,
        ended TEXT
    ) STRICT, WITHOUT ROWID;",
    // Of those that Hub installed itself.
    "ALTER TABLE emulator ADD COLUMN version TEXT;",
    // What music was played on is what everything is played on.
    "INSERT OR IGNORE INTO setting (name, value)
        SELECT 'output', json_object('name', value) FROM player_setting
            WHERE name = 'output' AND scope = '{\"kind\":\"music\"}';
    DELETE FROM player_setting WHERE name = 'output';",
    // The collections among the favorites, by the names their items give them. Positions are
    // among those of items.
    "CREATE TABLE favorite_collection (
        collection TEXT PRIMARY KEY,
        position INTEGER NOT NULL
    ) STRICT, WITHOUT ROWID;",
    // How often music was heard, and when that was last, in seconds since the Unix epoch.
    "CREATE TABLE listening (
        item INTEGER PRIMARY KEY REFERENCES item,
        count INTEGER NOT NULL,
        time INTEGER NOT NULL
    ) STRICT;",
    // The playlists that were made in Hub.
    "CREATE TABLE playlist (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE
    ) STRICT;
    CREATE TABLE playlist_item (
        playlist INTEGER NOT NULL REFERENCES playlist,
        position INTEGER NOT NULL,
        item INTEGER NOT NULL REFERENCES item,
        PRIMARY KEY (playlist, position)
    ) STRICT, WITHOUT ROWID;",
    // The collections of the user, which the playlists are now. One has a query, or members:
    // items, and collections by the names their items give them. The saved views are to become
    // some too, which the setting for them is the sign of, and there it is seen to that the
    // playlists stay where they were.
    "CREATE TABLE collection (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        query TEXT
    ) STRICT;
    CREATE TABLE collection_member (
        collection INTEGER NOT NULL REFERENCES collection,
        position INTEGER NOT NULL,
        item INTEGER REFERENCES item,
        member TEXT,
        PRIMARY KEY (collection, position),
        CHECK ((item IS NULL) <> (member IS NULL))
    ) STRICT, WITHOUT ROWID;
    INSERT INTO collection (id, name) SELECT id, name FROM playlist;
    INSERT INTO collection_member (collection, position, item)
        SELECT playlist, position, item FROM playlist_item;
    DROP TABLE playlist_item;
    DROP TABLE playlist;
    INSERT OR IGNORE INTO setting (name, value)
        SELECT 'views', '[]' WHERE EXISTS (SELECT * FROM collection);",
    // How far the user is with each item, whatever its type, and when that was, in seconds
    // since the Unix epoch. `place` is the second of a video, the page of a comic, or how often
    // a game was played or a track heard, which have no `length`. Games were only known by
    // their sessions.
    "CREATE TABLE progress (
        item INTEGER PRIMARY KEY REFERENCES item,
        place INTEGER NOT NULL,
        length INTEGER,
        finished INTEGER NOT NULL,
        time INTEGER NOT NULL
    ) STRICT;
    INSERT INTO progress SELECT item, count(*), NULL, 0, max(started)
        FROM session JOIN item ON item = item.id WHERE kind = 'game' GROUP BY item;
    INSERT OR REPLACE INTO progress SELECT item, count, NULL, 0, time FROM listening;
    INSERT OR REPLACE INTO progress SELECT item, page, pages, finished, time FROM reading;
    INSERT OR REPLACE INTO progress SELECT item, position, length, finished, time FROM watching;
    DROP TABLE listening;
    DROP TABLE reading;
    DROP TABLE watching;",
    // PCSX2 is started without its main window, unless the user changed how.
    r#"UPDATE emulator SET arguments = '-nogui -fullscreen -- "{game}"'
        WHERE id = 'pcsx2' AND arguments = '-batch -fullscreen -- "{game}"'"#,
    // Hub has DuckStation no more, and nothing else kept 3D from wobbling. PlayStation is for
    // RetroArch again. The emulator itself stays until the user removes it.
    "DELETE FROM player_setting
        WHERE name = 'steady' OR (name = 'emulator' AND value = 'duckstation');",
    // What was read in a photo that had this time of change, in seconds since the Unix epoch,
    // and this size: when it was taken, as the digits of that, if it says so.
    "CREATE TABLE photo (
        path TEXT PRIMARY KEY,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        taken INTEGER
    ) STRICT, WITHOUT ROWID;",
];

/// The version of the schema this Hub has.
pub(crate) const LATEST: u32 = STEPS.len() as u32;

/// The version of the schema a database has: 0 if there is nothing in it yet.
pub(crate) fn version(connection: &Connection) -> rusqlite::Result<u32> {
    connection.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Brings the schema up to date. A database from a newer Hub is refused.
pub(crate) fn update(connection: &mut Connection) -> Result<(), OpenError> {
    run(connection, STEPS)
}

#[cfg(test)]
pub(crate) fn update_to(connection: &mut Connection, version: usize) {
    run(connection, &STEPS[..version]).unwrap();
}

fn run(connection: &mut Connection, steps: &[&str]) -> Result<(), OpenError> {
    let version = version(connection)?;
    if version as usize > steps.len() {
        return Err(OpenError::Newer);
    }
    for (next, step) in (1u32..).zip(steps).skip(version as usize) {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(step)?;
        transaction.pragma_update(None, "user_version", next)?;
        transaction.commit()?;
        tracing::info!(version = next, "database schema updated");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_missing_steps_are_taken() {
        let mut connection = Connection::open_in_memory().unwrap();
        // Creating a table twice would be an error.
        let steps = ["CREATE TABLE a (x)", "CREATE TABLE b (x)"];
        run(&mut connection, &steps[..1]).unwrap();
        connection.execute("INSERT INTO a VALUES (1)", []).unwrap();
        run(&mut connection, &steps).unwrap();
        run(&mut connection, &steps).unwrap();
        assert_eq!(version(&connection).unwrap(), 2);
        let kept: i64 = connection
            .query_row("SELECT x FROM a", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, 1);
    }

    #[test]
    fn a_step_that_fails_leaves_nothing_behind() {
        let mut connection = Connection::open_in_memory().unwrap();
        let steps = ["CREATE TABLE a (x)", "CREATE TABLE b (x); nonsense"];
        assert!(run(&mut connection, &steps).is_err());
        assert_eq!(version(&connection).unwrap(), 1);
        run(
            &mut connection,
            &["CREATE TABLE a (x)", "CREATE TABLE b (x)"],
        )
        .unwrap();
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let mut connection = Connection::open_in_memory().unwrap();
        run(
            &mut connection,
            &["CREATE TABLE a (x)", "CREATE TABLE b (x)"],
        )
        .unwrap();
        let refused = run(&mut connection, &["CREATE TABLE a (x)"]);
        assert!(matches!(refused, Err(OpenError::Newer)));
        assert_eq!(version(&connection).unwrap(), 2);
    }
}
