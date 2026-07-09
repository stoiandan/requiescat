use super::map_editor::{GpsAxis, NewPersonField};
use crate::models::{EntityId, EntitySnapshot, MapObjectGps, PersonDate, Tags};

#[derive(Debug, Clone, Default)]
pub(super) struct NewPersonDraft {
    pub(super) first_name: String,
    pub(super) last_name: String,
    pub(super) date_of_birth: String,
    pub(super) date_of_decease: String,
    pub(super) tags: String,
    pub(super) registration_entity: Option<EntityId>,
}

pub(super) struct NewPersonDetails {
    pub(super) first_name: String,
    pub(super) last_name: String,
    pub(super) date_of_birth: PersonDate,
    pub(super) date_of_decease: Option<PersonDate>,
    pub(super) tags: Tags,
}

#[derive(Debug, Clone, Default)]
pub(super) struct PersonEditDraft {
    pub(super) first_name: Option<String>,
    pub(super) last_name: Option<String>,
    pub(super) date_of_birth: Option<String>,
    pub(super) date_of_decease: Option<String>,
    pub(super) tags: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct MapObjectGpsEditDraft {
    pub(super) latitude: String,
    pub(super) longitude: String,
}

impl NewPersonDraft {
    pub(super) fn set(&mut self, field: NewPersonField, value: String) {
        match field {
            NewPersonField::FirstName => self.first_name = value,
            NewPersonField::LastName => self.last_name = value,
            NewPersonField::DateOfBirth => self.date_of_birth = value,
            NewPersonField::DateOfDecease => self.date_of_decease = value,
            NewPersonField::Tags => self.tags = value,
        }
    }

    pub(super) fn details(&self) -> Option<NewPersonDetails> {
        let first_name = non_empty_trimmed(&self.first_name)?;
        let last_name = non_empty_trimmed(&self.last_name)?;
        let date_of_birth = PersonDate::parse(&self.date_of_birth).ok()?;
        let date_of_decease = parse_optional_person_date(&self.date_of_decease)?;

        Some(NewPersonDetails {
            first_name,
            last_name,
            date_of_birth,
            date_of_decease,
            tags: Tags::parse(&self.tags),
        })
    }
}

impl PersonEditDraft {
    pub(super) fn with_first_name(self, value: String) -> (Self, Option<String>) {
        let parsed = (!value.trim().is_empty()).then(|| value.clone());
        (
            Self {
                first_name: Some(value),
                ..self
            },
            parsed,
        )
    }

    pub(super) fn with_last_name(self, value: String) -> (Self, Option<String>) {
        let parsed = (!value.trim().is_empty()).then(|| value.clone());
        (
            Self {
                last_name: Some(value),
                ..self
            },
            parsed,
        )
    }

    pub(super) fn with_date_of_birth(self, value: String) -> (Self, Option<PersonDate>) {
        let parsed = PersonDate::parse(&value).ok();
        (
            Self {
                date_of_birth: Some(value),
                ..self
            },
            parsed,
        )
    }

    pub(super) fn with_date_of_decease(self, value: String) -> (Self, Option<Option<PersonDate>>) {
        let parsed = parse_optional_person_date(&value);
        (
            Self {
                date_of_decease: Some(value),
                ..self
            },
            parsed,
        )
    }

    pub(super) fn with_tags(self, value: String) -> (Self, Option<Tags>) {
        let parsed = Tags::parse(&value);
        (
            Self {
                tags: Some(value),
                ..self
            },
            Some(parsed),
        )
    }
}

impl MapObjectGpsEditDraft {
    pub(super) fn for_registration_object(grave: &EntitySnapshot, draft: Option<&Self>) -> Self {
        if let Some(draft) = draft {
            return draft.clone();
        }

        grave.gps.map_or_else(Self::default, |gps| Self {
            latitude: gps.latitude_text(),
            longitude: gps.longitude_text(),
        })
    }

    pub(super) fn gps(&self) -> Option<Option<MapObjectGps>> {
        if self.latitude.trim().is_empty() && self.longitude.trim().is_empty() {
            Some(None)
        } else {
            MapObjectGps::parse_parts(&self.latitude, &self.longitude)
                .ok()
                .map(Some)
        }
    }

    pub(super) fn set(&mut self, axis: GpsAxis, value: String) {
        match axis {
            GpsAxis::Latitude => self.latitude = value,
            GpsAxis::Longitude => self.longitude = value,
        }
    }
}

fn non_empty_trimmed(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn parse_optional_person_date(value: &str) -> Option<Option<PersonDate>> {
    if value.trim().is_empty() {
        Some(None)
    } else {
        PersonDate::parse(value).ok().map(Some)
    }
}
