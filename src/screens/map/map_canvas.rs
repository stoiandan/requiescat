use std::cell::Cell;

use iced::widget::canvas;
use iced::{Point, Renderer, Theme};

use super::Tool;
use super::drawing;
use super::interaction;
use super::map_editor::{MapEditor, Message};
use crate::localization::{Language, Localizer, MessageId};
use crate::models::EntityId;

pub struct CanvasState {
    pub(super) drag: DragState,
    map_cache: canvas::Cache<Renderer>,
    map_cache_key: Cell<Option<MapCacheKey>>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            drag: DragState::default(),
            map_cache: canvas::Cache::new(),
            map_cache_key: Cell::new(None),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) enum DragState {
    #[default]
    None,
    Drawing {
        start: Point,
        current: Point,
    },
    Panning {
        previous_cursor: Point,
    },
    MovingObject {
        id: EntityId,
        previous_cursor: Point,
    },
    RotatingObject {
        id: EntityId,
    },
}

impl CanvasState {
    pub fn left_pressed_at(&self) -> Option<Point> {
        match self.drag {
            DragState::Drawing { start, .. } => Some(start),
            _ => None,
        }
    }

    pub fn current_drag_position(&self) -> Option<Point> {
        match self.drag {
            DragState::Drawing { current, .. } => Some(current),
            _ => None,
        }
    }
}

pub(super) struct LocalizedMapCanvas<'a> {
    pub(super) editor: &'a MapEditor,
    pub(super) localizer: &'a Localizer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MapCacheKey {
    render_revision: u64,
    zoom: u32,
    offset_x: u32,
    offset_y: u32,
    selected_registration_entity: Option<EntityId>,
    show_grid: bool,
    language: Language,
}

impl MapCacheKey {
    fn new(editor: &MapEditor, language: Language) -> Self {
        let camera = editor.camera();

        Self {
            render_revision: editor.render_revision(),
            zoom: camera.zoom.to_bits(),
            offset_x: camera.offset.x.to_bits(),
            offset_y: camera.offset.y.to_bits(),
            selected_registration_entity: editor.selected_registration_entity(),
            show_grid: editor.show_grid(),
            language,
        }
    }
}

impl canvas::Program<Message> for LocalizedMapCanvas<'_> {
    type State = CanvasState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _: &Theme,
        bounds: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let cache_key = MapCacheKey::new(self.editor, self.localizer.language());
        if state.map_cache_key.get() != Some(cache_key) {
            state.map_cache.clear();
            state.map_cache_key.set(Some(cache_key));
        }

        let map = state.map_cache.draw(renderer, bounds.size(), |frame| {
            if self.editor.show_grid() {
                drawing::grid(frame, &self.editor.camera(), bounds);
            }

            drawing::styled_objects(
                frame,
                self.editor.map_world(),
                &self.editor.camera(),
                bounds,
            );

            drawing::registration_objects(
                frame,
                self.editor.map_world(),
                &self.editor.camera(),
                bounds,
                self.editor.selected_registration_entity(),
                &self.editor.highlighted_registration_entities(),
                |registration_entity| {
                    self.localizer.value(
                        MessageId::GraveCanvas,
                        "grave",
                        registration_entity.to_string(),
                    )
                },
            );
        });

        if state.current_drag_position().is_some() || !self.editor.rotation_targets().is_empty() {
            let mut preview = canvas::Frame::new(renderer, bounds.size());
            match self.editor.selected_tool() {
                Tool::Draw => {
                    drawing::registration_object_preview(&mut preview, state, &self.editor.camera())
                }
                Tool::DrawStyledObject => drawing::styled_object_preview(
                    &mut preview,
                    state,
                    &self.editor.camera(),
                    self.editor.selected_styled_object_style(),
                    self.editor.selected_registration_entity_color().to_iced(),
                ),
                _ => {}
            }
            drawing::rotation_handles(&mut preview, self.editor);
            vec![map, preview.into_geometry()]
        } else {
            vec![map]
        }
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        interaction::handle_event(self.editor, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        _bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        match self.editor.selected_tool() {
            Tool::Select => iced::mouse::Interaction::Pointer,
            Tool::Draw | Tool::StampRegistrationObject | Tool::DrawStyledObject => {
                iced::mouse::Interaction::Crosshair
            }
            Tool::Grab => match state.drag {
                DragState::Panning { .. }
                | DragState::MovingObject { .. }
                | DragState::RotatingObject { .. } => iced::mouse::Interaction::Grabbing,
                _ => iced::mouse::Interaction::Grab,
            },
            Tool::Erase => iced::mouse::Interaction::NoDrop,
        }
    }
}
