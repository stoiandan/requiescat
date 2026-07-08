use super::{EntityId, MapObjectGps, MapObjectRectangle, MapObjectStyle, Tags};

#[derive(Debug, Clone)]
pub struct MapObject {
    id: EntityId,
    rectangle: MapObjectRectangle,
    color: MapObjectColor,
    rotation_degrees: f32,
    gps: Option<MapObjectGps>,
    tags: Tags,
    style: Option<MapObjectStyle>,
}

impl MapObject {
    pub fn with_color(self, color: MapObjectColor) -> Self {
        Self { color, ..self }
    }

    pub fn new(id: EntityId, rectangle: MapObjectRectangle, color: MapObjectColor) -> Self {
        Self {
            id,
            rectangle,
            color,
            rotation_degrees: 0.0,
            gps: None,
            tags: Tags::default(),
            style: None,
        }
    }

    pub fn styled(
        id: EntityId,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
        rotation_degrees: f32,
        style: MapObjectStyle,
    ) -> Self {
        Self {
            id,
            rectangle,
            color,
            rotation_degrees,
            gps: None,
            tags: Tags::default(),
            style: Some(style),
        }
    }

    pub fn from_parts(
        id: EntityId,
        rectangle: MapObjectRectangle,
        color: MapObjectColor,
        rotation_degrees: f32,
        gps: Option<MapObjectGps>,
        tags: Tags,
        style: Option<MapObjectStyle>,
    ) -> Self {
        Self {
            id,
            rectangle,
            color,
            rotation_degrees,
            gps,
            tags,
            style,
        }
    }

    pub fn id(&self) -> EntityId {
        self.id
    }

    pub fn rectangle(&self) -> MapObjectRectangle {
        self.rectangle
    }

    pub fn color(&self) -> MapObjectColor {
        self.color
    }

    pub fn rotation_degrees(&self) -> f32 {
        self.rotation_degrees
    }

    pub fn gps(&self) -> Option<MapObjectGps> {
        self.gps
    }

    pub fn with_gps(self, gps: Option<MapObjectGps>) -> Self {
        Self { gps, ..self }
    }

    pub fn tags(&self) -> &Tags {
        &self.tags
    }

    pub fn tags_text(&self) -> String {
        self.tags.as_text()
    }

    pub fn with_tags(self, tags: Tags) -> Self {
        Self { tags, ..self }
    }

    pub fn style(&self) -> MapObjectStyle {
        self.style.unwrap_or_default()
    }

    pub fn has_style(&self) -> bool {
        self.style.is_some()
    }

    pub fn matches_tag_query(&self, query: &str) -> bool {
        let query = query.trim();

        query.is_empty() || self.tags.matches_query(query)
    }
}

pub fn normalize_rotation(rotation_degrees: f32) -> f32 {
    rotation_degrees.rem_euclid(360.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapObjectColor {
    red: u8,
    green: u8,
    blue: u8,
}

impl MapObjectColor {
    pub const DEFAULT: Self = Self::from_rgb8(166, 31, 40);
    pub const PALETTE: [Self; 6] = [
        Self::from_rgb8(166, 31, 40),
        Self::from_rgb8(218, 128, 40),
        Self::from_rgb8(203, 176, 54),
        Self::from_rgb8(71, 141, 86),
        Self::from_rgb8(50, 123, 171),
        Self::from_rgb8(122, 77, 161),
    ];

    pub const fn from_rgb8(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    pub fn to_iced(self) -> iced::Color {
        iced::Color::from_rgb8(self.red, self.green, self.blue)
    }

    pub fn to_rgb8(self) -> (u8, u8, u8) {
        (self.red, self.green, self.blue)
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }

    pub fn from_hex(value: &str) -> Option<Self> {
        let value = value.strip_prefix('#').unwrap_or(value);
        if value.len() != 6 {
            return None;
        }

        let red = u8::from_str_radix(&value[0..2], 16).ok()?;
        let green = u8::from_str_radix(&value[2..4], 16).ok()?;
        let blue = u8::from_str_radix(&value[4..6], 16).ok()?;
        Some(Self::from_rgb8(red, green, blue))
    }
}

impl Default for MapObjectColor {
    fn default() -> Self {
        Self::DEFAULT
    }
}
