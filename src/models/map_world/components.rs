use iced::Point;

use crate::models::{MapObjectGps, MapObjectRectangle, Tags};

#[derive(Debug, Clone, Copy)]
pub(super) struct GeometryComponent {
    pub(super) rectangle: MapObjectRectangle,
    pub(super) rotation_degrees: f32,
}

impl GeometryComponent {
    pub(super) fn new(rectangle: MapObjectRectangle, rotation_degrees: f32) -> Self {
        Self {
            rectangle,
            rotation_degrees: normalize_rotation(rotation_degrees),
        }
    }

    pub(super) fn contains(&self, point: Point) -> bool {
        self.rectangle
            .contains_rotated(point, self.rotation_degrees)
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct PersonRegistrationComponent {
    pub(super) gps: Option<MapObjectGps>,
    pub(super) tags: Tags,
}

pub(super) fn normalize_rotation(rotation_degrees: f32) -> f32 {
    rotation_degrees.rem_euclid(360.0)
}
