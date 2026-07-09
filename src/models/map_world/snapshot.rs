use crate::models::{
    EntityId, MapObjectColor, MapObjectGps, MapObjectRectangle, MapObjectStyle, Tags,
};

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub id: EntityId,
    pub rectangle: MapObjectRectangle,
    pub color: MapObjectColor,
    pub rotation_degrees: f32,
    pub gps: Option<MapObjectGps>,
    pub tags: Tags,
    pub style: Option<MapObjectStyle>,
}
