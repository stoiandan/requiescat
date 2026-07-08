use std::collections::HashMap;

use super::Camera;
use super::drafts::{MapObjectGpsEditDraft, NewPersonDraft, PersonEditDraft};
use super::map_canvas::LocalizedMapCanvas;
use super::{Tool, Toolbar, ToolbarAction};
use iced::widget::{
    button, canvas, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Background, Border, Color, Element, Length, Point, Shadow, Theme, Vector};

use crate::localization::{Localizer, MessageId};
use crate::models::{EntityId, MapObjectRectangle, MapWorld, Person, PersonId, Tags};
use crate::screens::ConfirmationDialog;
use crate::theme;

#[derive(Default)]
pub struct MapEditor {
    map_world: MapWorld,
    toolbar: Toolbar,
    camera: Camera,
    selected_registration_entity: Option<EntityId>,
    last_created_registration_object: Option<EntityId>,
    canvas_cursor: Option<Point>,
    selected_person: Option<PersonId>,
    person_search: String,
    registration_search: String,
    new_person: NewPersonDraft,
    person_edits: HashMap<PersonId, PersonEditDraft>,
    map_object_gps_edits: HashMap<EntityId, MapObjectGpsEditDraft>,
    registration_tag_inputs: HashMap<EntityId, String>,
    pending_registration_tag_removal: Option<PendingRegistrationTagRemoval>,
    render_revision: u64,
}

#[derive(Debug, Clone)]
pub enum NewPersonField {
    FirstName,
    LastName,
    DateOfBirth,
    DateOfDecease,
    Tags,
}

#[derive(Debug, Clone, Copy)]
pub enum PersonField {
    FirstName,
    LastName,
    DateOfBirth,
    DateOfDecease,
    Tags,
}

#[derive(Debug, Clone, Copy)]
pub enum GpsAxis {
    Latitude,
    Longitude,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenPersonDetails(PersonId),
    SubmitNewPerson,
    NewPersonFieldChanged(NewPersonField, String),
    CreateRegistrationObject(MapObjectRectangle),
    CreateStyledObject(MapObjectRectangle),
    ToolBarAction(ToolbarAction),
    CanvasCursorChanged(Option<Point>),
    DuplicateLastRegistrationObjectAtCursor,
    EraseRegistrationObject(EntityId),
    EraseStyledObject(EntityId),
    MoveEntity { id: EntityId, delta: iced::Vector },
    RotateEntity { id: EntityId, rotation_degrees: f32 },
    PanCamera(iced::Vector),
    ZoomCamera { cursor: Point, amount: f32 },
    SelectRegistrationObject(Option<EntityId>),
    UpdateRegistrationObjectGps(EntityId, GpsAxis, String),
    RegistrationTagInputChanged(EntityId, String),
    AddRegistrationTags(EntityId),
    RequestRemoveRegistrationTag(EntityId, String),
    CancelRemoveRegistrationTag,
    ConfirmRemoveRegistrationTag(EntityId, String),
    SelectPerson(PersonId),
    PersonSearchChanged(String),
    RegistrationSearchChanged(String),
    RegisterPersonToSelectedEntity(PersonId),
    UnregisterPersonFromEntity(PersonId),
    UpdatePersonField(PersonId, PersonField, String),
    CommitPendingChanges,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOutcome {
    Unchanged,
    Changed,
    DeferredChange,
    Commit,
}

impl MapEditor {
    pub fn from_map_world(map_world: MapWorld) -> Self {
        Self {
            map_world,
            ..Default::default()
        }
    }

    pub fn update(&mut self, message: Message) -> UpdateOutcome {
        match message {
            Message::OpenPersonDetails(_) => UpdateOutcome::Unchanged,
            Message::SubmitNewPerson => {
                if self.submit_new_person() {
                    UpdateOutcome::Changed
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::NewPersonFieldChanged(field, value) => {
                self.new_person.set(field, value);
                UpdateOutcome::Unchanged
            }
            Message::CreateRegistrationObject(rectangle) => {
                let id = self.map_world.spawn_registration_object(
                    rectangle,
                    self.toolbar.selected_registration_entity_color(),
                );
                self.selected_registration_entity = Some(id);
                self.remember_created_registration_object(id);
                self.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::CreateStyledObject(rectangle) => {
                self.map_world.spawn_styled_object(
                    rectangle,
                    self.toolbar.selected_registration_entity_color(),
                    self.toolbar.selected_styled_object_style(),
                );
                self.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::ToolBarAction(action) => {
                let previous_show_grid = self.toolbar.show_grid();
                let previous_rotation_targets = self.rotation_targets();
                self.toolbar.update(action);
                if self.toolbar.show_grid() != previous_show_grid
                    || self.rotation_targets() != previous_rotation_targets
                {
                    self.invalidate_map();
                }
                if let ToolbarAction::SelectMapObjectColor(color) = action
                    && let Some(id) = self.selected_registration_entity()
                {
                    return self.update_registration_object(id, |grave| grave.with_color(color));
                }
                UpdateOutcome::Unchanged
            }
            Message::CanvasCursorChanged(cursor) => {
                self.canvas_cursor = cursor;
                UpdateOutcome::Unchanged
            }
            Message::DuplicateLastRegistrationObjectAtCursor => {
                self.duplicate_last_registration_object_at_cursor()
            }
            Message::EraseRegistrationObject(id) => {
                self.map_world.remove_entity(id);
                if self.selected_registration_entity == Some(id) {
                    self.selected_registration_entity = None;
                }
                self.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::EraseStyledObject(id) => {
                self.map_world.remove_entity(id);
                self.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::MoveEntity { id, delta } => {
                if self.map_world.move_entity(id, delta) {
                    self.invalidate_map();
                    UpdateOutcome::DeferredChange
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::RotateEntity {
                id,
                rotation_degrees,
            } => {
                if self.map_world.rotate_entity(id, rotation_degrees) {
                    self.invalidate_map();
                    UpdateOutcome::DeferredChange
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::PanCamera(delta) => {
                self.camera.pan_by_canvas_delta(delta);
                self.invalidate_map();
                UpdateOutcome::Unchanged
            }
            Message::ZoomCamera { cursor, amount } => {
                self.camera.zoom_at(cursor, amount);
                self.invalidate_map();
                UpdateOutcome::Unchanged
            }
            Message::SelectRegistrationObject(id) => {
                if self.selected_registration_entity != id {
                    self.selected_registration_entity = id;
                    self.invalidate_map();
                }
                UpdateOutcome::Unchanged
            }
            Message::UpdateRegistrationObjectGps(id, axis, value) => {
                self.update_map_object_gps(id, axis, value)
            }
            Message::RegistrationTagInputChanged(id, value) => {
                self.registration_tag_inputs.insert(id, value);
                UpdateOutcome::Unchanged
            }
            Message::AddRegistrationTags(id) => self.add_registration_tags(id),
            Message::RequestRemoveRegistrationTag(id, tag) => {
                if self.map_world.registration_object(id).is_some() {
                    self.pending_registration_tag_removal = Some(PendingRegistrationTagRemoval {
                        registration_entity: id,
                        tag,
                    });
                }
                UpdateOutcome::Unchanged
            }
            Message::CancelRemoveRegistrationTag => {
                self.pending_registration_tag_removal = None;
                UpdateOutcome::Unchanged
            }
            Message::ConfirmRemoveRegistrationTag(id, tag) => {
                self.remove_registration_tag(id, &tag)
            }
            Message::SelectPerson(id) => {
                self.selected_person = Some(id);
                let previous_grave = self.selected_registration_entity;
                self.selected_registration_entity = self
                    .map_world
                    .registered_object_for_person(id)
                    .map(|grave| grave.id());
                if let Some(registration_entity) = self.selected_registration_entity {
                    self.center_camera_on_registration_object(registration_entity);
                }
                if self.selected_registration_entity != previous_grave {
                    self.invalidate_map();
                }
                UpdateOutcome::Unchanged
            }
            Message::PersonSearchChanged(value) => {
                self.person_search = value;
                UpdateOutcome::Unchanged
            }
            Message::RegistrationSearchChanged(value) => {
                self.registration_search = value;
                self.invalidate_map();
                UpdateOutcome::Unchanged
            }
            Message::RegisterPersonToSelectedEntity(person_id) => {
                if let Some(registration_entity) = self.selected_registration_entity {
                    self.map_world
                        .register_person_to_entity(person_id, registration_entity);
                    self.invalidate_map();
                    UpdateOutcome::Changed
                } else {
                    UpdateOutcome::Unchanged
                }
            }
            Message::UnregisterPersonFromEntity(person_id) => {
                self.map_world.unregister_person(person_id);
                self.invalidate_map();
                UpdateOutcome::Changed
            }
            Message::UpdatePersonField(id, field, value) => {
                self.update_person_field(id, field, value)
            }
            Message::CommitPendingChanges => UpdateOutcome::Commit,
        }
    }

    pub fn view<'a>(
        &'a self,
        localizer: &'a Localizer,
        save_status: Option<String>,
    ) -> Element<'a, Message> {
        let selected_registration_entity = self.selected_registration_entity();
        let mut map_row = row![
            canvas(LocalizedMapCanvas {
                editor: self,
                localizer,
            })
            .height(Length::Fill)
            .width(Length::Fill)
        ];

        if let Some(registration_entity) = selected_registration_entity {
            map_row = map_row.push(self.side_panel(localizer, registration_entity));
        }

        let mut footer = row![self.toolbar.view(localizer).map(Message::ToolBarAction)]
            .spacing(8)
            .padding([8, 12]);

        if let Some(status) = save_status {
            footer = footer.push(
                container(text(status).size(12))
                    .padding([6, 10])
                    .align_y(iced::Alignment::Center),
            );
        }

        let content = container(column![map_row.height(Length::Fill), footer])
            .style(|_| container::Style {
                border: iced::Border {
                    color: theme::TEXT_PRIMARY,
                    width: 2.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into();

        if let Some(pending) = &self.pending_registration_tag_removal {
            return ConfirmationDialog::new(
                localizer.text(MessageId::ConfirmRemoveTagTitle),
                localizer.value(
                    MessageId::ConfirmRemoveTagDescription,
                    "tag",
                    pending.tag.as_str(),
                ),
                localizer.text(MessageId::Cancel),
                localizer.text(MessageId::Delete),
                Message::CancelRemoveRegistrationTag,
                Message::ConfirmRemoveRegistrationTag(
                    pending.registration_entity,
                    pending.tag.clone(),
                ),
            )
            .overlay(content);
        }

        content
    }

    pub fn person_directory_view<'a>(&'a self, localizer: &'a Localizer) -> Element<'a, Message> {
        scrolling_surface(self.person_directory(localizer))
    }

    pub fn registration_directory_view<'a>(
        &'a self,
        localizer: &'a Localizer,
    ) -> Element<'a, Message> {
        scrolling_surface(self.registration_directory(localizer))
    }

    pub fn person_details_view<'a>(
        &'a self,
        localizer: &'a Localizer,
        person_id: PersonId,
    ) -> Element<'a, Message> {
        let content = if let Some(person) = self.map_world.person(person_id) {
            column![
                text(localizer.text(MessageId::Person)).size(20),
                self.person_editor(localizer, person)
            ]
            .spacing(12)
            .padding(16)
        } else {
            column![text(localizer.text(MessageId::PersonNotFound)).size(20)].padding(16)
        };

        full_surface(content)
    }

    pub fn new_person_view<'a>(&'a self, localizer: &'a Localizer) -> Element<'a, Message> {
        let registration_label = self
            .new_person
            .registration_entity
            .map(|registration_entity| {
                localizer.value(
                    MessageId::WillAddToGrave,
                    "grave",
                    registration_entity.to_string(),
                )
            })
            .unwrap_or_else(|| localizer.text(MessageId::WillCreateUnassigned));

        let submit = button(text(localizer.text(MessageId::AddPerson))).width(Length::Fill);
        let submit = if self.can_submit_new_person() {
            submit.on_press(Message::SubmitNewPerson)
        } else {
            submit
        };

        full_surface(
            column![
                text(localizer.text(MessageId::NewPersonTitle)).size(20),
                text(registration_label).size(12).style(|_| text::Style {
                    color: Some(theme::TEXT_MUTED),
                }),
                text_input(
                    &localizer.text(MessageId::FirstName),
                    &self.new_person.first_name
                )
                .on_input(|value| Message::NewPersonFieldChanged(NewPersonField::FirstName, value))
                .padding(8),
                text_input(
                    &localizer.text(MessageId::LastName),
                    &self.new_person.last_name
                )
                .on_input(|value| Message::NewPersonFieldChanged(NewPersonField::LastName, value))
                .padding(8),
                text_input(
                    &localizer.text(MessageId::DateOfBirthExample),
                    &self.new_person.date_of_birth
                )
                .on_input(|value| Message::NewPersonFieldChanged(
                    NewPersonField::DateOfBirth,
                    value
                ))
                .padding(8),
                text_input(
                    &localizer.text(MessageId::DateOfDeceaseExample),
                    &self.new_person.date_of_decease
                )
                .on_input(|value| Message::NewPersonFieldChanged(
                    NewPersonField::DateOfDecease,
                    value
                ))
                .padding(8),
                text_input(&localizer.text(MessageId::Tags), &self.new_person.tags)
                    .on_input(|value| Message::NewPersonFieldChanged(NewPersonField::Tags, value))
                    .padding(8),
                submit
            ]
            .spacing(10)
            .padding(16),
        )
    }

    fn side_panel<'a>(
        &'a self,
        localizer: &'a Localizer,
        registration_entity: EntityId,
    ) -> Element<'a, Message> {
        container(scrollable(
            column![self.registration_details(localizer, registration_entity)]
                .spacing(16)
                .padding(14),
        ))
        .width(Length::Fixed(340.0))
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(theme::SURFACE)),
            text_color: Some(theme::TEXT_PRIMARY),
            border: iced::Border {
                color: theme::BORDER,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn registration_details<'a>(
        &'a self,
        localizer: &'a Localizer,
        registration_entity: EntityId,
    ) -> Element<'a, Message> {
        let mut content = column![
            text(localizer.value(
                MessageId::MapObject,
                "grave",
                registration_entity.to_string()
            ))
            .size(18)
        ]
        .spacing(8);

        if let Some(grave) = self.map_world.registration_object(registration_entity) {
            let gps = MapObjectGpsEditDraft::for_registration_object(
                &grave,
                self.map_object_gps_edits.get(&registration_entity),
            );

            content = content
                .push(section_heading(localizer.text(MessageId::MapObjectGps)))
                .push(
                    row![
                        text(localizer.text(MessageId::Latitude))
                            .width(Length::Fixed(82.0))
                            .size(13),
                        text_input(&localizer.text(MessageId::Latitude), &gps.latitude)
                            .on_input(move |value| Message::UpdateRegistrationObjectGps(
                                registration_entity,
                                GpsAxis::Latitude,
                                value
                            ))
                            .padding(8)
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                )
                .push(
                    row![
                        text(localizer.text(MessageId::Longitude))
                            .width(Length::Fixed(82.0))
                            .size(13),
                        text_input(&localizer.text(MessageId::Longitude), &gps.longitude)
                            .on_input(move |value| Message::UpdateRegistrationObjectGps(
                                registration_entity,
                                GpsAxis::Longitude,
                                value
                            ))
                            .padding(8)
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                );
        }

        let people = self.map_world.people_registered_to(registration_entity);

        if people.is_empty() {
            content = content.push(text(localizer.text(MessageId::NoPersonsAssociated)).style(
                |_| text::Style {
                    color: Some(theme::TEXT_MUTED),
                },
            ));
        } else {
            for person in people {
                content = content.push(self.person_editor(localizer, person));
            }
        }

        if let Some(grave) = self.map_world.registration_object(registration_entity) {
            content = content.push(self.registration_tag_editor(
                localizer,
                registration_entity,
                grave.tags().clone(),
            ));
        }

        container(content).into()
    }

    fn registration_tag_editor<'a>(
        &'a self,
        localizer: &'a Localizer,
        registration_entity: EntityId,
        tags: Tags,
    ) -> Element<'a, Message> {
        let input = self
            .registration_tag_inputs
            .get(&registration_entity)
            .map(String::as_str)
            .unwrap_or_default();
        let add_button = button(text(localizer.text(MessageId::AddTag)));
        let add_button = if input.trim().is_empty() {
            add_button
        } else {
            add_button.on_press(Message::AddRegistrationTags(registration_entity))
        };

        let mut content = column![
            section_heading(localizer.text(MessageId::Tags)),
            row![
                text_input(&localizer.text(MessageId::Tags), input)
                    .on_input(move |value| Message::RegistrationTagInputChanged(
                        registration_entity,
                        value
                    ))
                    .on_submit(Message::AddRegistrationTags(registration_entity))
                    .padding(8),
                add_button.padding([8, 12])
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
        ]
        .spacing(8);

        if !tags.is_empty() {
            content = content.push(tag_badges(
                Some(registration_entity),
                tags.values().iter().cloned(),
            ));
        }

        container(content).padding(10).into()
    }

    fn person_directory<'a>(&'a self, localizer: &'a Localizer) -> Element<'a, Message> {
        directory(
            localizer.text(MessageId::Persons),
            localizer.text(MessageId::SearchPeople),
            &self.person_search,
            Message::PersonSearchChanged,
            self.map_world
                .search_people(&self.person_search)
                .into_iter()
                .map(|person| self.person_result(localizer, person)),
        )
    }

    fn registration_directory<'a>(&'a self, localizer: &'a Localizer) -> Element<'a, Message> {
        directory(
            localizer.text(MessageId::Graves),
            localizer.text(MessageId::SearchGraves),
            &self.registration_search,
            Message::RegistrationSearchChanged,
            self.map_world
                .search_registration_objects(&self.registration_search)
                .into_iter()
                .map(|grave| self.registration_result(localizer, grave.id(), grave.tags().clone())),
        )
    }

    fn registration_result<'a>(
        &'a self,
        localizer: &'a Localizer,
        registration_entity: EntityId,
        tags: Tags,
    ) -> Element<'a, Message> {
        let mut details = column![
            text(localizer.value(
                MessageId::MapObject,
                "grave",
                registration_entity.to_string()
            ))
            .size(16)
        ]
        .spacing(6);

        if !tags.is_empty() {
            details = details.push(tag_badges(None, tags.values().iter().cloned()));
        }

        container(
            row![
                details.width(Length::Fill),
                button(text(localizer.text(MessageId::GoToGrave)))
                    .on_press(Message::SelectRegistrationObject(Some(registration_entity)))
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(|_| card_style())
        .into()
    }

    fn person_result<'a>(
        &'a self,
        localizer: &'a Localizer,
        person: &'a Person,
    ) -> Element<'a, Message> {
        let id = person.id();
        let selected_registration_entity = self.selected_registration_entity();

        let info = mouse_area(
            container(
                column![
                    text(person.display_name()).size(16),
                    text(person.date_of_birth().to_owned())
                        .size(12)
                        .style(|_| text::Style {
                            color: Some(theme::TEXT_MUTED),
                        })
                ]
                .spacing(2),
            )
            .width(Length::Fill),
        )
        .on_double_click(Message::OpenPersonDetails(id));

        let mut content = row![info].spacing(8);

        if person.registered_entity().is_some() {
            content = content.push(
                button(text(localizer.text(MessageId::GoToGrave)))
                    .on_press(Message::SelectPerson(id)),
            );
        }

        if selected_registration_entity.is_some() {
            let assignment_action = if person.registered_entity().is_some() {
                button(text(localizer.text(MessageId::Unassign)))
                    .on_press(Message::UnregisterPersonFromEntity(id))
                    .style(danger_button)
            } else {
                button(text(localizer.text(MessageId::Assign)))
                    .on_press(Message::RegisterPersonToSelectedEntity(id))
            };

            content = content.push(assignment_action);
        }

        container(content)
            .width(Length::Fill)
            .padding([10, 12])
            .style(|_| card_style())
            .into()
    }

    fn person_editor<'a>(
        &'a self,
        localizer: &'a Localizer,
        person: &'a Person,
    ) -> Element<'a, Message> {
        let id = person.id();
        let edits = self.person_edits.get(&id);
        let first_name = edits
            .and_then(|edit| edit.first_name.as_deref())
            .unwrap_or_else(|| person.first_name());
        let last_name = edits
            .and_then(|edit| edit.last_name.as_deref())
            .unwrap_or_else(|| person.last_name());
        let date_of_birth = edits
            .and_then(|edit| edit.date_of_birth.as_deref())
            .unwrap_or_else(|| person.date_of_birth());
        let date_of_decease = edits
            .and_then(|edit| edit.date_of_decease.as_deref())
            .unwrap_or_else(|| person.date_of_decease_text());
        let tags = edits
            .and_then(|edit| edit.tags.as_deref())
            .map(str::to_owned)
            .unwrap_or_else(|| person.tags_text());

        let details = column![
            text(person.display_name()).size(16),
            text(localizer.value(MessageId::Born, "date", person.date_of_birth()))
                .size(12)
                .style(|_| text::Style {
                    color: Some(theme::TEXT_MUTED),
                }),
        ]
        .spacing(2);

        let details = if let Some(registration_entity) = person.registered_entity() {
            details.push(
                text(localizer.value(
                    MessageId::MapObject,
                    "grave",
                    registration_entity.to_string(),
                ))
                .size(12)
                .style(|_| text::Style {
                    color: Some(theme::TEXT_MUTED),
                }),
            )
        } else {
            details
        };

        container(
            column![
                details,
                text_input(&localizer.text(MessageId::FirstName), first_name)
                    .on_input(move |value| Message::UpdatePersonField(
                        id,
                        PersonField::FirstName,
                        value
                    ))
                    .padding(7),
                text_input(&localizer.text(MessageId::LastName), last_name)
                    .on_input(move |value| Message::UpdatePersonField(
                        id,
                        PersonField::LastName,
                        value
                    ))
                    .padding(7),
                text_input(&localizer.text(MessageId::DateOfBirth), date_of_birth)
                    .on_input(move |value| Message::UpdatePersonField(
                        id,
                        PersonField::DateOfBirth,
                        value
                    ))
                    .padding(7),
                text_input(&localizer.text(MessageId::DateOfDecease), date_of_decease)
                    .on_input(move |value| Message::UpdatePersonField(
                        id,
                        PersonField::DateOfDecease,
                        value
                    ))
                    .padding(7),
                text_input(&localizer.text(MessageId::Tags), &tags)
                    .on_input(move |value| Message::UpdatePersonField(id, PersonField::Tags, value))
                    .padding(7)
            ]
            .spacing(6),
        )
        .padding(10)
        .style(|_| card_style())
        .into()
    }

    pub fn map_world(&self) -> &MapWorld {
        &self.map_world
    }

    fn update_person_field(
        &mut self,
        id: PersonId,
        field: PersonField,
        value: String,
    ) -> UpdateOutcome {
        match field {
            PersonField::FirstName => self.update_person_draft(
                id,
                value,
                PersonEditDraft::with_first_name,
                Person::with_first_name,
            ),
            PersonField::LastName => self.update_person_draft(
                id,
                value,
                PersonEditDraft::with_last_name,
                Person::with_last_name,
            ),
            PersonField::DateOfBirth => self.update_person_draft(
                id,
                value,
                PersonEditDraft::with_date_of_birth,
                Person::with_date_of_birth,
            ),
            PersonField::DateOfDecease => self.update_person_draft(
                id,
                value,
                PersonEditDraft::with_date_of_decease,
                Person::with_date_of_decease,
            ),
            PersonField::Tags => {
                self.update_person_draft(id, value, PersonEditDraft::with_tags, Person::with_tags)
            }
        }
    }

    fn update_person_draft<Value>(
        &mut self,
        id: PersonId,
        value: String,
        draft_update: impl FnOnce(PersonEditDraft, String) -> (PersonEditDraft, Option<Value>),
        person_update: impl FnOnce(Person, Value) -> Person,
    ) -> UpdateOutcome {
        let draft = self.person_edits.remove(&id).unwrap_or_default();
        let (draft, parsed) = draft_update(draft, value);
        self.person_edits.insert(id, draft);

        let Some(parsed) = parsed else {
            return UpdateOutcome::Unchanged;
        };

        self.update_person(id, |person| person_update(person, parsed))
    }

    fn update_person(
        &mut self,
        id: PersonId,
        update: impl FnOnce(Person) -> Person,
    ) -> UpdateOutcome {
        if self.map_world.update_person(id, update) {
            self.invalidate_map();
            UpdateOutcome::Changed
        } else {
            UpdateOutcome::Unchanged
        }
    }

    fn update_map_object_gps(
        &mut self,
        id: EntityId,
        axis: GpsAxis,
        value: String,
    ) -> UpdateOutcome {
        let Some(grave) = self.map_world.registration_object(id) else {
            return UpdateOutcome::Unchanged;
        };

        let mut draft = MapObjectGpsEditDraft::for_registration_object(
            &grave,
            self.map_object_gps_edits.get(&id),
        );
        draft.set(axis, value);
        self.update_map_object_gps_draft(id, draft)
    }

    fn update_map_object_gps_draft(
        &mut self,
        id: EntityId,
        draft: MapObjectGpsEditDraft,
    ) -> UpdateOutcome {
        self.map_object_gps_edits.insert(id, draft.clone());

        let Some(gps) = draft.gps() else {
            return UpdateOutcome::Unchanged;
        };

        if self.update_registration_object(id, |grave| grave.with_gps(gps))
            == UpdateOutcome::Changed
        {
            self.map_object_gps_edits.remove(&id);
            UpdateOutcome::Changed
        } else {
            UpdateOutcome::Unchanged
        }
    }

    fn add_registration_tags(&mut self, id: EntityId) -> UpdateOutcome {
        let Some(grave) = self.map_world.registration_object(id) else {
            return UpdateOutcome::Unchanged;
        };

        let input = self
            .registration_tag_inputs
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let new_tags = Tags::parse(&input);
        if new_tags.is_empty() {
            return UpdateOutcome::Unchanged;
        }

        let tags = grave.tags().merged(&new_tags);
        self.registration_tag_inputs.remove(&id);
        self.update_registration_object(id, |grave| grave.with_tags(tags))
    }

    fn remove_registration_tag(&mut self, id: EntityId, tag: &str) -> UpdateOutcome {
        let Some(grave) = self.map_world.registration_object(id) else {
            self.pending_registration_tag_removal = None;
            return UpdateOutcome::Unchanged;
        };

        let tags = grave.tags().without(tag);
        self.pending_registration_tag_removal = None;
        self.update_registration_object(id, |grave| grave.with_tags(tags))
    }

    fn update_registration_object(
        &mut self,
        id: EntityId,
        update: impl FnOnce(crate::models::MapObject) -> crate::models::MapObject,
    ) -> UpdateOutcome {
        if self.map_world.update_registration_object(id, update) {
            self.invalidate_map();
            UpdateOutcome::Changed
        } else {
            UpdateOutcome::Unchanged
        }
    }

    pub(super) fn camera(&self) -> Camera {
        self.camera
    }

    pub(super) fn selected_registration_entity(&self) -> Option<EntityId> {
        self.selected_registration_entity
            .filter(|id| self.map_world.registration_object(*id).is_some())
    }

    pub(super) fn highlighted_registration_entities(&self) -> Vec<EntityId> {
        if self.registration_search.trim().is_empty() {
            Vec::new()
        } else {
            self.map_world
                .search_registration_objects(&self.registration_search)
                .into_iter()
                .map(|grave| grave.id())
                .collect()
        }
    }

    pub fn clear_registration_search(&mut self) {
        if !self.registration_search.is_empty() {
            self.registration_search.clear();
            self.invalidate_map();
        }
    }

    pub fn prepare_new_person(&mut self) {
        self.new_person = NewPersonDraft {
            registration_entity: self.selected_registration_entity(),
            ..Default::default()
        };
    }

    pub fn can_submit_new_person(&self) -> bool {
        self.new_person.details().is_some()
    }

    pub fn submit_new_person(&mut self) -> bool {
        let Some(details) = self.new_person.details() else {
            return false;
        };

        let id = self.map_world.create_person_with_details(
            details.first_name,
            details.last_name,
            details.date_of_birth,
            details.date_of_decease,
            self.new_person.registration_entity,
            details.tags,
        );

        self.selected_person = Some(id);
        self.selected_registration_entity = self.new_person.registration_entity;
        self.new_person = NewPersonDraft::default();
        self.invalidate_map();

        true
    }

    pub fn can_duplicate_last_registration_object(&self) -> bool {
        self.last_created_registration_object().is_some()
    }

    fn center_camera_on_registration_object(&mut self, registration_entity: EntityId) {
        if let Some(grave) = self.map_world.registration_object(registration_entity) {
            self.camera.center_on(grave.rectangle().center());
            self.invalidate_map();
        }
    }

    fn duplicate_last_registration_object_at_cursor(&mut self) -> UpdateOutcome {
        let (Some(last_created_registration_object), Some(top_left)) =
            (self.last_created_registration_object(), self.canvas_cursor)
        else {
            return UpdateOutcome::Unchanged;
        };

        let rectangle = MapObjectRectangle::from_top_left_size(
            top_left,
            last_created_registration_object.rectangle().size(),
        );
        let id = self
            .map_world
            .spawn_registration_object(rectangle, last_created_registration_object.color());
        self.map_world
            .rotate_entity(id, last_created_registration_object.rotation_degrees());
        self.selected_registration_entity = Some(id);
        self.remember_created_registration_object(id);
        self.invalidate_map();

        UpdateOutcome::Changed
    }

    fn remember_created_registration_object(&mut self, id: EntityId) {
        self.last_created_registration_object = Some(id);
    }

    fn last_created_registration_object(&self) -> Option<crate::models::MapObject> {
        self.last_created_registration_object
            .and_then(|id| self.map_world.registration_object(id))
    }

    pub(super) fn selected_tool(&self) -> Tool {
        self.toolbar.selected_tool()
    }

    pub(super) fn show_grid(&self) -> bool {
        self.toolbar.show_grid()
    }

    pub(super) fn selected_styled_object_style(&self) -> crate::models::MapObjectStyle {
        self.toolbar.selected_styled_object_style()
    }

    pub(super) fn selected_registration_entity_color(&self) -> crate::models::MapObjectColor {
        self.toolbar.selected_registration_entity_color()
    }

    pub(super) fn render_revision(&self) -> u64 {
        self.render_revision
    }

    pub(super) fn object_at(&self, point: Point) -> Option<EntityId> {
        self.map_world.entity_at(point)
    }

    pub(super) fn rotation_targets(&self) -> Vec<EntityId> {
        if !matches!(self.selected_tool(), Tool::Grab) {
            return Vec::new();
        }

        self.map_world.entities()
    }

    pub(super) fn rotation_handle_position(&self, id: EntityId) -> Option<Point> {
        let (rectangle, rotation_degrees) = self.map_world.entity_geometry(id)?;
        let handle_offset = 24.0 / self.camera.zoom.max(0.1);

        Some(rectangle.point_at_rotated(
            rectangle.size().width / 2.0,
            -handle_offset,
            rotation_degrees,
        ))
    }

    pub(super) fn rotation_degrees_for_cursor(
        &self,
        id: EntityId,
        world_cursor: Point,
    ) -> Option<f32> {
        let center = self.map_world.entity_geometry(id)?.0.center();
        let delta = world_cursor - center;

        Some(delta.y.atan2(delta.x).to_degrees() + 90.0)
    }

    fn invalidate_map(&mut self) {
        self.render_revision = self.render_revision.saturating_add(1);
    }
}

#[derive(Debug, Clone)]
struct PendingRegistrationTagRemoval {
    registration_entity: EntityId,
    tag: String,
}

fn full_surface<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| surface_style())
        .into()
}

fn scrolling_surface<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    full_surface(scrollable(column![content].spacing(16).padding(14)))
}

fn surface_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(theme::SURFACE)),
        text_color: Some(theme::TEXT_PRIMARY),
        ..Default::default()
    }
}

fn card_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(theme::SURFACE_RAISED)),
        border: Border {
            color: theme::BORDER,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..surface_style()
    }
}

fn directory<'a>(
    title: String,
    placeholder: String,
    search: &'a str,
    on_search: impl Fn(String) -> Message + 'a,
    results: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        column![
            text(title).size(18),
            text_input(&placeholder, search)
                .on_input(on_search)
                .padding(8)
        ]
        .spacing(8)
        .extend(results),
    )
    .into()
}

fn section_heading<'a>(value: String) -> iced::widget::Text<'a> {
    text(value).size(14).style(|_| text::Style {
        color: Some(theme::TEXT_MUTED),
    })
}

fn tag_badges<'a>(
    registration_entity: Option<EntityId>,
    tags: impl IntoIterator<Item = String>,
) -> Element<'a, Message> {
    row(tags
        .into_iter()
        .map(|tag| tag_badge(registration_entity, tag)))
    .spacing(6)
    .wrap()
    .vertical_spacing(6)
    .into()
}

fn tag_badge<'a>(registration_entity: Option<EntityId>, tag: String) -> Element<'a, Message> {
    let content: Element<'a, Message> = if let Some(registration_entity) = registration_entity {
        row![
            text(tag.clone()).size(12),
            button(text("x").size(11))
                .padding([0, 4])
                .style(tag_remove_button)
                .on_press(Message::RequestRemoveRegistrationTag(
                    registration_entity,
                    tag
                ))
        ]
        .spacing(4)
        .align_y(iced::Alignment::Start)
        .into()
    } else {
        text(tag).size(12).into()
    };

    container(content)
        .padding([5, if registration_entity.is_some() { 6 } else { 8 }])
        .style(|_| tag_badge_style())
        .into()
}

fn tag_badge_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(theme::ACCENT_REST)),
        text_color: Some(theme::TEXT_PRIMARY),
        border: Border {
            color: theme::BORDER_STRONG,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

fn tag_remove_button(_: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered => theme::DANGER,
            button::Status::Pressed => theme::DANGER_PRESSED,
            button::Status::Disabled | button::Status::Active => Color::TRANSPARENT,
        })),
        text_color: Color::WHITE,
        border: Border {
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn danger_button(_: &Theme, status: button::Status) -> button::Style {
    let pressed = status == button::Status::Pressed;
    let hovered = status == button::Status::Hovered;

    button::Style {
        background: Some(Background::Color(if pressed {
            theme::DANGER_PRESSED
        } else if hovered {
            theme::DANGER_HOVER
        } else {
            theme::DANGER
        })),
        text_color: Color::WHITE,
        border: Border {
            color: theme::DANGER_BORDER,
            width: 1.0,
            radius: 4.0.into(),
        },
        shadow: Shadow {
            color: theme::SHADOW,
            offset: if pressed {
                Vector::new(0.0, 1.0)
            } else {
                Vector::new(0.0, 2.0)
            },
            blur_radius: 2.0,
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use iced::Size;

    use crate::models::{MapObjectColor, PersonDate};

    use super::*;

    fn rectangle_at(x: f32, y: f32) -> MapObjectRectangle {
        MapObjectRectangle::from_top_left_size(Point::new(x, y), Size::new(40.0, 20.0))
    }

    fn create_person(editor: &mut MapEditor, registration_entity: Option<EntityId>) -> PersonId {
        editor.map_world.create_person_with_details(
            "Ada".to_owned(),
            "Lovelace".to_owned(),
            PersonDate::parse("10-12-1815").unwrap(),
            None,
            registration_entity,
            Tags::default(),
        )
    }

    fn create_registration_object(editor: &mut MapEditor, x: f32, y: f32) -> EntityId {
        editor
            .map_world
            .spawn_registration_object(rectangle_at(x, y), MapObjectColor::default())
    }

    fn registration_tags(editor: &MapEditor, registration_entity: EntityId) -> Option<String> {
        editor
            .map_world
            .registration_object(registration_entity)
            .map(|grave| grave.tags_text())
    }

    #[test]
    fn assign_person_to_selected_registration_entity_requires_a_selected_registration_entity() {
        let mut editor = MapEditor::default();
        let registration_entity = create_registration_object(&mut editor, 0.0, 0.0);
        let person_id = create_person(&mut editor, None);

        editor.update(Message::RegisterPersonToSelectedEntity(person_id));

        assert_eq!(
            editor
                .map_world
                .person(person_id)
                .and_then(Person::registered_entity),
            None
        );

        editor.update(Message::SelectRegistrationObject(Some(registration_entity)));
        editor.update(Message::RegisterPersonToSelectedEntity(person_id));

        assert_eq!(
            editor
                .map_world
                .person(person_id)
                .and_then(Person::registered_entity),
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
            editor
                .map_world
                .person(person_id)
                .and_then(Person::registered_entity),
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
            editor
                .map_world
                .person(person_id)
                .map(Person::date_of_birth),
            Some("10-12-1815")
        );

        editor.update(Message::UpdatePersonField(
            person_id,
            PersonField::DateOfBirth,
            "10-12-1816".to_owned(),
        ));

        assert_eq!(
            editor
                .map_world
                .person(person_id)
                .map(Person::date_of_birth),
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

        assert_eq!(editor.map_world.registration_objects()[0].color(), color);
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
        assert_eq!(editor.map_world.registration_objects().len(), 1);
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

        let duplicated = editor
            .map_world
            .registration_object(EntityId::new(2))
            .unwrap();
        assert_eq!(duplicated.rectangle().top_left(), Point::new(100.0, 200.0));
        assert_eq!(duplicated.rectangle().size(), rectangle_at(0.0, 0.0).size());
        assert_eq!(duplicated.color(), color);
        assert_eq!(duplicated.rotation_degrees(), 35.0);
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

        assert_eq!(editor.map_world.styled_objects()[0].color(), color);
        assert_eq!(
            editor.map_world.styled_objects()[0].style(),
            crate::models::MapObjectStyle::Road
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
            editor
                .map_world
                .registration_object(registration_entity)
                .and_then(|grave| grave.gps()),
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
            editor
                .map_world
                .registration_object(registration_entity)
                .and_then(|grave| grave.gps())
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
            editor
                .map_world
                .registration_object(registration_entity)
                .and_then(|grave| grave.gps()),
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
        editor
            .map_world
            .update_registration_object(matching, |grave| {
                grave.with_tags(Tags::parse("family plot, veteran"))
            });
        editor
            .map_world
            .update_registration_object(other, |grave| grave.with_tags(Tags::parse("unmarked")));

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

        assert_eq!(editor.map_world.search_people("first programmer").len(), 1);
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
}
