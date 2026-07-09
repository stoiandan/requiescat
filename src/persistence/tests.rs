use crate::models::map_world::systems::{RegistrationSystem, StyledObjectSystem, TransformSystem};
use crate::persistence::schema::{metadata_value, schema_version};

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
    assert!(table_exists(&connection, "entities").unwrap());
    assert!(table_exists(&connection, "geometry_components").unwrap());
    assert!(table_exists(&connection, "appearance_components").unwrap());
    assert!(table_exists(&connection, "registration_components").unwrap());
    assert!(table_exists(&connection, "style_components").unwrap());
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
    assert!(!table_exists(&connection, "entities").unwrap());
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
            CREATE TABLE entities (
                id INTEGER PRIMARY KEY,
                z_index INTEGER NOT NULL
            );
            CREATE TABLE persons (
                id INTEGER PRIMARY KEY,
                first_name TEXT NOT NULL,
                last_name TEXT NOT NULL,
                date_of_birth TEXT NOT NULL,
                date_of_decease TEXT,
                registered_entity INTEGER REFERENCES entities(id) ON DELETE SET NULL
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

            CREATE TABLE entities (
                id INTEGER PRIMARY KEY,
                z_index INTEGER NOT NULL
            );
            CREATE TABLE geometry_components (
                entity_id INTEGER PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
                x REAL NOT NULL
            );
            CREATE TABLE persons (
                id INTEGER PRIMARY KEY,
                first_name TEXT NOT NULL,
                last_name TEXT NOT NULL,
                date_of_birth TEXT NOT NULL,
                date_of_decease TEXT,
                registered_entity INTEGER REFERENCES entities(id) ON DELETE SET NULL,
                tags TEXT NOT NULL DEFAULT ''
            );
            ",
        )
        .unwrap();
    drop(connection);

    assert!(SqliteCemeteryRepository::new(path.clone()).load().is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn invalid_persisted_registration_gps_is_rejected() {
    let path = std::env::temp_dir().join(format!(
        "requiescat-invalid-gps-test-{}.sqlite",
        std::process::id()
    ));
    let connection = Connection::open(&path).unwrap();
    initialize_schema(&connection).unwrap();
    connection
        .execute_batch(
            "
            INSERT INTO entities (id, z_index) VALUES (1, 0);
            INSERT INTO geometry_components (
                entity_id, x, y, width, height, rotation_degrees
            ) VALUES (1, 0.0, 0.0, 10.0, 20.0, 0.0);
            INSERT INTO appearance_components (entity_id, color)
            VALUES (1, '#a61f28');
            INSERT INTO registration_components (entity_id, gps, tags)
            VALUES (1, '91° 0′ 0″ N, 0° 0′ 0″ W', '');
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
    let directory =
        linux_application_data_directory(Some("/home/dan/.data".into()), Some("/home/dan".into()))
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
    let registered_entity = RegistrationSystem::spawn(
        &mut cemetery,
        MapObjectRectangle::from_top_left_size(Point::new(12.0, 24.0), Size::new(40.0, 80.0)),
        registration_color,
    );
    let map_object_gps = MapObjectGps::parse("51° 30′ 26.64″ N, 0° 7′ 40.08″ W").unwrap();
    RegistrationSystem::set_gps(&mut cemetery, registered_entity, Some(map_object_gps));
    RegistrationSystem::set_tags(
        &mut cemetery,
        registered_entity,
        Tags::parse("family plot, row three"),
    );
    TransformSystem::rotate_entity(&mut cemetery, registered_entity, 45.0);
    let styled_entity = StyledObjectSystem::spawn(
        &mut cemetery,
        MapObjectRectangle::from_top_left_size(Point::new(2.0, 4.0), Size::new(200.0, 20.0)),
        MapObjectColor::from_rgb8(71, 141, 86),
        MapObjectStyle::Road,
    );
    TransformSystem::rotate_entity(&mut cemetery, styled_entity, 90.0);
    PersonSystem::create_with_details(
        &mut cemetery,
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

    assert_eq!(RegistrationSystem::objects(&loaded).len(), 1);
    assert_eq!(
        RegistrationSystem::object(&loaded, registered_entity).map(|grave| grave.color),
        Some(registration_color)
    );
    assert_eq!(
        RegistrationSystem::object(&loaded, registered_entity).map(|grave| grave.gps),
        Some(Some(map_object_gps))
    );
    assert_eq!(
        RegistrationSystem::object(&loaded, registered_entity).map(|grave| grave.rotation_degrees),
        Some(45.0)
    );
    assert_eq!(
        RegistrationSystem::object(&loaded, registered_entity).map(|grave| grave.tags.as_text()),
        Some("family plot, row three".to_owned())
    );
    assert_eq!(PersonSystem::search(&loaded, "").len(), 1);
    assert_eq!(
        PersonSystem::search(&loaded, "Ada")[0].registered_entity(),
        Some(registered_entity)
    );
    assert_eq!(PersonSystem::search(&loaded, "first programmer").len(), 1);
    assert_eq!(StyledObjectSystem::objects(&loaded).len(), 1);
    assert_eq!(
        StyledObjectSystem::objects(&loaded)[0].style,
        Some(MapObjectStyle::Road)
    );
    assert_eq!(
        StyledObjectSystem::objects(&loaded)[0].rotation_degrees,
        90.0
    );
    assert_eq!(
        RegistrationSystem::spawn(
            &mut loaded,
            MapObjectRectangle::from_top_left_size(Point::new(100.0, 100.0), Size::new(20.0, 40.0),),
            MapObjectColor::default(),
        ),
        EntityId::new(3)
    );
    assert_eq!(
        PersonSystem::create_with_details(
            &mut loaded,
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
