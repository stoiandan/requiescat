use std::collections::{HashMap, HashSet};

mod components;
mod snapshot;
pub mod systems;

pub use snapshot::EntitySnapshot;

use super::{EntityId, MapObjectColor, MapObjectStyle, Person, PersonId};
use components::{GeometryComponent, PersonRegistrationComponent};

#[derive(Debug, Clone, Default)]
pub struct MapWorld {
    entities: Vec<EntityId>,
    geometry: HashMap<EntityId, GeometryComponent>,
    appearance: HashMap<EntityId, MapObjectColor>,
    person_registration: HashMap<EntityId, PersonRegistrationComponent>,
    styles: HashMap<EntityId, MapObjectStyle>,
    people: Vec<Person>,
    next_person_id: i64,
    next_entity_id: i64,
}

impl MapWorld {
    pub fn from_snapshots(snapshots: Vec<EntitySnapshot>, people: Vec<Person>) -> Self {
        let people = people_with_valid_registration_assignments(people, &snapshots);
        let mut map = Self::default();
        map.next_person_id = people
            .iter()
            .map(|person| person.id().value())
            .max()
            .unwrap_or_default();
        map.people = people;

        for snapshot in snapshots {
            map.insert_entity_snapshot(snapshot);
        }

        map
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

    fn insert_entity_snapshot(&mut self, snapshot: EntitySnapshot) {
        let entity = snapshot.id;
        self.reserve_existing_entity(entity);
        if snapshot.style.is_some() {
            self.write_styled_components(entity, snapshot);
        } else {
            self.write_registration_components(entity, snapshot);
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

    fn write_registration_components(&mut self, id: EntityId, snapshot: EntitySnapshot) {
        self.insert_person_registration_components(
            id,
            GeometryComponent::new(snapshot.rectangle, snapshot.rotation_degrees),
            snapshot.color,
            PersonRegistrationComponent {
                gps: snapshot.gps,
                tags: snapshot.tags.clone(),
            },
        );
    }

    fn insert_person_registration_components(
        &mut self,
        id: EntityId,
        geometry: GeometryComponent,
        color: MapObjectColor,
        registration: PersonRegistrationComponent,
    ) {
        self.geometry.insert(id, geometry);
        self.appearance.insert(id, color);
        self.person_registration.insert(id, registration);
        self.styles.remove(&id);
    }

    fn write_styled_components(&mut self, id: EntityId, snapshot: EntitySnapshot) {
        self.insert_style_components(
            id,
            GeometryComponent::new(snapshot.rectangle, snapshot.rotation_degrees),
            snapshot.color,
            snapshot.style.unwrap_or_default(),
        );
    }

    fn insert_style_components(
        &mut self,
        id: EntityId,
        geometry: GeometryComponent,
        color: MapObjectColor,
        style: MapObjectStyle,
    ) {
        self.geometry.insert(id, geometry);
        self.appearance.insert(id, color);
        self.styles.insert(id, style);
        self.person_registration.remove(&id);
    }
}

fn people_with_valid_registration_assignments(
    people: Vec<Person>,
    snapshots: &[EntitySnapshot],
) -> Vec<Person> {
    let person_registerable_entities = snapshots
        .iter()
        .filter(|object| object.style.is_none())
        .map(|object| object.id)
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

    use crate::models::{MapObjectRectangle, Tags};

    use super::systems::{EntitySystem, RegistrationSystem, StyledObjectSystem, TransformSystem};
    use super::*;

    fn rectangle_at(x: f32, y: f32) -> MapObjectRectangle {
        MapObjectRectangle::from_top_left_size(Point::new(x, y), Size::new(10.0, 20.0))
    }

    #[test]
    fn spawn_registration_object_assigns_an_entity_and_stores_registration_components() {
        let mut map = MapWorld::default();

        let first =
            RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());
        let second =
            RegistrationSystem::spawn(&mut map, rectangle_at(20.0, 0.0), MapObjectColor::default());

        assert_eq!(first, EntityId::new(1));
        assert_eq!(second, EntityId::new(2));
        assert_eq!(RegistrationSystem::objects(&map).len(), 2);
        assert_eq!(
            RegistrationSystem::object(&map, first).map(|grave| grave.id),
            Some(first)
        );
    }

    #[test]
    fn graves_and_delimiters_share_one_entity_id_space() {
        let mut map = MapWorld::default();

        let grave =
            RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());
        let delimiter = StyledObjectSystem::spawn(
            &mut map,
            rectangle_at(20.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Road,
        );

        assert_eq!(grave, EntityId::new(1));
        assert_eq!(delimiter, EntityId::new(2));
        assert_eq!(EntitySystem::entities(&map), vec![grave, delimiter]);
    }

    #[test]
    fn entity_at_returns_topmost_matching_entity() {
        let mut map = MapWorld::default();
        RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());
        let topmost = StyledObjectSystem::spawn(
            &mut map,
            rectangle_at(5.0, 5.0),
            MapObjectColor::default(),
            MapObjectStyle::Wall,
        );

        assert_eq!(
            EntitySystem::entity_at(&map, Point::new(7.0, 7.0)),
            Some(topmost)
        );
    }

    #[test]
    fn registration_entity_at_and_styled_entity_at_query_by_component_kind() {
        let mut map = MapWorld::default();
        let grave =
            RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());
        let delimiter = StyledObjectSystem::spawn(
            &mut map,
            rectangle_at(0.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Wall,
        );

        assert_eq!(
            RegistrationSystem::entity_at(&map, Point::new(5.0, 5.0)),
            Some(grave)
        );
        assert_eq!(
            StyledObjectSystem::entity_at(&map, Point::new(5.0, 5.0)),
            Some(delimiter)
        );
    }

    #[test]
    fn entities_move_and_rotate_through_shared_geometry_component() {
        let mut map = MapWorld::default();
        let grave =
            RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());
        let delimiter = StyledObjectSystem::spawn(
            &mut map,
            rectangle_at(20.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Road,
        );

        assert!(TransformSystem::move_entity(
            &mut map,
            grave,
            Vector::new(5.0, 3.0)
        ));
        assert!(TransformSystem::rotate_entity(&mut map, delimiter, 450.0));

        assert_eq!(
            RegistrationSystem::object(&map, grave).map(|grave| grave.rectangle.top_left()),
            Some(Point::new(5.0, 3.0))
        );
        assert_eq!(
            StyledObjectSystem::object(&map, delimiter).map(|delimiter| delimiter.rotation_degrees),
            Some(90.0)
        );
    }

    #[test]
    fn registration_mutators_only_rewrite_registration_components() {
        let mut map = MapWorld::default();
        let grave =
            RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());

        assert!(RegistrationSystem::set_color(
            &mut map,
            grave,
            MapObjectColor::from_rgb8(50, 123, 171)
        ));
        assert!(RegistrationSystem::set_tags(
            &mut map,
            grave,
            Tags::parse("family plot")
        ));

        let grave = RegistrationSystem::object(&map, grave).unwrap();
        assert_eq!(grave.color, MapObjectColor::from_rgb8(50, 123, 171));
        assert_eq!(grave.tags.as_text(), "family plot");
    }

    #[test]
    fn erase_removes_the_entire_entity() {
        let mut map = MapWorld::default();
        let removed =
            RegistrationSystem::spawn(&mut map, rectangle_at(0.0, 0.0), MapObjectColor::default());
        let remaining = StyledObjectSystem::spawn(
            &mut map,
            rectangle_at(20.0, 0.0),
            MapObjectColor::default(),
            MapObjectStyle::Wall,
        );

        EntitySystem::remove(&mut map, removed);

        assert!(RegistrationSystem::object(&map, removed).is_none());
        assert_eq!(StyledObjectSystem::objects(&map).len(), 1);
        assert_eq!(StyledObjectSystem::objects(&map)[0].id, remaining);
        assert_eq!(EntitySystem::entities(&map), vec![remaining]);
    }
}
