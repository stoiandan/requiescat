use iced::{Point, Vector};

use crate::models::{
    EntityId, EntitySnapshot, MapObjectColor, MapObjectGps, MapObjectRectangle, MapObjectStyle,
    Person, PersonDate, PersonId, Tags,
};

use super::MapWorld;
use super::components::{GeometryComponent, PersonRegistrationComponent, normalize_rotation};

pub struct RegistrationSystem;

impl RegistrationSystem {
    pub fn spawn(
        world: &mut MapWorld,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
    ) -> EntityId {
        let entity = world.spawn_entity();
        world.insert_person_registration_components(
            entity,
            GeometryComponent::new(rectangle, 0.0),
            color,
            PersonRegistrationComponent::default(),
        );
        entity
    }

    pub fn set_color(world: &mut MapWorld, id: EntityId, color: MapObjectColor) -> bool {
        if !world.person_registration.contains_key(&id) {
            return false;
        }

        let Some(existing) = world.appearance.get_mut(&id) else {
            return false;
        };

        *existing = color;
        true
    }

    pub fn set_gps(world: &mut MapWorld, id: EntityId, gps: Option<MapObjectGps>) -> bool {
        let Some(registration) = world.person_registration.get_mut(&id) else {
            return false;
        };

        registration.gps = gps;
        true
    }

    pub fn set_tags(world: &mut MapWorld, id: EntityId, tags: Tags) -> bool {
        let Some(registration) = world.person_registration.get_mut(&id) else {
            return false;
        };

        registration.tags = tags;
        true
    }

    pub fn entity_at(world: &MapWorld, point: Point) -> Option<EntityId> {
        entity_with_component_at(world, point, |entity| {
            world.person_registration.contains_key(&entity)
        })
    }

    pub fn objects(world: &MapWorld) -> Vec<EntitySnapshot> {
        world
            .entities
            .iter()
            .filter_map(|entity| Self::object(world, *entity))
            .collect()
    }

    pub fn search(world: &MapWorld, query: &str) -> Vec<EntitySnapshot> {
        let query = query.trim();

        Self::objects(world)
            .into_iter()
            .filter(|object| query.is_empty() || object.tags.matches_query(query))
            .collect()
    }

    pub fn object(world: &MapWorld, entity: EntityId) -> Option<EntitySnapshot> {
        let geometry = world.geometry.get(&entity)?;
        let color = world.appearance.get(&entity)?;
        let registration = world.person_registration.get(&entity)?;

        Some(EntitySnapshot {
            id: entity,
            rectangle: geometry.rectangle,
            color: *color,
            rotation_degrees: geometry.rotation_degrees,
            gps: registration.gps,
            tags: registration.tags.clone(),
            style: None,
        })
    }
}

pub struct StyledObjectSystem;

impl StyledObjectSystem {
    pub fn spawn(
        world: &mut MapWorld,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
        style: MapObjectStyle,
    ) -> EntityId {
        let entity = world.spawn_entity();
        world.insert_style_components(entity, GeometryComponent::new(rectangle, 0.0), color, style);
        entity
    }

    pub fn entity_at(world: &MapWorld, point: Point) -> Option<EntityId> {
        entity_with_component_at(world, point, |entity| world.styles.contains_key(&entity))
    }

    pub fn objects(world: &MapWorld) -> Vec<EntitySnapshot> {
        world
            .entities
            .iter()
            .filter_map(|entity| Self::object(world, *entity))
            .collect()
    }

    pub fn object(world: &MapWorld, entity: EntityId) -> Option<EntitySnapshot> {
        let geometry = world.geometry.get(&entity)?;
        let color = world.appearance.get(&entity)?;
        let style = world.styles.get(&entity)?;

        Some(EntitySnapshot {
            id: entity,
            rectangle: geometry.rectangle,
            color: *color,
            rotation_degrees: geometry.rotation_degrees,
            gps: None,
            tags: Tags::default(),
            style: Some(*style),
        })
    }
}

pub struct EntitySystem;

impl EntitySystem {
    pub fn remove(world: &mut MapWorld, id: EntityId) -> bool {
        let was_registered = world.person_registration.contains_key(&id);
        if !world.geometry.contains_key(&id) {
            return false;
        }

        world.remove_entity_components(id);
        if was_registered {
            unassign_all_from_entity(world, id);
        }
        true
    }

    pub fn entity_at(world: &MapWorld, point: Point) -> Option<EntityId> {
        world.entities.iter().rev().copied().find(|entity| {
            world
                .geometry
                .get(entity)
                .is_some_and(|geometry| geometry.contains(point))
        })
    }

    pub fn entities(world: &MapWorld) -> Vec<EntityId> {
        world.entities.clone()
    }
}

pub struct TransformSystem;

impl TransformSystem {
    pub fn move_entity(world: &mut MapWorld, id: EntityId, delta: Vector) -> bool {
        let Some(geometry) = world.geometry.get_mut(&id) else {
            return false;
        };

        geometry.rectangle = geometry.rectangle.translated(delta);
        true
    }

    pub fn rotate_entity(world: &mut MapWorld, id: EntityId, rotation_degrees: f32) -> bool {
        let Some(geometry) = world.geometry.get_mut(&id) else {
            return false;
        };

        geometry.rotation_degrees = normalize_rotation(rotation_degrees);
        true
    }

    pub fn geometry(world: &MapWorld, id: EntityId) -> Option<(MapObjectRectangle, f32)> {
        world
            .geometry
            .get(&id)
            .map(|geometry| (geometry.rectangle, geometry.rotation_degrees))
    }
}

pub struct MapSnapshotSystem;

impl MapSnapshotSystem {
    pub fn objects(world: &MapWorld) -> Vec<EntitySnapshot> {
        world
            .entities
            .iter()
            .filter_map(|entity| {
                RegistrationSystem::object(world, *entity)
                    .or_else(|| StyledObjectSystem::object(world, *entity))
            })
            .collect()
    }
}

pub struct PersonSystem;

impl PersonSystem {
    pub fn create_with_details(
        world: &mut MapWorld,
        first_name: String,
        last_name: String,
        date_of_birth: PersonDate,
        date_of_decease: Option<PersonDate>,
        registered_entity: Option<EntityId>,
        tags: Tags,
    ) -> PersonId {
        let id = world.next_person_id();

        world.people.push(Person::from_parts(
            id,
            first_name,
            last_name,
            date_of_birth,
            date_of_decease,
            registered_entity.filter(|id| RegistrationSystem::object(world, *id).is_some()),
            tags,
        ));

        id
    }

    pub fn register_to_entity(world: &mut MapWorld, person_id: PersonId, entity: EntityId) {
        if RegistrationSystem::object(world, entity).is_some() {
            update_person(world, person_id, |person| {
                person.registered_to_entity(entity)
            });
        }
    }

    pub fn unregister(world: &mut MapWorld, person_id: PersonId) {
        update_person(world, person_id, Person::unregistered_from_entity);
    }

    pub fn registered_to_entity(world: &MapWorld, entity: EntityId) -> Vec<&Person> {
        world
            .people
            .iter()
            .filter(|person| person.registered_entity() == Some(entity))
            .collect()
    }

    pub fn search<'world>(world: &'world MapWorld, query: &str) -> Vec<&'world Person> {
        let query = query.trim().to_lowercase();

        world
            .people
            .iter()
            .filter(|person| person.matches_query(&query))
            .collect()
    }

    pub fn all(world: &MapWorld) -> impl Iterator<Item = &Person> {
        world.people.iter()
    }

    pub fn get(world: &MapWorld, id: PersonId) -> Option<&Person> {
        world.people.iter().find(|person| person.id() == id)
    }

    pub fn registered_object(world: &MapWorld, person_id: PersonId) -> Option<EntitySnapshot> {
        let entity = Self::get(world, person_id)?.registered_entity()?;
        RegistrationSystem::object(world, entity)
    }

    pub fn set_first_name(world: &mut MapWorld, id: PersonId, value: String) -> bool {
        update_person(world, id, |person| person.with_first_name(value))
    }

    pub fn set_last_name(world: &mut MapWorld, id: PersonId, value: String) -> bool {
        update_person(world, id, |person| person.with_last_name(value))
    }

    pub fn set_date_of_birth(world: &mut MapWorld, id: PersonId, value: PersonDate) -> bool {
        update_person(world, id, |person| person.with_date_of_birth(value))
    }

    pub fn set_date_of_decease(
        world: &mut MapWorld,
        id: PersonId,
        value: Option<PersonDate>,
    ) -> bool {
        update_person(world, id, |person| person.with_date_of_decease(value))
    }

    pub fn set_tags(world: &mut MapWorld, id: PersonId, value: Tags) -> bool {
        update_person(world, id, |person| person.with_tags(value))
    }
}

fn entity_with_component_at(
    world: &MapWorld,
    point: Point,
    has_component: impl Fn(EntityId) -> bool,
) -> Option<EntityId> {
    world.entities.iter().rev().copied().find(|entity| {
        has_component(*entity)
            && world
                .geometry
                .get(entity)
                .is_some_and(|geometry| geometry.contains(point))
    })
}

fn unassign_all_from_entity(world: &mut MapWorld, entity: EntityId) {
    for person in &mut world.people {
        if person.registered_entity() == Some(entity) {
            *person = person.clone().unregistered_from_entity();
        }
    }
}

fn update_person(
    world: &mut MapWorld,
    id: PersonId,
    update: impl FnOnce(Person) -> Person,
) -> bool {
    let Some(index) = world.people.iter().position(|person| person.id() == id) else {
        return false;
    };

    world.people[index] = update(world.people[index].clone());
    true
}
