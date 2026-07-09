use iced::Size;

use crate::models::map_world::systems::StyledObjectSystem;
use crate::models::{MapObjectColor, PersonDate};

use super::*;

fn rectangle_at(x: f32, y: f32) -> MapObjectRectangle {
    MapObjectRectangle::from_top_left_size(Point::new(x, y), Size::new(40.0, 20.0))
}

fn create_person(editor: &mut MapEditor, registration_entity: Option<EntityId>) -> PersonId {
    PersonSystem::create_with_details(
        &mut editor.map_world,
        "Ada".to_owned(),
        "Lovelace".to_owned(),
        PersonDate::parse("10-12-1815").unwrap(),
        None,
        registration_entity,
        Tags::default(),
    )
}

fn create_registration_object(editor: &mut MapEditor, x: f32, y: f32) -> EntityId {
    RegistrationSystem::spawn(
        &mut editor.map_world,
        rectangle_at(x, y),
        MapObjectColor::default(),
    )
}

fn registration_tags(editor: &MapEditor, registration_entity: EntityId) -> Option<String> {
    RegistrationSystem::object(&editor.map_world, registration_entity)
        .map(|grave| grave.tags.as_text())
}

#[test]
fn assign_person_to_selected_registration_entity_requires_a_selected_registration_entity() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);
    let person_id = create_person(&mut editor, None);

    editor.update(Message::RegisterPersonToSelectedEntity(person_id));

    assert_eq!(
        PersonSystem::get(&editor.map_world, person_id).and_then(Person::registered_entity),
        None
    );

    editor.update(Message::SelectRegistrationObject(Some(registration_entity)));
    editor.update(Message::RegisterPersonToSelectedEntity(person_id));

    assert_eq!(
        PersonSystem::get(&editor.map_world, person_id).and_then(Person::registered_entity),
        Some(registration_entity)
    );
}

#[test]
fn unregister_person_clears_their_grave() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);
    let person_id = create_person(&mut editor, Some(registration_entity));

    editor.update(Message::UnregisterPersonFromEntity(person_id));

    assert_eq!(
        PersonSystem::get(&editor.map_world, person_id).and_then(Person::registered_entity),
        None
    );
}

#[test]
fn select_person_goes_to_their_grave() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 100.0, 200.0);
    let person_id = create_person(&mut editor, Some(registration_entity));

    editor.update(Message::SelectPerson(person_id));

    assert_eq!(editor.selected_person, Some(person_id));
    assert_eq!(
        editor.selected_registration_entity,
        Some(registration_entity)
    );
    assert_eq!(editor.camera.offset, Point::new(-180.0, -40.0));
}

#[test]
fn new_person_requires_name_and_valid_birth_date() {
    let mut editor = MapEditor::default();

    editor.update(Message::NewPersonFieldChanged(
        NewPersonField::FirstName,
        "Ada".to_owned(),
    ));
    editor.update(Message::NewPersonFieldChanged(
        NewPersonField::LastName,
        "Lovelace".to_owned(),
    ));
    editor.update(Message::NewPersonFieldChanged(
        NewPersonField::DateOfBirth,
        "not a date".to_owned(),
    ));

    assert!(!editor.can_submit_new_person());

    editor.update(Message::NewPersonFieldChanged(
        NewPersonField::DateOfBirth,
        "10-12-1815".to_owned(),
    ));
    editor.update(Message::NewPersonFieldChanged(
        NewPersonField::DateOfDecease,
        "also bad".to_owned(),
    ));

    assert!(!editor.can_submit_new_person());

    editor.update(Message::NewPersonFieldChanged(
        NewPersonField::DateOfDecease,
        "27-11-1852".to_owned(),
    ));

    assert!(editor.can_submit_new_person());
}

#[test]
fn person_date_edit_preserves_intermediate_text_until_valid() {
    let mut editor = MapEditor::default();
    let person_id = create_person(&mut editor, None);

    editor.update(Message::UpdatePersonField(
        person_id,
        PersonField::DateOfBirth,
        "10-12-181".to_owned(),
    ));

    assert_eq!(
        editor
            .person_edits
            .get(&person_id)
            .and_then(|draft| draft.date_of_birth.as_deref()),
        Some("10-12-181")
    );
    assert_eq!(
        PersonSystem::get(&editor.map_world, person_id).map(Person::date_of_birth),
        Some("10-12-1815")
    );

    editor.update(Message::UpdatePersonField(
        person_id,
        PersonField::DateOfBirth,
        "10-12-1816".to_owned(),
    ));

    assert_eq!(
        PersonSystem::get(&editor.map_world, person_id).map(Person::date_of_birth),
        Some("10-12-1816")
    );
}

#[test]
fn danger_button_uses_red_background() {
    let style = danger_button(&Theme::Dark, button::Status::Active);

    assert_eq!(style.background, Some(Background::Color(theme::DANGER)));
    assert_eq!(style.text_color, Color::WHITE);
}

#[test]
fn created_graves_use_selected_toolbar_color() {
    let mut editor = MapEditor::default();
    let color = crate::models::MapObjectColor::from_rgb8(122, 77, 161);

    editor.update(Message::ToolBarAction(ToolbarAction::SelectMapObjectColor(
        color,
    )));
    editor.update(Message::CreateRegistrationObject(rectangle_at(0.0, 0.0)));

    assert_eq!(
        RegistrationSystem::objects(&editor.map_world)[0].color,
        color
    );
}

#[test]
fn duplicate_last_registration_object_requires_a_created_object_and_canvas_cursor() {
    let mut editor = MapEditor::default();

    assert!(editor.last_created_registration_object().is_none());
    assert_eq!(
        editor.update(Message::DuplicateLastRegistrationObjectAtCursor),
        UpdateOutcome::Unchanged
    );

    editor.update(Message::CreateRegistrationObject(rectangle_at(0.0, 0.0)));
    assert!(editor.last_created_registration_object().is_some());
    assert_eq!(
        editor.update(Message::DuplicateLastRegistrationObjectAtCursor),
        UpdateOutcome::Unchanged
    );
    assert_eq!(RegistrationSystem::objects(&editor.map_world).len(), 1);
}

#[test]
fn duplicate_last_registration_object_uses_current_size_color_and_rotation_with_a_new_id() {
    let mut editor = MapEditor::default();
    let color = crate::models::MapObjectColor::from_rgb8(122, 77, 161);

    editor.update(Message::ToolBarAction(ToolbarAction::SelectMapObjectColor(
        color,
    )));
    editor.update(Message::CreateRegistrationObject(rectangle_at(0.0, 0.0)));
    editor.update(Message::RotateEntity {
        id: EntityId::new(1),
        rotation_degrees: 35.0,
    });
    editor.update(Message::CanvasCursorChanged(Some(Point::new(100.0, 200.0))));

    assert_eq!(
        editor.update(Message::DuplicateLastRegistrationObjectAtCursor),
        UpdateOutcome::Changed
    );

    let duplicated = RegistrationSystem::object(&editor.map_world, EntityId::new(2)).unwrap();
    assert_eq!(duplicated.rectangle.top_left(), Point::new(100.0, 200.0));
    assert_eq!(duplicated.rectangle.size(), rectangle_at(0.0, 0.0).size());
    assert_eq!(duplicated.color, color);
    assert_eq!(duplicated.rotation_degrees, 35.0);
}

#[test]
fn created_delimiters_use_selected_toolbar_color_and_style() {
    let mut editor = MapEditor::default();
    let color = crate::models::MapObjectColor::from_rgb8(50, 123, 171);

    editor.update(Message::ToolBarAction(ToolbarAction::SelectMapObjectColor(
        color,
    )));
    editor.update(Message::ToolBarAction(ToolbarAction::SelectMapObjectStyle(
        crate::models::MapObjectStyle::Road,
    )));
    editor.update(Message::CreateStyledObject(rectangle_at(0.0, 0.0)));

    assert_eq!(
        StyledObjectSystem::objects(&editor.map_world)[0].color,
        color
    );
    assert_eq!(
        StyledObjectSystem::objects(&editor.map_world)[0].style,
        Some(crate::models::MapObjectStyle::Road)
    );
}

#[test]
fn map_object_gps_edit_preserves_intermediate_text_until_valid() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);

    assert_eq!(
        editor.update(Message::UpdateRegistrationObjectGps(
            registration_entity,
            GpsAxis::Latitude,
            "51° 30′".to_owned()
        )),
        UpdateOutcome::Unchanged
    );
    assert_eq!(
        editor
            .map_object_gps_edits
            .get(&registration_entity)
            .map(|draft| draft.latitude.as_str()),
        Some("51° 30′")
    );
    assert_eq!(
        RegistrationSystem::object(&editor.map_world, registration_entity)
            .and_then(|grave| grave.gps),
        None
    );

    assert_eq!(
        editor.update(Message::UpdateRegistrationObjectGps(
            registration_entity,
            GpsAxis::Latitude,
            "51° 30′ 26.64″ N".to_owned()
        )),
        UpdateOutcome::Unchanged
    );
    assert_eq!(
        editor.update(Message::UpdateRegistrationObjectGps(
            registration_entity,
            GpsAxis::Longitude,
            "0° 7′ 40.08″ W".to_owned()
        )),
        UpdateOutcome::Changed
    );

    assert!(
        !editor
            .map_object_gps_edits
            .contains_key(&registration_entity)
    );
    assert_eq!(
        RegistrationSystem::object(&editor.map_world, registration_entity)
            .and_then(|grave| grave.gps)
            .map(|gps| gps.to_string()),
        Some("51° 30′ 26.64″ N, 0° 7′ 40.08″ W".to_owned())
    );
}

#[test]
fn empty_map_object_gps_clears_saved_coordinates() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);
    editor.update(Message::UpdateRegistrationObjectGps(
        registration_entity,
        GpsAxis::Latitude,
        "51° 30′ 26.64″ N".to_owned(),
    ));
    editor.update(Message::UpdateRegistrationObjectGps(
        registration_entity,
        GpsAxis::Longitude,
        "0° 7′ 40.08″ W".to_owned(),
    ));

    assert_eq!(
        editor.update(Message::UpdateRegistrationObjectGps(
            registration_entity,
            GpsAxis::Latitude,
            " ".to_owned()
        )),
        UpdateOutcome::Unchanged
    );
    assert_eq!(
        editor.update(Message::UpdateRegistrationObjectGps(
            registration_entity,
            GpsAxis::Longitude,
            " ".to_owned()
        )),
        UpdateOutcome::Changed
    );

    assert_eq!(
        RegistrationSystem::object(&editor.map_world, registration_entity)
            .and_then(|grave| grave.gps),
        None
    );
}

#[test]
fn registration_tags_are_added_from_input_and_removed_after_confirmation() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);
    editor.update(Message::RegistrationTagInputChanged(
        registration_entity,
        "family plot, veteran".to_owned(),
    ));

    assert_eq!(
        editor.update(Message::AddRegistrationTags(registration_entity)),
        UpdateOutcome::Changed
    );
    assert!(
        !editor
            .registration_tag_inputs
            .contains_key(&registration_entity)
    );
    assert_eq!(
        registration_tags(&editor, registration_entity),
        Some("family plot, veteran".to_owned())
    );
    assert_eq!(
        editor.update(Message::RequestRemoveRegistrationTag(
            registration_entity,
            "family plot".to_owned()
        )),
        UpdateOutcome::Unchanged
    );
    assert!(editor.pending_registration_tag_removal.is_some());
    assert_eq!(
        registration_tags(&editor, registration_entity),
        Some("family plot, veteran".to_owned())
    );

    assert_eq!(
        editor.update(Message::ConfirmRemoveRegistrationTag(
            registration_entity,
            "family plot".to_owned()
        )),
        UpdateOutcome::Changed
    );
    assert!(editor.pending_registration_tag_removal.is_none());
    assert_eq!(
        registration_tags(&editor, registration_entity),
        Some("veteran".to_owned())
    );
}

#[test]
fn registration_search_highlights_matching_graves_without_selecting_them() {
    let mut editor = MapEditor::default();
    let matching = create_registration_object(&mut editor, 0.0, 0.0);
    let other = create_registration_object(&mut editor, 100.0, 0.0);
    RegistrationSystem::set_tags(
        &mut editor.map_world,
        matching,
        Tags::parse("family plot, veteran"),
    );
    RegistrationSystem::set_tags(&mut editor.map_world, other, Tags::parse("unmarked"));

    assert_eq!(
        editor.update(Message::RegistrationSearchChanged("veteran".to_owned())),
        UpdateOutcome::Unchanged
    );

    assert_eq!(editor.highlighted_registration_entities(), vec![matching]);
    assert_eq!(editor.selected_registration_entity(), None);

    editor.clear_registration_search();

    assert!(editor.highlighted_registration_entities().is_empty());
}

#[test]
fn person_tag_edits_are_searchable() {
    let mut editor = MapEditor::default();
    let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);
    let person_id = create_person(&mut editor, Some(registration_entity));

    assert_eq!(
        editor.update(Message::UpdatePersonField(
            person_id,
            PersonField::Tags,
            "first programmer, countess".to_owned()
        )),
        UpdateOutcome::Changed
    );

    assert_eq!(
        PersonSystem::search(&editor.map_world, "first programmer").len(),
        1
    );
}

#[test]
fn update_reports_only_persistent_model_changes() {
    let mut editor = MapEditor::default();

    assert_eq!(
        editor.update(Message::PersonSearchChanged("Ada".to_owned())),
        UpdateOutcome::Unchanged
    );
    assert_eq!(
        editor.update(Message::PanCamera(Vector::new(4.0, 2.0))),
        UpdateOutcome::Unchanged
    );
    assert_eq!(
        editor.update(Message::CreateRegistrationObject(rectangle_at(0.0, 0.0))),
        UpdateOutcome::Changed
    );
    assert_eq!(
        editor.update(Message::CommitPendingChanges),
        UpdateOutcome::Commit
    );
}
