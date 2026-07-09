use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use iced::{Point, Size};
use rusqlite::{Connection, OpenFlags, params};

mod schema;

use crate::models::map_world::systems::{MapSnapshotSystem, PersonSystem};
use crate::models::{
    EntityId, EntitySnapshot, MapObjectColor, MapObjectGps, MapObjectRectangle, MapObjectStyle,
    MapWorld, Person, PersonDate, PersonId, Tags,
};
use schema::{configure_connection, initialize_schema, table_exists, validate_current_schema};

const APPLICATION_ID: &str = "requiescat";
const CURRENT_SCHEMA_VERSION: u32 = 1;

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

        Ok(MapWorld::from_snapshots(
            load_entity_snapshots(&connection)?,
            load_people(&connection)?,
        ))
    }

    pub fn save(&self, world: &MapWorld) -> Result<(), PersistenceError> {
        let mut connection = self.writable_connection()?;
        validate_current_schema(&connection)?;
        let transaction = connection.transaction()?;

        transaction.execute("DELETE FROM persons", [])?;
        transaction.execute("DELETE FROM style_components", [])?;
        transaction.execute("DELETE FROM registration_components", [])?;
        transaction.execute("DELETE FROM appearance_components", [])?;
        transaction.execute("DELETE FROM geometry_components", [])?;
        transaction.execute("DELETE FROM entities", [])?;

        insert_entity_snapshots(&transaction, world)?;
        insert_people(&transaction, world)?;

        transaction.commit()?;
        Ok(())
    }
}

fn load_entity_snapshots(connection: &Connection) -> Result<Vec<EntitySnapshot>, PersistenceError> {
    let mut statement = connection.prepare(
        "
        SELECT e.id, g.x, g.y, g.width, g.height, a.color, g.rotation_degrees,
               r.gps, COALESCE(r.tags, ''), s.style
        FROM entities e
        JOIN geometry_components g ON g.entity_id = e.id
        JOIN appearance_components a ON a.entity_id = e.id
        LEFT JOIN registration_components r ON r.entity_id = e.id
        LEFT JOIN style_components s ON s.entity_id = e.id
        WHERE r.entity_id IS NOT NULL OR s.entity_id IS NOT NULL
        ORDER BY e.z_index, e.id
        ",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(PersistedEntityComponents {
            entity: PersistedEntityGeometry {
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
        .map(EntitySnapshot::try_from)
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

fn insert_entity_snapshots(
    transaction: &rusqlite::Transaction<'_>,
    world: &MapWorld,
) -> Result<(), PersistenceError> {
    for (z_index, object) in MapSnapshotSystem::objects(world).into_iter().enumerate() {
        insert_entity_snapshot_components(transaction, object, z_index as i64)?;
    }

    Ok(())
}

fn insert_entity_snapshot_components(
    transaction: &rusqlite::Transaction<'_>,
    object: EntitySnapshot,
    z_index: i64,
) -> Result<(), PersistenceError> {
    let row = PersistedEntityGeometry::from_snapshot(&object);
    insert_entity_record(transaction, &row, z_index)?;
    insert_geometry_component(transaction, &row)?;
    insert_appearance_component(transaction, &row)?;

    if let Some(style) = object.style {
        insert_style_component(transaction, row.id, style)?;
    } else {
        insert_registration_component(
            transaction,
            row.id,
            object.gps.map(|gps| gps.to_string()),
            object.tags.as_text(),
        )?;
    }

    Ok(())
}

fn insert_entity_record(
    transaction: &rusqlite::Transaction<'_>,
    row: &PersistedEntityGeometry,
    z_index: i64,
) -> Result<(), PersistenceError> {
    transaction.execute(
        "
        INSERT INTO entities (id, z_index)
        VALUES (?1, ?2)
        ",
        params![row.id, z_index],
    )?;

    Ok(())
}

fn insert_geometry_component(
    transaction: &rusqlite::Transaction<'_>,
    row: &PersistedEntityGeometry,
) -> Result<(), PersistenceError> {
    transaction.execute(
        "
        INSERT INTO geometry_components (
            entity_id, x, y, width, height, rotation_degrees
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        ",
        params![
            row.id,
            row.x,
            row.y,
            row.width,
            row.height,
            row.rotation_degrees
        ],
    )?;

    Ok(())
}

fn insert_appearance_component(
    transaction: &rusqlite::Transaction<'_>,
    row: &PersistedEntityGeometry,
) -> Result<(), PersistenceError> {
    transaction.execute(
        "
        INSERT INTO appearance_components (entity_id, color)
        VALUES (?1, ?2)
        ",
        params![row.id, row.color],
    )?;

    Ok(())
}

fn insert_registration_component(
    transaction: &rusqlite::Transaction<'_>,
    entity_id: i64,
    gps: Option<String>,
    tags: String,
) -> Result<(), PersistenceError> {
    transaction.execute(
        "
        INSERT INTO registration_components (entity_id, gps, tags)
        VALUES (?1, ?2, ?3)
        ",
        params![entity_id, gps, tags],
    )?;

    Ok(())
}

fn insert_style_component(
    transaction: &rusqlite::Transaction<'_>,
    entity_id: i64,
    style: MapObjectStyle,
) -> Result<(), PersistenceError> {
    transaction.execute(
        "
        INSERT INTO style_components (entity_id, style)
        VALUES (?1, ?2)
        ",
        params![entity_id, style.as_str()],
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

    for person in PersonSystem::all(world) {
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

#[derive(Debug, Clone)]
struct PersistedEntityGeometry {
    id: i64,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: String,
    rotation_degrees: f32,
}

#[derive(Debug, Clone)]
struct PersistedEntityComponents {
    entity: PersistedEntityGeometry,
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

impl TryFrom<PersistedEntityComponents> for EntitySnapshot {
    type Error = PersistenceError;

    fn try_from(row: PersistedEntityComponents) -> Result<Self, Self::Error> {
        let gps = row
            .gps
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                MapObjectGps::parse(&value).map_err(|_| {
                    PersistenceError::InvalidData(format!(
                        "Persisted entity {} has invalid GPS coordinates: {}",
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
                        "Persisted entity {} has invalid style: {}",
                        row.entity.id, value
                    ))
                })
            })
            .transpose()?;

        Ok(EntitySnapshot {
            id: row.entity.id(),
            rectangle: row.entity.rectangle(),
            color: row.entity.color(),
            rotation_degrees: row.entity.rotation_degrees,
            gps,
            tags: Tags::parse(&row.tags),
            style,
        })
    }
}

impl PersistedEntityGeometry {
    fn from_snapshot(object: &EntitySnapshot) -> Self {
        Self::new(
            object.id,
            object.rectangle,
            object.color,
            object.rotation_degrees,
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
mod tests;
