use std::collections::{HashMap, HashSet};

use iced::{Point, Vector};

use super::map_object::normalize_rotation;
use super::{
    EntityId, MapObject, MapObjectColor, MapObjectGps, MapObjectRectangle, MapObjectStyle, Person,
    PersonDate, PersonId, Tags,
};

#[derive(Debug, Clone, Default)]
pub struct MapWorld {
    entities: Vec<EntityId>,
    geometry: HashMap<EntityId, GeometryComponent>,
    appearance: HashMap<EntityId, AppearanceComponent>,
    person_registration: HashMap<EntityId, PersonRegistrationComponent>,
    styles: HashMap<EntityId, StyleComponent>,
    people: Vec<Person>,
    next_person_id: i64,
    next_entity_id: i64,
}

#[derive(Debug, Clone, Copy)]
struct GeometryComponent {
    rectangle: MapObjectRectangle,
    rotation_degrees: f32,
}

impl GeometryComponent {
    fn new(rectangle: MapObjectRectangle, rotation_degrees: f32) -> Self {
        Self {
            rectangle,
            rotation_degrees: normalize_rotation(rotation_degrees),
        }
    }

    fn contains(self, point: Point) -> bool {
        self.rectangle
            .contains_rotated(point, self.rotation_degrees)
    }
}

#[derive(Debug, Clone, Copy)]
struct AppearanceComponent {
    color: MapObjectColor,
}

#[derive(Debug, Clone, Default)]
struct PersonRegistrationComponent {
    gps: Option<MapObjectGps>,
    tags: Tags,
}

#[derive(Debug, Clone, Copy)]
struct StyleComponent {
    style: MapObjectStyle,
}

impl MapWorld {
    pub fn from_records(objects: Vec<MapObject>, people: Vec<Person>) -> Self {
        let people = people_with_valid_assignments(people, &objects);
        let mut map = Self::default();
        map.next_person_id = people
            .iter()
            .map(|person| person.id().value())
            .max()
            .unwrap_or_default();
        map.people = people;

        for object in objects {
            map.insert_object_record(object);
        }

        map
    }

    pub fn spawn_registration_object(
        &mut self,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
    ) -> EntityId {
        let entity = self.spawn_entity();
        self.insert_person_registration_components(
            entity,
            GeometryComponent::new(rectangle, 0.0),
            AppearanceComponent { color },
            PersonRegistrationComponent::default(),
        );
        entity
    }

    pub fn spawn_styled_object(
        &mut self,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
        style: MapObjectStyle,
    ) -> EntityId {
        let entity = self.spawn_entity();
        self.insert_style_components(
            entity,
            GeometryComponent::new(rectangle, 0.0),
            AppearanceComponent { color },
            StyleComponent { style },
        );
        entity
    }

    pub fn remove_entity(&mut self, id: EntityId) -> bool {
        let was_registered = self.person_registration.contains_key(&id);
        if !self.geometry.contains_key(&id) {
            return false;
        }

        self.remove_entity_components(id);
        if was_registered {
            self.unassign_all_from_entity(id);
        }
        true
    }

    pub fn move_entity(&mut self, id: EntityId, delta: Vector) -> bool {
        let Some(geometry) = self.geometry.get_mut(&id) else {
            return false;
        };

        geometry.rectangle = geometry.rectangle.translated(delta);
        true
    }

    pub fn rotate_entity(&mut self, id: EntityId, rotation_degrees: f32) -> bool {
        let Some(geometry) = self.geometry.get_mut(&id) else {
            return false;
        };

        geometry.rotation_degrees = normalize_rotation(rotation_degrees);
        true
    }

    pub fn registration_entity_at(&self, point: Point) -> Option<EntityId> {
        self.entities.iter().rev().find_map(|entity| {
            self.person_registration
                .contains_key(entity)
                .then(|| self.geometry.get(entity))
                .flatten()
                .filter(|geometry| geometry.contains(point))
                .map(|_| *entity)
        })
    }

    pub fn styled_entity_at(&self, point: Point) -> Option<EntityId> {
        self.entities.iter().rev().find_map(|entity| {
            self.styles
                .contains_key(entity)
                .then(|| self.geometry.get(entity))
                .flatten()
                .filter(|geometry| geometry.contains(point))
                .map(|_| *entity)
        })
    }

    pub fn entity_at(&self, point: Point) -> Option<EntityId> {
        self.entities.iter().rev().find_map(|entity| {
            let geometry = self.geometry.get(entity)?;
            if !geometry.contains(point) {
                return None;
            }

            Some(*entity)
        })
    }

    pub fn registration_objects(&self) -> Vec<MapObject> {
        self.entities
            .iter()
            .filter_map(|entity| self.registration_object_for_entity(*entity))
            .collect()
    }

    pub fn search_registration_objects(&self, query: &str) -> Vec<MapObject> {
        self.registration_objects()
            .into_iter()
            .filter(|grave| grave.matches_tag_query(query))
            .collect()
    }

    pub fn styled_objects(&self) -> Vec<MapObject> {
        self.entities
            .iter()
            .filter_map(|entity| self.styled_object_for_entity(*entity))
            .collect()
    }

    pub fn registration_object(&self, id: EntityId) -> Option<MapObject> {
        self.registration_object_for_entity(id)
    }

    pub fn styled_object(&self, id: EntityId) -> Option<MapObject> {
        self.styled_object_for_entity(id)
    }

    pub fn update_registration_object(
        &mut self,
        id: EntityId,
        update: impl FnOnce(MapObject) -> MapObject,
    ) -> bool {
        let Some(grave) = self.registration_object(id) else {
            return false;
        };

        let updated = update(grave);
        self.write_person_registration_components(id, updated);
        true
    }

    pub fn entity_geometry(&self, id: EntityId) -> Option<(MapObjectRectangle, f32)> {
        self.geometry
            .get(&id)
            .map(|geometry| (geometry.rectangle, geometry.rotation_degrees))
    }

    pub fn entities(&self) -> Vec<EntityId> {
        self.entities.clone()
    }

    pub fn objects(&self) -> Vec<MapObject> {
        self.entities
            .iter()
            .filter_map(|entity| {
                self.registration_object_for_entity(*entity)
                    .or_else(|| self.styled_object_for_entity(*entity))
            })
            .collect()
    }

    pub fn create_person_with_details(
        &mut self,
        first_name: String,
        last_name: String,
        date_of_birth: PersonDate,
        date_of_decease: Option<PersonDate>,
        registered_entity: Option<EntityId>,
        tags: Tags,
    ) -> PersonId {
        let id = self.next_person_id();

        self.people.push(Person::from_parts(
            id,
            first_name,
            last_name,
            date_of_birth,
            date_of_decease,
            registered_entity.filter(|id| self.registration_object(*id).is_some()),
            tags,
        ));

        id
    }

    pub fn register_person_to_entity(&mut self, person_id: PersonId, entity: EntityId) {
        if self.registration_object(entity).is_some() {
            self.update_person(person_id, |person| person.registered_to_entity(entity));
        }
    }

    pub fn unregister_person(&mut self, person_id: PersonId) {
        self.update_person(person_id, Person::unregistered_from_entity);
    }

    pub fn people_registered_to(&self, entity: EntityId) -> Vec<&Person> {
        self.people
            .iter()
            .filter(|person| person.registered_entity() == Some(entity))
            .collect()
    }

    pub fn search_people(&self, query: &str) -> Vec<&Person> {
        let query = query.trim().to_lowercase();

        self.people
            .iter()
            .filter(|person| person.matches_query(&query))
            .collect()
    }

    pub fn people(&self) -> impl Iterator<Item = &Person> {
        self.people.iter()
    }

    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.people.iter().find(|person| person.id() == id)
    }

    pub fn update_person(&mut self, id: PersonId, update: impl FnOnce(Person) -> Person) -> bool {
        let Some(index) = self.people.iter().position(|person| person.id() == id) else {
            return false;
        };

        self.people[index] = update(self.people[index].clone());
        true
    }

    pub fn registered_object_for_person(&self, person_id: PersonId) -> Option<MapObject> {
        let entity = self.person(person_id)?.registered_entity()?;
        self.registration_object(entity)
    }

    fn spawn_entity(&mut self) -> EntityId {
        self.next_entity_id += 1;
        let entity = EntityId::new(self.next_entity_id);
        self.entities.push(entity);
        entity
    }

    fn next_person_id(&mut self) -> PersonId {
        self.next_person_id += 1;
        PersonId::new(self.next_person_id)
    }

    fn unassign_all_from_entity(&mut self, entity: EntityId) {
        self.people = self
            .people
            .iter()
            .cloned()
            .map(|person| {
                if person.registered_entity() == Some(entity) {
                    person.unregistered_from_entity()
                } else {
                    person
                }
            })
            .collect();
    }

    fn insert_object_record(&mut self, object: MapObject) {
        let entity = object.id();
        self.reserve_existing_entity(entity);
        if object.has_style() {
            self.write_style_components(entity, object);
        } else {
            self.write_person_registration_components(entity, object);
        }
    }

    fn reserve_existing_entity(&mut self, entity: EntityId) {
        if !self.entities.contains(&entity) {
            self.entities.push(entity);
        }
        self.next_entity_id = self.next_entity_id.max(entity.value());
    }

    fn remove_entity_components(&mut self, entity: EntityId) {
        self.entities.retain(|candidate| *candidate != entity);
        self.geometry.remove(&entity);
        self.appearance.remove(&entity);
        self.person_registration.remove(&entity);
        self.styles.remove(&entity);
    }

    fn write_person_registration_components(&mut self, id: EntityId, object: MapObject) {
        self.insert_person_registration_components(
            id,
            GeometryComponent::new(object.rectangle(), object.rotation_degrees()),
            AppearanceComponent {
                color: object.color(),
            },
            PersonRegistrationComponent {
                gps: object.gps(),
                tags: object.tags().clone(),
            },
        );
    }

    fn insert_person_registration_components(
        &mut self,
        id: EntityId,
        geometry: GeometryComponent,
        appearance: AppearanceComponent,
        registration: PersonRegistrationComponent,
    ) {
        self.geometry.insert(id, geometry);
        self.appearance.insert(id, appearance);
        self.person_registration.insert(id, registration);
        self.styles.remove(&id);
    }

    fn write_style_components(&mut self, id: EntityId, object: MapObject) {
        self.insert_style_components(
            id,
            GeometryComponent::new(object.rectangle(), object.rotation_degrees()),
            AppearanceComponent {
                color: object.color(),
            },
            StyleComponent {
                style: object.style(),
            },
        );
    }

    fn insert_style_components(
        &mut self,
        id: EntityId,
        geometry: GeometryComponent,
        appearance: AppearanceComponent,
        style: StyleComponent,
    ) {
        self.geometry.insert(id, geometry);
        self.appearance.insert(id, appearance);
        self.styles.insert(id, style);
        self.person_registration.remove(&id);
    }

    fn registration_object_for_entity(&self, entity: EntityId) -> Option<MapObject> {
        let geometry = self.geometry.get(&entity)?;
        let appearance = self.appearance.get(&entity)?;
        let grave = self.person_registration.get(&entity)?;

        Some(MapObject::from_parts(
            entity,
            geometry.rectangle,
            appearance.color,
            geometry.rotation_degrees,
            grave.gps,
            grave.tags.clone(),
            None,
        ))
    }

    fn styled_object_for_entity(&self, entity: EntityId) -> Option<MapObject> {
        let geometry = self.geometry.get(&entity)?;
        let appearance = self.appearance.get(&entity)?;
        let delimiter = self.styles.get(&entity)?;

        Some(MapObject::styled(
            entity,
            geometry.rectangle,
            appearance.color,
            geometry.rotation_degrees,
            delimiter.style,
        ))
    }
}

fn people_with_valid_assignments(people: Vec<Person>, objects: &[MapObject]) -> Vec<Person> {
    let person_registerable_entities = objects
        .iter()
        .filter(|object| !object.has_style())
        .map(MapObject::id)
        .collect::<HashSet<_>>();

    people
        .into_iter()
        .map(|person| {
            if person
                .registered_entity()
                .is_some_and(|entity| !person_registerable_entities.contains(&entity))
            {
                person.unregistered_from_entity()
            } else {
                person
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use iced::{Point, Size, Vector};

    use super::*;

    fn rectangle_at(x: f32, y: f32) -> MapObjectRectangle {
        MapObjectRectangle::from_top_left_size(Point::new(x, y), Size::new(10.0, 20.0))
    }

    #[test]
    fn spawn_registration_object_assigns_an_entity_and_stores_registration_components() {
        let mut map = MapWorld::default();

        let first =
            map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());
        let second =
            map.spawn_registration_object(rectangle_at(20.0, 0.0), MapObjectColor::default());

        assert_eq!(first, EntityId::new(1));
        assert_eq!(second, EntityId::new(2));
        assert_eq!(map.registration_objects().len(), 2);
        assert_eq!(
            map.registration_object(first).map(|grave| grave.id()),
            Some(first)
        );
    }

    #[test]
    fn graves_and_delimiters_share_one_entity_id_space() {
        let mut map = MapWorld::default();

        let grave =
            map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());
        let delimiter = map.spawn_styled_object(
            rectangle_at(20.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Road,
        );

        assert_eq!(grave, EntityId::new(1));
        assert_eq!(delimiter, EntityId::new(2));
        assert_eq!(map.entities(), vec![grave, delimiter]);
    }

    #[test]
    fn entity_at_returns_topmost_matching_entity() {
        let mut map = MapWorld::default();
        map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());
        let topmost = map.spawn_styled_object(
            rectangle_at(5.0, 5.0),
            MapObjectColor::default(),
            MapObjectStyle::Wall,
        );

        assert_eq!(map.entity_at(Point::new(7.0, 7.0)), Some(topmost));
    }

    #[test]
    fn registration_entity_at_and_styled_entity_at_query_by_component_kind() {
        let mut map = MapWorld::default();
        let grave =
            map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());
        let delimiter = map.spawn_styled_object(
            rectangle_at(0.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Wall,
        );

        assert_eq!(
            map.registration_entity_at(Point::new(5.0, 5.0)),
            Some(grave)
        );
        assert_eq!(map.styled_entity_at(Point::new(5.0, 5.0)), Some(delimiter));
    }

    #[test]
    fn entities_move_and_rotate_through_shared_geometry_component() {
        let mut map = MapWorld::default();
        let grave =
            map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());
        let delimiter = map.spawn_styled_object(
            rectangle_at(20.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Road,
        );

        assert!(map.move_entity(grave, Vector::new(5.0, 3.0)));
        assert!(map.rotate_entity(delimiter, 450.0));

        assert_eq!(
            map.registration_object(grave)
                .map(|grave| grave.rectangle().top_left()),
            Some(Point::new(5.0, 3.0))
        );
        assert_eq!(
            map.styled_object(delimiter)
                .map(|delimiter| delimiter.rotation_degrees()),
            Some(90.0)
        );
    }

    #[test]
    fn update_registration_object_only_rewrites_registration_components() {
        let mut map = MapWorld::default();
        let grave =
            map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());

        assert!(map.update_registration_object(grave, |grave| {
            grave
                .with_color(MapObjectColor::from_rgb8(50, 123, 171))
                .with_tags(Tags::parse("family plot"))
        }));

        let grave = map.registration_object(grave).unwrap();
        assert_eq!(grave.color(), MapObjectColor::from_rgb8(50, 123, 171));
        assert_eq!(grave.tags_text(), "family plot");
    }

    #[test]
    fn erase_removes_the_entire_entity() {
        let mut map = MapWorld::default();
        let removed =
            map.spawn_registration_object(rectangle_at(0.0, 0.0), MapObjectColor::default());
        let remaining = map.spawn_styled_object(
            rectangle_at(20.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Wall,
        );

        map.remove_entity(removed);

        assert!(map.registration_object(removed).is_none());
        assert_eq!(map.styled_objects().len(), 1);
        assert_eq!(map.styled_objects()[0].id(), remaining);
        assert_eq!(map.entities(), vec![remaining]);
    }
}
