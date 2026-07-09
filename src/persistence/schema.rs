use rusqlite::{Connection, OptionalExtension};

use super::{APPLICATION_ID, CURRENT_SCHEMA_VERSION, PersistenceError};

pub(super) fn configure_connection(connection: &Connection) -> Result<(), PersistenceError> {
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(())
}

pub(super) fn initialize_schema(connection: &Connection) -> Result<(), PersistenceError> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS requiescat_metadata (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS entities (
            id INTEGER PRIMARY KEY,
            z_index INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS geometry_components (
            entity_id INTEGER PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
            x REAL NOT NULL,
            y REAL NOT NULL,
            width REAL NOT NULL,
            height REAL NOT NULL,
            rotation_degrees REAL NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS appearance_components (
            entity_id INTEGER PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
            color TEXT NOT NULL DEFAULT '#a61f28'
        );

        CREATE TABLE IF NOT EXISTS registration_components (
            entity_id INTEGER PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
            gps TEXT,
            tags TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS style_components (
            entity_id INTEGER PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
            style TEXT
        );

        CREATE TABLE IF NOT EXISTS persons (
            id INTEGER PRIMARY KEY,
            first_name TEXT NOT NULL,
            last_name TEXT NOT NULL,
            date_of_birth TEXT NOT NULL,
            date_of_decease TEXT,
            registered_entity INTEGER REFERENCES entities(id) ON DELETE SET NULL,
            tags TEXT NOT NULL DEFAULT ''
        );
        ",
    )?;
    upsert_metadata(connection, "application", APPLICATION_ID)?;
    upsert_metadata(
        connection,
        "schema_version",
        &CURRENT_SCHEMA_VERSION.to_string(),
    )?;
    Ok(())
}

pub(super) fn validate_current_schema(connection: &Connection) -> Result<(), PersistenceError> {
    validate_table_columns(connection, "requiescat_metadata", &["key", "value"])?;

    let application = metadata_value(connection, "application")?;
    if application.as_deref() != Some(APPLICATION_ID) {
        return Err(PersistenceError::InvalidData(
            "This SQLite file is not a Requiescat cemetery.".to_owned(),
        ));
    }

    let version = schema_version(connection)?;
    if version != CURRENT_SCHEMA_VERSION {
        return Err(PersistenceError::InvalidData(format!(
            "Unsupported cemetery schema version: {version}; expected {CURRENT_SCHEMA_VERSION}"
        )));
    }

    validate_table_columns(connection, "entities", &["id", "z_index"])?;
    validate_table_columns(
        connection,
        "geometry_components",
        &["entity_id", "x", "y", "width", "height", "rotation_degrees"],
    )?;
    validate_table_columns(connection, "appearance_components", &["entity_id", "color"])?;
    validate_table_columns(
        connection,
        "registration_components",
        &["entity_id", "gps", "tags"],
    )?;
    validate_table_columns(connection, "style_components", &["entity_id", "style"])?;
    validate_table_columns(
        connection,
        "persons",
        &[
            "id",
            "first_name",
            "last_name",
            "date_of_birth",
            "date_of_decease",
            "registered_entity",
            "tags",
        ],
    )?;
    Ok(())
}

pub(super) fn schema_version(connection: &Connection) -> Result<u32, PersistenceError> {
    let version = metadata_value(connection, "schema_version")?.ok_or_else(|| {
        PersistenceError::InvalidData("The cemetery schema version is missing.".to_owned())
    })?;

    version.parse().map_err(|_| {
        PersistenceError::InvalidData(format!("Invalid cemetery schema version: {version}"))
    })
}

pub(super) fn table_exists(connection: &Connection, table: &str) -> Result<bool, PersistenceError> {
    let exists = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |row| row.get(0),
    )?;
    Ok(exists)
}

pub(super) fn metadata_value(
    connection: &Connection,
    key: &str,
) -> Result<Option<String>, PersistenceError> {
    Ok(connection
        .query_row(
            "SELECT value FROM requiescat_metadata WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

fn upsert_metadata(
    connection: &Connection,
    key: &str,
    value: &str,
) -> Result<(), PersistenceError> {
    connection.execute(
        "
        INSERT INTO requiescat_metadata (key, value)
        VALUES (?1, ?2)
        ON CONFLICT(key) DO UPDATE SET value = excluded.value
        ",
        [key, value],
    )?;
    Ok(())
}

fn validate_table_columns(
    connection: &Connection,
    table: &str,
    required_columns: &[&str],
) -> Result<(), PersistenceError> {
    if !table_exists(connection, table)? {
        return Err(PersistenceError::InvalidData(format!(
            "The cemetery database is missing the {table} table."
        )));
    }

    let columns = table_columns(connection, table)?;

    if let Some(missing) = required_columns
        .iter()
        .find(|required| !columns.iter().any(|column| column.as_str() == **required))
    {
        return Err(PersistenceError::InvalidData(format!(
            "The cemetery database is missing the {table}.{missing} column."
        )));
    }

    Ok(())
}

fn table_columns(connection: &Connection, table: &str) -> Result<Vec<String>, PersistenceError> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    Ok(statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?)
}
