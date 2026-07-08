use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use iced::{Point, Size};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::models::{
    EntityId, MapObject, MapObjectColor, MapObjectGps, MapObjectRectangle, MapObjectStyle,
    MapWorld, Person, PersonDate, PersonId, Tags,
};

const APPLICATION_ID: &str = "requiescat";
const CURRENT_SCHEMA_VERSION: u32 = 6;

#[derive(Debug)]
pub enum PersistenceError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    InvalidData(String),
}

impl fmt::Display for PersistenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::Sqlite(error) => write!(formatter, "{error}"),
            Self::InvalidData(message) => formatter.write_str(message),
        }
    }
}

impl From<std::io::Error> for PersistenceError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for PersistenceError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

#[derive(Debug, Clone)]
pub struct CemeteryFile {
    path: PathBuf,
    name: String,
}

impl CemeteryFile {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Debug, Clone)]
pub struct CemeteryLibrary {
    directory: PathBuf,
}

impl CemeteryLibrary {
    pub fn for_current_user() -> Result<Self, PersistenceError> {
        let directory = application_data_directory()?.join("Cemeteries");
        Self::new(directory)
    }

    pub fn new(directory: PathBuf) -> Result<Self, PersistenceError> {
        fs::create_dir_all(&directory)?;
        Ok(Self { directory })
    }

    pub fn cemeteries(&self) -> Result<Vec<CemeteryFile>, PersistenceError> {
        let mut cemeteries = fs::read_dir(&self.directory)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| is_sqlite_file(path))
            .map(|path| CemeteryFile {
                name: cemetery_name(&path),
                path,
            })
            .collect::<Vec<_>>();

        cemeteries.sort_by_key(|cemetery| cemetery.name.to_lowercase());
        Ok(cemeteries)
    }

    pub fn import(&self, source: &Path) -> Result<PathBuf, PersistenceError> {
        SqliteCemeteryRepository::new(source.to_owned()).validate()?;

        let file_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("Imported Cemetery.sqlite");
        let destination = unique_destination(&self.directory, file_name);

        fs::copy(source, &destination)?;
        Ok(destination)
    }

    pub fn create(&self, name: &str) -> Result<PathBuf, PersistenceError> {
        let file_name = cemetery_file_name(name)?;
        let destination = unique_destination(&self.directory, &file_name);
        let repository = SqliteCemeteryRepository::new(destination.clone());
        repository.save(&MapWorld::default())?;
        Ok(destination)
    }

    pub fn export(&self, source: &Path, destination: &Path) -> Result<(), PersistenceError> {
        if source == destination {
            return Ok(());
        }

        fs::copy(source, destination)?;
        Ok(())
    }

    pub fn delete(&self, path: &Path) -> Result<(), PersistenceError> {
        let Some(file_name) = path.file_name() else {
            return Err(PersistenceError::InvalidData(
                "Choose a cemetery from the library.".to_owned(),
            ));
        };

        let library_path = self.directory.join(file_name);
        if library_path != path || !is_sqlite_file(&library_path) {
            return Err(PersistenceError::InvalidData(
                "Choose a cemetery from the library.".to_owned(),
            ));
        }

        fs::remove_file(library_path)?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct SqliteCemeteryRepository {
    path: PathBuf,
}

impl SqliteCemeteryRepository {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn validate(&self) -> Result<(), PersistenceError> {
        let connection = self.read_only_connection()?;
        validate_current_schema(&connection)
    }

    fn read_only_connection(&self) -> Result<Connection, PersistenceError> {
        let connection = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        configure_connection(&connection)?;
        Ok(connection)
    }

    fn writable_connection(&self) -> Result<Connection, PersistenceError> {
        let connection = Connection::open(&self.path)?;
        configure_connection(&connection)?;
        if !table_exists(&connection, "requiescat_metadata")? {
            initialize_schema(&connection)?;
        }
        Ok(connection)
    }

    pub fn load(&self) -> Result<MapWorld, PersistenceError> {
        let connection = Connection::open(&self.path)?;
        configure_connection(&connection)?;
        validate_current_schema(&connection)?;

        Ok(MapWorld::from_records(
            load_objects(&connection)?,
            load_people(&connection)?,
        ))
    }

    pub fn save(&self, world: &MapWorld) -> Result<(), PersistenceError> {
        let mut connection = self.writable_connection()?;
        validate_current_schema(&connection)?;
        let transaction = connection.transaction()?;

        transaction.execute("DELETE FROM persons", [])?;
        transaction.execute("DELETE FROM map_objects", [])?;

        insert_entities(&transaction, world)?;
        insert_people(&transaction, world)?;

        transaction.commit()?;
        Ok(())
    }
}

fn load_objects(connection: &Connection) -> Result<Vec<MapObject>, PersistenceError> {
    let mut statement = connection.prepare(
        "
        SELECT id, x, y, width, height, color, rotation_degrees, gps, tags, style
        FROM map_objects
        ORDER BY z_index, id
        ",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(MapObjectRow {
            entity: MapEntityRow {
                id: row.get(0)?,
                x: row.get(1)?,
                y: row.get(2)?,
                width: row.get(3)?,
                height: row.get(4)?,
                color: row.get(5)?,
                rotation_degrees: row.get(6)?,
            },
            gps: row.get(7)?,
            tags: row.get(8)?,
            style: row.get(9)?,
        })
    })?;

    rows.collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(MapObject::try_from)
        .collect()
}

fn load_people(connection: &Connection) -> Result<Vec<Person>, PersistenceError> {
    let mut statement = connection.prepare(
        "
        SELECT id, first_name, last_name, date_of_birth,
               COALESCE(date_of_decease, ''), registered_entity, tags
        FROM persons
        ORDER BY id
        ",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(PersonRow {
            id: row.get(0)?,
            first_name: row.get(1)?,
            last_name: row.get(2)?,
            date_of_birth: row.get(3)?,
            date_of_decease: row.get(4)?,
            registered_entity: row.get(5)?,
            tags: row.get(6)?,
        })
    })?;

    rows.collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(Person::try_from)
        .collect()
}

fn insert_entities(
    transaction: &rusqlite::Transaction<'_>,
    world: &MapWorld,
) -> Result<(), PersistenceError> {
    for (z_index, object) in world.objects().into_iter().enumerate() {
        insert_map_object_record(transaction, object, z_index as i64)?;
    }

    Ok(())
}

fn insert_map_object_record(
    transaction: &rusqlite::Transaction<'_>,
    object: MapObject,
    z_index: i64,
) -> Result<(), PersistenceError> {
    insert_map_object(
        transaction,
        &MapEntityRow::from_object(&object),
        z_index,
        object
            .has_style()
            .then(|| object.style().as_str().to_owned()),
        object.gps().map(|gps| gps.to_string()),
        object.tags_text(),
    )?;

    Ok(())
}

fn insert_map_object(
    transaction: &rusqlite::Transaction<'_>,
    row: &MapEntityRow,
    z_index: i64,
    style: Option<String>,
    gps: Option<String>,
    tags: String,
) -> Result<(), PersistenceError> {
    transaction.execute(
        "
        INSERT INTO map_objects (
            id, z_index, x, y, width, height, rotation_degrees,
            color, gps, tags, style
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ",
        params![
            row.id,
            z_index,
            row.x,
            row.y,
            row.width,
            row.height,
            row.rotation_degrees,
            row.color,
            gps,
            tags,
            style
        ],
    )?;

    Ok(())
}

fn insert_people(
    transaction: &rusqlite::Transaction<'_>,
    world: &MapWorld,
) -> Result<(), PersistenceError> {
    let mut statement = transaction.prepare(
        "
        INSERT INTO persons (
            id, first_name, last_name, date_of_birth, date_of_decease, registered_entity, tags
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ",
    )?;

    for person in world.people() {
        let row = PersonRow::from(person);
        let date_of_decease =
            (!row.date_of_decease.is_empty()).then_some(row.date_of_decease.as_str());
        statement.execute(params![
            row.id,
            row.first_name,
            row.last_name,
            row.date_of_birth,
            date_of_decease,
            row.registered_entity,
            row.tags
        ])?;
    }

    Ok(())
}

fn configure_connection(connection: &Connection) -> Result<(), PersistenceError> {
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(())
}

fn initialize_schema(connection: &Connection) -> Result<(), PersistenceError> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS requiescat_metadata (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS map_objects (
            id INTEGER PRIMARY KEY,
            z_index INTEGER NOT NULL,
            x REAL NOT NULL,
            y REAL NOT NULL,
            width REAL NOT NULL,
            height REAL NOT NULL,
            rotation_degrees REAL NOT NULL DEFAULT 0,
            color TEXT NOT NULL DEFAULT '#a61f28',
            gps TEXT,
            tags TEXT NOT NULL DEFAULT '',
            style TEXT
        );

        CREATE TABLE IF NOT EXISTS persons (
            id INTEGER PRIMARY KEY,
            first_name TEXT NOT NULL,
            last_name TEXT NOT NULL,
            date_of_birth TEXT NOT NULL,
            date_of_decease TEXT,
            registered_entity INTEGER REFERENCES map_objects(id) ON DELETE SET NULL,
            tags TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS requiescat_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        ",
    )?;
    connection.execute(
        "
        INSERT INTO requiescat_metadata (key, value)
        VALUES ('application', ?1)
        ON CONFLICT(key) DO UPDATE SET value = excluded.value
        ",
        [APPLICATION_ID],
    )?;
    connection.execute(
        "
        INSERT INTO requiescat_metadata (key, value)
        VALUES ('schema_version', ?1)
        ON CONFLICT(key) DO UPDATE SET value = excluded.value
        ",
        [CURRENT_SCHEMA_VERSION.to_string()],
    )?;
    connection.execute(
        "
        INSERT OR IGNORE INTO requiescat_migrations (version)
        VALUES (?1)
        ",
        [CURRENT_SCHEMA_VERSION],
    )?;
    Ok(())
}

fn validate_current_schema(connection: &Connection) -> Result<(), PersistenceError> {
    validate_table_columns(connection, "requiescat_metadata", &["key", "value"])?;
    let version = schema_version(connection)?;
    let application = metadata_value(connection, "application")?;
    if application.as_deref() != Some(APPLICATION_ID) {
        return Err(PersistenceError::InvalidData(
            "This SQLite file is not a Requiescat cemetery.".to_owned(),
        ));
    }

    if version != CURRENT_SCHEMA_VERSION {
        return Err(PersistenceError::InvalidData(format!(
            "Unsupported cemetery schema version: {version}; expected {CURRENT_SCHEMA_VERSION}"
        )));
    }

    validate_table_columns(
        connection,
        "map_objects",
        &[
            "id",
            "z_index",
            "x",
            "y",
            "width",
            "height",
            "rotation_degrees",
            "color",
            "gps",
            "tags",
            "style",
        ],
    )?;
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
    validate_table_columns(
        connection,
        "requiescat_migrations",
        &["version", "applied_at"],
    )?;

    Ok(())
}

fn schema_version(connection: &Connection) -> Result<u32, PersistenceError> {
    let version = metadata_value(connection, "schema_version")?.ok_or_else(|| {
        PersistenceError::InvalidData("The cemetery schema version is missing.".to_owned())
    })?;

    version.parse().map_err(|_| {
        PersistenceError::InvalidData(format!("Invalid cemetery schema version: {version}"))
    })
}

fn table_exists(connection: &Connection, table: &str) -> Result<bool, PersistenceError> {
    let exists = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |row| row.get(0),
    )?;
    Ok(exists)
}

fn metadata_value(connection: &Connection, key: &str) -> Result<Option<String>, PersistenceError> {
    Ok(connection
        .query_row(
            "SELECT value FROM requiescat_metadata WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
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

#[derive(Debug, Clone)]
struct MapEntityRow {
    id: i64,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: String,
    rotation_degrees: f32,
}

#[derive(Debug, Clone)]
struct MapObjectRow {
    entity: MapEntityRow,
    gps: Option<String>,
    tags: String,
    style: Option<String>,
}

#[derive(Debug, Clone)]
struct PersonRow {
    id: i64,
    first_name: String,
    last_name: String,
    date_of_birth: String,
    date_of_decease: String,
    registered_entity: Option<i64>,
    tags: String,
}

impl TryFrom<MapObjectRow> for MapObject {
    type Error = PersistenceError;

    fn try_from(row: MapObjectRow) -> Result<Self, Self::Error> {
        let gps = row
            .gps
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                MapObjectGps::parse(&value).map_err(|_| {
                    PersistenceError::InvalidData(format!(
                        "MapObject {} has invalid GPS coordinates: {}",
                        row.entity.id, value
                    ))
                })
            })
            .transpose()?;
        let style = row
            .style
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                value.parse::<MapObjectStyle>().map_err(|_| {
                    PersistenceError::InvalidData(format!(
                        "MapObject {} has invalid style: {}",
                        row.entity.id, value
                    ))
                })
            })
            .transpose()?;

        Ok(MapObject::from_parts(
            row.entity.id(),
            row.entity.rectangle(),
            row.entity.color(),
            row.entity.rotation_degrees,
            gps,
            Tags::parse(&row.tags),
            style,
        ))
    }
}

impl MapEntityRow {
    fn from_object(object: &MapObject) -> Self {
        Self::new(
            object.id(),
            object.rectangle(),
            object.color(),
            object.rotation_degrees(),
        )
    }

    fn new(
        id: EntityId,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
        rotation_degrees: f32,
    ) -> Self {
        let top_left = rectangle.top_left();
        let size = rectangle.size();

        Self {
            id: id.value(),
            x: top_left.x,
            y: top_left.y,
            width: size.width,
            height: size.height,
            color: color.to_hex(),
            rotation_degrees,
        }
    }

    fn id(&self) -> EntityId {
        EntityId::new(self.id)
    }

    fn rectangle(&self) -> MapObjectRectangle {
        MapObjectRectangle::from_top_left_size(
            Point::new(self.x, self.y),
            Size::new(self.width, self.height),
        )
    }

    fn color(&self) -> MapObjectColor {
        MapObjectColor::from_hex(&self.color).unwrap_or_default()
    }
}

impl From<&Person> for PersonRow {
    fn from(person: &Person) -> Self {
        Self {
            id: person.id().value(),
            first_name: person.first_name().to_owned(),
            last_name: person.last_name().to_owned(),
            date_of_birth: person.date_of_birth().to_owned(),
            date_of_decease: person.date_of_decease_text().to_owned(),
            registered_entity: person.registered_entity().map(EntityId::value),
            tags: person.tags_text(),
        }
    }
}

impl TryFrom<PersonRow> for Person {
    type Error = PersistenceError;

    fn try_from(row: PersonRow) -> Result<Self, Self::Error> {
        let date_of_birth = PersonDate::parse(&row.date_of_birth).map_err(|_| {
            PersistenceError::InvalidData(format!(
                "Person {} has an invalid birth date: {}",
                row.id, row.date_of_birth
            ))
        })?;
        let date_of_decease = if row.date_of_decease.trim().is_empty() {
            None
        } else {
            Some(PersonDate::parse(&row.date_of_decease).map_err(|_| {
                PersistenceError::InvalidData(format!(
                    "Person {} has an invalid decease date: {}",
                    row.id, row.date_of_decease
                ))
            })?)
        };

        Ok(Person::from_parts(
            PersonId::new(row.id),
            row.first_name,
            row.last_name,
            date_of_birth,
            date_of_decease,
            row.registered_entity.map(EntityId::new),
            Tags::parse(&row.tags),
        ))
    }
}

pub(crate) fn application_data_directory() -> Result<PathBuf, PersistenceError> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or_else(|| {
            PersistenceError::InvalidData("The HOME directory is unavailable".to_owned())
        })?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Requiescat"))
    }

    #[cfg(target_os = "windows")]
    {
        let app_data = std::env::var_os("APPDATA").ok_or_else(|| {
            PersistenceError::InvalidData("The APPDATA directory is unavailable".to_owned())
        })?;
        Ok(PathBuf::from(app_data).join("Requiescat"))
    }

    #[cfg(target_os = "linux")]
    {
        linux_application_data_directory(
            std::env::var_os("XDG_DATA_HOME"),
            std::env::var_os("HOME"),
        )
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err(PersistenceError::InvalidData(
            "This operating system is not supported.".to_owned(),
        ))
    }
}

#[cfg(any(target_os = "linux", test))]
fn linux_application_data_directory(
    data_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Result<PathBuf, PersistenceError> {
    if let Some(data_home) = data_home.filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(data_home).join("requiescat"));
    }

    let home = home.filter(|path| !path.is_empty()).ok_or_else(|| {
        PersistenceError::InvalidData(
            "Neither XDG_DATA_HOME nor HOME is available on Linux.".to_owned(),
        )
    })?;

    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("requiescat"))
}

fn is_sqlite_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "sqlite" | "sqlite3" | "db"
                )
            })
}

fn cemetery_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Unnamed Cemetery")
        .to_owned()
}

fn cemetery_file_name(name: &str) -> Result<String, PersistenceError> {
    let name = name.trim();

    if name.is_empty() {
        return Err(PersistenceError::InvalidData(
            "Enter a cemetery name.".to_owned(),
        ));
    }

    if matches!(name, "." | "..")
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(PersistenceError::InvalidData(
            "The cemetery name contains invalid characters.".to_owned(),
        ));
    }

    let path = Path::new(name);
    let stem = match path.extension().and_then(|extension| extension.to_str()) {
        Some(extension)
            if matches!(
                extension.to_ascii_lowercase().as_str(),
                "sqlite" | "sqlite3" | "db"
            ) =>
        {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(name)
        }
        _ => name,
    };

    Ok(format!("{stem}.sqlite"))
}

fn unique_destination(directory: &Path, file_name: &str) -> PathBuf {
    let source = Path::new(file_name);
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Imported Cemetery");
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("sqlite");

    let mut destination = directory.join(format!("{stem}.{extension}"));
    let mut suffix = 2;

    while destination.exists() {
        destination = directory.join(format!("{stem} {suffix}.{extension}"));
        suffix += 1;
    }

    destination
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_destination_adds_a_suffix_when_file_exists() {
        let directory = std::env::temp_dir().join(format!(
            "requiescat-persistence-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let existing = directory.join("Central.sqlite");
        fs::write(&existing, []).unwrap();

        let destination = unique_destination(&directory, "Central.sqlite");

        assert_eq!(destination, directory.join("Central 2.sqlite"));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn library_creates_an_empty_cemetery_with_a_unique_name() {
        let directory =
            std::env::temp_dir().join(format!("requiescat-library-test-{}", std::process::id()));
        let library = CemeteryLibrary::new(directory.clone()).unwrap();

        let first = library.create("Central").unwrap();
        let second = library.create("Central").unwrap();

        assert_eq!(first, directory.join("Central.sqlite"));
        assert_eq!(second, directory.join("Central 2.sqlite"));
        assert!(SqliteCemeteryRepository::new(first.clone()).load().is_ok());
        assert!(SqliteCemeteryRepository::new(second).load().is_ok());

        let connection = Connection::open(first).unwrap();
        assert_eq!(
            metadata_value(&connection, "application")
                .unwrap()
                .as_deref(),
            Some(APPLICATION_ID)
        );
        assert_eq!(schema_version(&connection).unwrap(), CURRENT_SCHEMA_VERSION);
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM requiescat_migrations WHERE version = ?1",
                    [CURRENT_SCHEMA_VERSION],
                    |row| row.get::<_, usize>(0),
                )
                .unwrap(),
            1
        );
        drop(connection);

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn library_deletes_a_cemetery_file() {
        let directory = std::env::temp_dir().join(format!(
            "requiescat-library-delete-test-{}",
            std::process::id()
        ));
        let library = CemeteryLibrary::new(directory.clone()).unwrap();
        let cemetery = library.create("Central").unwrap();

        library.delete(&cemetery).unwrap();

        assert!(!cemetery.exists());
        assert!(library.cemeteries().unwrap().is_empty());

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn import_rejects_unrelated_sqlite_without_modifying_it() {
        let root = std::env::temp_dir().join(format!(
            "requiescat-import-validation-test-{}",
            std::process::id()
        ));
        let library = CemeteryLibrary::new(root.join("library")).unwrap();
        let source = root.join("unrelated.sqlite");
        let connection = Connection::open(&source).unwrap();
        connection
            .execute("CREATE TABLE notes (body TEXT NOT NULL)", [])
            .unwrap();
        drop(connection);

        assert!(library.import(&source).is_err());

        let connection = Connection::open(&source).unwrap();
        assert!(!table_exists(&connection, "graves").unwrap());
        assert!(!table_exists(&connection, "persons").unwrap());
        assert!(!table_exists(&connection, "requiescat_metadata").unwrap());
        drop(connection);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn database_without_version_metadata_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "requiescat-legacy-validation-test-{}.sqlite",
            std::process::id()
        ));
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "
                CREATE TABLE graves (
                    id INTEGER PRIMARY KEY,
                    x REAL NOT NULL,
                    y REAL NOT NULL,
                    width REAL NOT NULL,
                    height REAL NOT NULL
                );
                CREATE TABLE persons (
                    id INTEGER PRIMARY KEY,
                    first_name TEXT NOT NULL,
                    last_name TEXT NOT NULL,
                    date_of_birth TEXT NOT NULL,
                    date_of_decease TEXT,
                    registered_entity INTEGER REFERENCES graves(id) ON DELETE SET NULL
                );
                ",
            )
            .unwrap();
        drop(connection);

        assert!(SqliteCemeteryRepository::new(path.clone()).load().is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn database_missing_current_registration_columns_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "requiescat-missing-grave-columns-test-{}.sqlite",
            std::process::id()
        ));
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "
                CREATE TABLE requiescat_metadata (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                INSERT INTO requiescat_metadata (key, value)
                VALUES ('application', 'requiescat'), ('schema_version', '1');

                CREATE TABLE graves (
                    id INTEGER PRIMARY KEY,
                    x REAL NOT NULL,
                    y REAL NOT NULL,
                    width REAL NOT NULL,
                    height REAL NOT NULL
                );
                CREATE TABLE persons (
                    id INTEGER PRIMARY KEY,
                    first_name TEXT NOT NULL,
                    last_name TEXT NOT NULL,
                    date_of_birth TEXT NOT NULL,
                    date_of_decease TEXT,
                    registered_entity INTEGER REFERENCES graves(id) ON DELETE SET NULL
                );
                CREATE TABLE requiescat_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO requiescat_migrations (version) VALUES (1);
                ",
            )
            .unwrap();
        drop(connection);

        assert!(SqliteCemeteryRepository::new(path.clone()).load().is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_persisted_map_object_gps_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "requiescat-invalid-gps-test-{}.sqlite",
            std::process::id()
        ));
        let connection = Connection::open(&path).unwrap();
        initialize_schema(&connection).unwrap();
        connection
            .execute_batch(
                "
                INSERT INTO map_objects (
                    id, z_index, x, y, width, height, rotation_degrees,
                    color, gps, tags, style
                ) VALUES (
                    1, 0, 0.0, 0.0, 10.0, 20.0, 0.0,
                    '#a61f28', '91° 0′ 0″ N, 0° 0′ 0″ W', '', NULL
                );
                ",
            )
            .unwrap();
        drop(connection);

        assert!(SqliteCemeteryRepository::new(path.clone()).load().is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn cemetery_file_name_validates_and_normalizes_names() {
        assert_eq!(
            cemetery_file_name("  Central Cemetery  ").unwrap(),
            "Central Cemetery.sqlite"
        );
        assert_eq!(
            cemetery_file_name("Central.sqlite").unwrap(),
            "Central.sqlite"
        );
        assert!(cemetery_file_name(" ").is_err());
        assert!(cemetery_file_name("../Central").is_err());
    }

    #[test]
    fn linux_data_directory_prefers_xdg_data_home() {
        let directory = linux_application_data_directory(
            Some("/home/dan/.data".into()),
            Some("/home/dan".into()),
        )
        .unwrap();

        assert_eq!(directory, PathBuf::from("/home/dan/.data/requiescat"));
    }

    #[test]
    fn linux_data_directory_falls_back_to_local_share() {
        let directory = linux_application_data_directory(None, Some("/home/dan".into())).unwrap();

        assert_eq!(
            directory,
            PathBuf::from("/home/dan/.local/share/requiescat")
        );
    }

    #[test]
    fn linux_data_directory_requires_an_xdg_or_home_directory() {
        assert!(linux_application_data_directory(None, None).is_err());
    }

    #[test]
    fn sqlite_repository_round_trips_cemetery_data() {
        let path = std::env::temp_dir().join(format!(
            "requiescat-round-trip-{}.sqlite",
            std::process::id()
        ));
        let mut cemetery = MapWorld::default();
        let registration_color = MapObjectColor::from_rgb8(50, 123, 171);
        let registered_entity = cemetery.spawn_registration_object(
            MapObjectRectangle::from_top_left_size(Point::new(12.0, 24.0), Size::new(40.0, 80.0)),
            registration_color,
        );
        let map_object_gps = MapObjectGps::parse("51° 30′ 26.64″ N, 0° 7′ 40.08″ W").unwrap();
        cemetery.update_registration_object(registered_entity, |grave| {
            grave.with_gps(Some(map_object_gps))
        });
        cemetery.update_registration_object(registered_entity, |grave| {
            grave.with_tags(Tags::parse("family plot, row three"))
        });
        cemetery.rotate_entity(registered_entity, 45.0);
        let styled_entity = cemetery.spawn_styled_object(
            MapObjectRectangle::from_top_left_size(Point::new(2.0, 4.0), Size::new(200.0, 20.0)),
            MapObjectColor::from_rgb8(71, 141, 86),
            MapObjectStyle::Road,
        );
        cemetery.rotate_entity(styled_entity, 90.0);
        cemetery.create_person_with_details(
            "Ada".to_owned(),
            "Lovelace".to_owned(),
            PersonDate::parse("10-12-1815").unwrap(),
            Some(PersonDate::parse("27-11-1852").unwrap()),
            Some(registered_entity),
            Tags::parse("mathematician, first programmer"),
        );

        let repository = SqliteCemeteryRepository::new(path.clone());
        repository.save(&cemetery).unwrap();
        let mut loaded = repository.load().unwrap();

        assert_eq!(loaded.registration_objects().len(), 1);
        assert_eq!(
            loaded
                .registration_object(registered_entity)
                .map(|grave| grave.color()),
            Some(registration_color)
        );
        assert_eq!(
            loaded
                .registration_object(registered_entity)
                .map(|grave| grave.gps()),
            Some(Some(map_object_gps))
        );
        assert_eq!(
            loaded
                .registration_object(registered_entity)
                .map(|grave| grave.rotation_degrees()),
            Some(45.0)
        );
        assert_eq!(
            loaded
                .registration_object(registered_entity)
                .map(|grave| grave.tags_text()),
            Some("family plot, row three".to_owned())
        );
        assert_eq!(loaded.search_people("").len(), 1);
        assert_eq!(
            loaded.search_people("Ada")[0].registered_entity(),
            Some(registered_entity)
        );
        assert_eq!(loaded.search_people("first programmer").len(), 1);
        assert_eq!(loaded.styled_objects().len(), 1);
        assert_eq!(loaded.styled_objects()[0].style(), MapObjectStyle::Road);
        assert_eq!(loaded.styled_objects()[0].rotation_degrees(), 90.0);
        assert_eq!(
            loaded.spawn_registration_object(
                MapObjectRectangle::from_top_left_size(
                    Point::new(100.0, 100.0),
                    Size::new(20.0, 40.0),
                ),
                MapObjectColor::default(),
            ),
            EntityId::new(3)
        );
        assert_eq!(
            loaded.create_person_with_details(
                "Grace".to_owned(),
                "Hopper".to_owned(),
                PersonDate::parse("09-12-1906").unwrap(),
                None,
                None,
                Tags::default(),
            ),
            PersonId::new(2)
        );

        fs::remove_file(path).unwrap();
    }
}
