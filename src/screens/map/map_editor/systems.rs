use crate::models::map_world::systems::{
    EntitySystem, PersonSystem, RegistrationSystem, StyledObjectSystem, TransformSystem,
};

use super::{MapEditor, Message, PendingRegistrationTagRemoval, ToolbarAction, UpdateOutcome};

pub(super) struct EditorUpdateSystem;

impl EditorUpdateSystem {
    pub(super) fn update(editor: &mut MapEditor, message: Message) -> UpdateOutcome {
        match message {
            Message::OpenPersonDetails(_) => UpdateOutcome::Unchanged,
            Message::SubmitNewPerson => {
                if editor.submit_new_person() {
                    UpdateOutcome::Changed
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::NewPersonFieldChanged(field, value) => {
                editor.new_person.set(field, value);
                UpdateOutcome::Unchanged
            }
            Message::CreateRegistrationObject(rectangle) => {
                let id = RegistrationSystem::spawn(
                    &mut editor.map_world,
                    rectangle,
                    editor.toolbar.selected_registration_entity_color(),
                );
                editor.selected_registration_entity = Some(id);
                editor.remember_created_registration_object(id);
                editor.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::CreateStyledObject(rectangle) => {
                StyledObjectSystem::spawn(
                    &mut editor.map_world,
                    rectangle,
                    editor.toolbar.selected_registration_entity_color(),
                    editor.toolbar.selected_styled_object_style(),
                );
                editor.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::ToolBarAction(action) => {
                let previous_show_grid = editor.toolbar.show_grid();
                let previous_rotation_targets = editor.rotation_targets();
                editor.toolbar.update(action);
                if editor.toolbar.show_grid() != previous_show_grid
                    || editor.rotation_targets() != previous_rotation_targets
                {
                    editor.invalidate_map();
                }
                if let ToolbarAction::SelectMapObjectColor(color) = action
                    && let Some(id) = editor.selected_registration_entity()
                {
                    return editor.commit_registration_color(id, color);
                }
                UpdateOutcome::Unchanged
            }
            Message::CanvasCursorChanged(cursor) => {
                editor.canvas_cursor = cursor;
                UpdateOutcome::Unchanged
            }
            Message::DuplicateLastRegistrationObjectAtCursor => {
                editor.duplicate_last_registration_object_at_cursor()
            }
            Message::EraseRegistrationObject(id) => {
                EntitySystem::remove(&mut editor.map_world, id);
                if editor.selected_registration_entity == Some(id) {
                    editor.selected_registration_entity = None;
                }
                editor.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::EraseStyledObject(id) => {
                EntitySystem::remove(&mut editor.map_world, id);
                editor.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::MoveEntity { id, delta } => {
                if TransformSystem::move_entity(&mut editor.map_world, id, delta) {
                    editor.invalidate_map();
                    UpdateOutcome::DeferredChange
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::RotateEntity {
                id,
                rotation_degrees,
            } => {
                if TransformSystem::rotate_entity(&mut editor.map_world, id, rotation_degrees) {
                    editor.invalidate_map();
                    UpdateOutcome::DeferredChange
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::PanCamera(delta) => {
                editor.camera.pan_by_canvas_delta(delta);
                editor.invalidate_map();
                UpdateOutcome::Unchanged
            }
            Message::ZoomCamera { cursor, amount } => {
                editor.camera.zoom_at(cursor, amount);
                editor.invalidate_map();
                UpdateOutcome::Unchanged
            }
            Message::SelectRegistrationObject(id) => {
                if editor.selected_registration_entity != id {
                    editor.selected_registration_entity = id;
                    editor.invalidate_map();
                }
                UpdateOutcome::Unchanged
            }
            Message::UpdateRegistrationObjectGps(id, axis, value) => {
                editor.update_map_object_gps(id, axis, value)
            }
            Message::RegistrationTagInputChanged(id, value) => {
                editor.registration_tag_inputs.insert(id, value);
                UpdateOutcome::Unchanged
            }
            Message::AddRegistrationTags(id) => editor.add_registration_tags(id),
            Message::RequestRemoveRegistrationTag(id, tag) => {
                if RegistrationSystem::object(&editor.map_world, id).is_some() {
                    editor.pending_registration_tag_removal = Some(PendingRegistrationTagRemoval {
                        registration_entity: id,
                        tag,
                    });
                }
                UpdateOutcome::Unchanged
            }
            Message::CancelRemoveRegistrationTag => {
                editor.pending_registration_tag_removal = None;
                UpdateOutcome::Unchanged
            }
            Message::ConfirmRemoveRegistrationTag(id, tag) => {
                editor.remove_registration_tag(id, &tag)
            }
            Message::SelectPerson(id) => {
                editor.selected_person = Some(id);
                let previous_grave = editor.selected_registration_entity;
                editor.selected_registration_entity =
                    PersonSystem::registered_object(&editor.map_world, id).map(|grave| grave.id);
                if let Some(registration_entity) = editor.selected_registration_entity {
                    editor.center_camera_on_registration_object(registration_entity);
                }
                if editor.selected_registration_entity != previous_grave {
                    editor.invalidate_map();
                }
                UpdateOutcome::Unchanged
            }
            Message::PersonSearchChanged(value) => {
                editor.person_search = value;
                UpdateOutcome::Unchanged
            }
            Message::RegistrationSearchChanged(value) => {
                editor.registration_search = value;
                editor.invalidate_map();
                UpdateOutcome::Unchanged
            }
            Message::RegisterPersonToSelectedEntity(person_id) => {
                if let Some(registration_entity) = editor.selected_registration_entity {
                    PersonSystem::register_to_entity(
                        &mut editor.map_world,
                        person_id,
                        registration_entity,
                    );
                    editor.invalidate_map();
                    UpdateOutcome::Changed
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::UnregisterPersonFromEntity(person_id) => {
                PersonSystem::unregister(&mut editor.map_world, person_id);
                editor.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::UpdatePersonField(id, field, value) => {
                editor.update_person_field(id, field, value)
            }
            Message::CommitPendingChanges => UpdateOutcome::Commit,
        }
    }
}
