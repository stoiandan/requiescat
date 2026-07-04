use super::{DelimiterId, GraveId, GraveRectangle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapObjectId {
    Grave(GraveId),
    Delimiter(DelimiterId),
}

#[derive(Debug, Clone, Copy)]
pub struct MapObjectGeometry {
    rectangle: GraveRectangle,
    rotation_degrees: f32,
}

impl MapObjectGeometry {
    pub fn new(rectangle: GraveRectangle, rotation_degrees: f32) -> Self {
        Self {
            rectangle,
            rotation_degrees,
        }
    }

    pub fn rectangle(self) -> GraveRectangle {
        self.rectangle
    }

    pub fn rotation_degrees(self) -> f32 {
        self.rotation_degrees
    }
}
