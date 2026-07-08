use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapObjectStyle {
    Wall,
    Road,
}

impl MapObjectStyle {
    pub const DEFAULT: Self = Self::Wall;

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Road => "road",
        }
    }

    fn from_storage_value(value: &str) -> Option<Self> {
        match value {
            "wall" => Some(Self::Wall),
            "road" => Some(Self::Road),
            _ => None,
        }
    }
}

impl Default for MapObjectStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl FromStr for MapObjectStyle {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_storage_value(value).ok_or(())
    }
}
