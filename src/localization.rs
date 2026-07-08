use std::borrow::Cow;
use std::fmt;
use std::fs;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::{LanguageIdentifier, langid};

const ENGLISH: &str = include_str!("../locales/en.ftl");
const ROMANIAN: &str = include_str!("../locales/ro.ftl");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Romanian,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Romanian];

    fn locale(self) -> LanguageIdentifier {
        match self {
            Self::English => langid!("en"),
            Self::Romanian => langid!("ro"),
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::English => ENGLISH,
            Self::Romanian => ROMANIAN,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Romanian => "ro",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code.trim() {
            "en" => Some(Self::English),
            "ro" => Some(Self::Romanian),
            _ => None,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::English => "English",
            Self::Romanian => "Română",
        })
    }
}

pub struct Localizer {
    language: Language,
    bundle: FluentBundle<FluentResource>,
}

impl Localizer {
    pub fn new(language: Language) -> Self {
        let resource =
            FluentResource::try_new(language.source().to_owned()).unwrap_or_else(|(_, errors)| {
                panic!("invalid {:?} Fluent catalog: {errors:?}", language)
            });
        let mut bundle = FluentBundle::new(vec![language.locale()]);
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .unwrap_or_else(|errors| panic!("invalid {:?} Fluent messages: {errors:?}", language));

        Self { language, bundle }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn set_language(&mut self, language: Language) {
        if self.language != language {
            *self = Self::new(language);
            save_preferred_language(language);
        }
    }

    pub fn text(&self, id: MessageId) -> String {
        self.format(id, None)
    }

    pub fn count(&self, id: MessageId, count: usize) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        self.format(id, Some(&args))
    }

    pub fn value<'a>(
        &self,
        id: MessageId,
        name: &'static str,
        value: impl Into<FluentValue<'a>>,
    ) -> String {
        let mut args = FluentArgs::new();
        args.set(name, value);
        self.format(id, Some(&args))
    }

    fn format(&self, id: MessageId, args: Option<&FluentArgs<'_>>) -> String {
        let key = id.as_str();
        let Some(message) = self.bundle.get_message(key) else {
            return key.to_owned();
        };
        let Some(pattern) = message.value() else {
            return key.to_owned();
        };

        let mut errors = Vec::new();
        let value: Cow<'_, str> = self.bundle.format_pattern(pattern, args, &mut errors);
        value.into_owned()
    }
}

impl Default for Localizer {
    fn default() -> Self {
        Self::new(preferred_language())
    }
}

fn preferred_language() -> Language {
    let Ok(path) = crate::persistence::application_data_directory() else {
        return Language::default();
    };

    fs::read_to_string(path.join("language"))
        .ok()
        .and_then(|code| Language::from_code(&code))
        .unwrap_or_default()
}

fn save_preferred_language(language: Language) {
    let Ok(directory) = crate::persistence::application_data_directory() else {
        return;
    };

    if fs::create_dir_all(&directory).is_ok() {
        let _ = fs::write(directory.join("language"), language.code());
    }
}

macro_rules! message_ids {
    ($($variant:ident => $key:literal,)+) => {
        #[derive(Debug, Clone, Copy)]
        pub enum MessageId {
            $($variant,)+
        }

        impl MessageId {
            fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $key,)+
                }
            }
        }
    };
}

message_ids! {
    UnsavedChanges => "unsaved-changes",
    LanguageMenu => "language-menu",
    AppMenuFile => "app-menu-file",
    AppMenuEdit => "app-menu-edit",
    AppMenuView => "app-menu-view",
    AppMenuNewPerson => "app-menu-new-person",
    AppMenuExportDb => "app-menu-export-db",
    AppMenuExportPdf => "app-menu-export-pdf",
    AppMenuDuplicateLastGrave => "app-menu-duplicate-last-grave",
    AppMenuPersonDirectory => "app-menu-person-directory",
    AppMenuGraveDirectory => "app-menu-grave-directory",
    UnknownWindow => "unknown-window",
    PersonDirectoryTitle => "person-directory-title",
    GraveDirectoryTitle => "grave-directory-title",
    NewPersonTitle => "new-person-title",
    PersonDetailsTitle => "person-details-title",
    CemeteryLibraryTitle => "cemetery-library-title",
    LibraryEmpty => "library-empty",
    LibraryCount => "library-count",
    BrandTagline => "brand-tagline",
    BrandDescription => "brand-description",
    WelcomeBack => "welcome-back",
    WelcomeBackDescription => "welcome-back-description",
    CreateNewCemetery => "create-new-cemetery",
    ImportCemetery => "import-cemetery",
    Cemeteries => "cemeteries",
    OpenCemetery => "open-cemetery",
    ExportCemetery => "export-cemetery",
    ExportNamedCemetery => "export-named-cemetery",
    CreateCemetery => "create-cemetery",
    CreateCemeteryDescription => "create-cemetery-description",
    CemeteryName => "cemetery-name",
    BackToMenu => "back-to-menu",
    CemeteryLibrary => "cemetery-library",
    ChooseCemetery => "choose-cemetery",
    NoCemeteries => "no-cemeteries",
    SqliteCemetery => "sqlite-cemetery",
    Open => "open",
    Delete => "delete",
    Cancel => "cancel",
    ConfirmDeleteCemeteryTitle => "confirm-delete-cemetery-title",
    ConfirmDeleteCemeteryDescription => "confirm-delete-cemetery-description",
    Person => "person",
    PersonNotFound => "person-not-found",
    WillAddToGrave => "will-add-to-grave",
    WillCreateUnassigned => "will-create-unassigned",
    AddPerson => "add-person",
    FirstName => "first-name",
    LastName => "last-name",
    DateOfBirthExample => "date-of-birth-example",
    DateOfDeceaseExample => "date-of-decease-example",
    DateOfBirth => "date-of-birth",
    DateOfDecease => "date-of-decease",
    MapObject => "grave",
    MapObjectGps => "grave-gps",
    Latitude => "latitude",
    Longitude => "longitude",
    Tags => "tags",
    AddTag => "add-tag",
    ConfirmRemoveTagTitle => "confirm-remove-tag-title",
    ConfirmRemoveTagDescription => "confirm-remove-tag-description",
    GraveCanvas => "grave-canvas",
    NoPersonsAssociated => "no-persons-associated",
    Graves => "graves",
    Persons => "persons",
    SearchPeople => "search-people",
    SearchGraves => "search-graves",
    GoToGrave => "go-to-grave",
    Unassign => "unassign",
    Assign => "assign",
    Born => "born",
    ToolSelect => "tool-select",
    ToolDraw => "tool-draw",
    ToolStampGrave => "tool-stamp-grave",
    ToolDelimiter => "tool-delimiter",
    ToolDelimiterWall => "tool-delimiter-wall",
    ToolDelimiterRoad => "tool-delimiter-road",
    ToolGrab => "tool-grab",
    ToolGrid => "tool-grid",
    ToolErase => "tool-erase",
    ToolMapObjectColor => "tool-grave-color",
    ToolColorSwatch => "tool-color-swatch",
    FileFilterSqliteCemetery => "file-filter-sqlite-cemetery",
    FileFilterPdf => "file-filter-pdf",
    PdfExportSubtitle => "pdf-export-subtitle",
    EmptyPdfMap => "empty-pdf-map",
    PdfExportFooter => "pdf-export-footer",
    CouldNotLoadCemetery => "could-not-load-cemetery",
    LibraryUnavailable => "library-unavailable",
    CemeteryImported => "cemetery-imported",
    CouldNotImportCemetery => "could-not-import-cemetery",
    CouldNotCreateCemetery => "could-not-create-cemetery",
    CemeteryDeleted => "cemetery-deleted",
    CouldNotDeleteCemetery => "could-not-delete-cemetery",
    ExportSaveFailed => "export-save-failed",
    CemeteryExported => "cemetery-exported",
    CouldNotExportCemetery => "could-not-export-cemetery",
    CemeteryPdfExported => "cemetery-pdf-exported",
    CouldNotExportCemeteryPdf => "could-not-export-cemetery-pdf",
    CouldNotRefreshCemeteries => "could-not-refresh-cemeteries",
    SaveFailed => "save-failed",
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_romanian_plural_categories() {
        let localizer = Localizer::new(Language::Romanian);

        assert_eq!(
            localizer.count(MessageId::LibraryCount, 1),
            "Un cimitir în bibliotecă"
        );
        assert_eq!(
            localizer.count(MessageId::LibraryCount, 2),
            "2 cimitire în bibliotecă"
        );
        assert_eq!(
            localizer.count(MessageId::LibraryCount, 20),
            "20 de cimitire în bibliotecă"
        );
    }

    #[test]
    fn interpolates_named_values() {
        let localizer = Localizer::new(Language::English);

        assert_eq!(
            localizer.value(MessageId::ExportNamedCemetery, "name", "Central"),
            "Export Central"
        );
    }
}
