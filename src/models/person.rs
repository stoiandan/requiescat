use super::{EntityId, PersonDate, PersonId, Tags};

#[derive(Debug, Clone)]
pub struct Person {
    id: PersonId,
    first_name: String,
    last_name: String,
    date_of_birth: PersonDate,
    date_of_decease: Option<PersonDate>,
    registered_entity: Option<EntityId>,
    tags: Tags,
}

impl Person {
    pub fn from_parts(
        id: PersonId,
        first_name: String,
        last_name: String,
        date_of_birth: PersonDate,
        date_of_decease: Option<PersonDate>,
        registered_entity: Option<EntityId>,
        tags: Tags,
    ) -> Self {
        Self {
            id,
            first_name,
            last_name,
            date_of_birth,
            date_of_decease,
            registered_entity,
            tags,
        }
    }

    pub fn id(&self) -> PersonId {
        self.id
    }

    pub fn first_name(&self) -> &str {
        &self.first_name
    }

    pub fn last_name(&self) -> &str {
        &self.last_name
    }

    pub fn date_of_birth(&self) -> &str {
        self.date_of_birth.as_str()
    }

    pub fn date_of_decease_text(&self) -> &str {
        self.date_of_decease
            .as_ref()
            .map(PersonDate::as_str)
            .unwrap_or_default()
    }

    pub fn registered_entity(&self) -> Option<EntityId> {
        self.registered_entity
    }

    pub fn tags(&self) -> &Tags {
        &self.tags
    }

    pub fn tags_text(&self) -> String {
        self.tags.as_text()
    }

    pub fn with_first_name(mut self, value: String) -> Self {
        self.first_name = value;
        self
    }

    pub fn with_last_name(mut self, value: String) -> Self {
        self.last_name = value;
        self
    }

    pub fn with_date_of_birth(mut self, value: PersonDate) -> Self {
        self.date_of_birth = value;
        self
    }

    pub fn with_date_of_decease(mut self, value: Option<PersonDate>) -> Self {
        self.date_of_decease = value;
        self
    }

    pub fn with_tags(mut self, value: Tags) -> Self {
        self.tags = value;
        self
    }

    pub fn registered_to_entity(mut self, entity_id: EntityId) -> Self {
        self.registered_entity = Some(entity_id);
        self
    }

    pub fn unregistered_from_entity(mut self) -> Self {
        self.registered_entity = None;
        self
    }

    pub fn display_name(&self) -> String {
        format!("{} {}", self.first_name.trim(), self.last_name.trim())
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();

        if query.is_empty() {
            return true;
        }

        self.first_name.to_lowercase().contains(&query)
            || self.last_name.to_lowercase().contains(&query)
            || self.date_of_birth.as_str().to_lowercase().contains(&query)
            || self.date_of_decease_text().to_lowercase().contains(&query)
            || self.tags.matches_query(&query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_trims_first_and_last_name() {
        let person = Person::from_parts(
            PersonId::new(1),
            " Ada ".to_owned(),
            " Lovelace ".to_owned(),
            PersonDate::parse("10-12-1815").unwrap(),
            None,
            None,
            Tags::default(),
        );

        assert_eq!(person.display_name(), "Ada Lovelace");
    }

    #[test]
    fn matches_query_searches_identity_and_dates_case_insensitively() {
        let person = Person::from_parts(
            PersonId::new(1),
            "Ada".to_owned(),
            "Lovelace".to_owned(),
            PersonDate::parse("10-12-1815").unwrap(),
            Some(PersonDate::parse("27-11-1852").unwrap()),
            None,
            Tags::default(),
        );

        assert!(person.matches_query(""));
        assert!(person.matches_query("lovelace"));
        assert!(person.matches_query("ADA"));
        assert!(person.matches_query("27-11-1852"));
        assert!(person.matches_query("27-11"));
        assert!(person.matches_query("1852"));
        assert!(!person.matches_query("hopper"));
    }

    #[test]
    fn assigned_and_unassigned_return_updated_people_without_changing_the_original() {
        let person = Person::from_parts(
            PersonId::new(1),
            "Ada".to_owned(),
            "Lovelace".to_owned(),
            PersonDate::parse("10-12-1815").unwrap(),
            None,
            None,
            Tags::default(),
        );
        let registration_entity = EntityId::new(7);

        let assigned = person.clone().registered_to_entity(registration_entity);
        let unassigned = assigned.clone().unregistered_from_entity();

        assert_eq!(person.registered_entity(), None);
        assert_eq!(assigned.registered_entity(), Some(registration_entity));
        assert_eq!(unassigned.registered_entity(), None);
    }
}
