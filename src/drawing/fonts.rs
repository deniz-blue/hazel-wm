use std::{collections::HashMap, fmt, path::PathBuf};

use cosmic_text::{FamilyOwned, FontSystem, fontdb};

const SANS_SERIF_CANDIDATES: [&str; 6] = ["Noto Sans", "DejaVu Sans", "Liberation Sans", "Open Sans", "Adwaita Sans", "Cantarell"];
const SERIF_CANDIDATES: [&str; 4] = ["Noto Serif", "DejaVu Serif", "Liberation Serif", "Times New Roman"];
const MONOSPACE_CANDIDATES: [&str; 5] = ["Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono", "Adwaita Mono", "Courier New"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontSource {
    Family(String),
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontSpec {
    pub source: FontSource,
    pub size: f32,
    pub weight: u16,
}

impl Default for FontSpec {
    fn default() -> Self {
        Self { source: FontSource::Family("sans-serif".to_owned()), size: 14.0, weight: 400 }
    }
}

#[derive(Debug)]
pub struct NotAFontFile(PathBuf);

impl fmt::Display for NotAFontFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is not a font file", self.0.display())
    }
}

impl std::error::Error for NotAFontFile {}

#[derive(Default)]
pub(super) struct FontLibrary {
    system: Option<FontSystem>,
    family_of_file: HashMap<PathBuf, String>,
}

impl FontLibrary {
    pub(super) fn system(&mut self) -> &mut FontSystem {
        self.system.get_or_insert_with(installed_fonts)
    }

    pub(super) fn count(&mut self) -> usize {
        self.system().db().faces().count()
    }

    pub(super) fn family(&mut self, source: &FontSource) -> Result<FamilyOwned, NotAFontFile> {
        match source {
            FontSource::Family(name) => Ok(match name.to_ascii_lowercase().as_str() {
                "sans-serif" => FamilyOwned::SansSerif,
                "serif" => FamilyOwned::Serif,
                "monospace" => FamilyOwned::Monospace,
                _ => FamilyOwned::Name(name.as_str().into()),
            }),
            FontSource::File(path) => {
                if let Some(name) = self.family_of_file.get(path) {
                    return Ok(FamilyOwned::Name(name.as_str().into()));
                }
                let database = self.system().db_mut();
                let ids = database.load_font_source(fontdb::Source::File(path.clone()));
                let name = ids
                    .first()
                    .and_then(|id| database.face(*id))
                    .and_then(|face| face.families.first())
                    .map(|(family, _)| family.clone())
                    .ok_or_else(|| NotAFontFile(path.clone()))?;
                self.family_of_file.insert(path.clone(), name.clone());
                Ok(FamilyOwned::Name(name.as_str().into()))
            }
        }
    }
}

fn first_installed(database: &fontdb::Database, candidates: &[&str]) -> Option<String> {
    candidates.iter().find(|name| database.faces().any(|face| face.families.iter().any(|(family, _)| family == *name))).map(|name| (*name).to_owned())
}

fn installed_fonts() -> FontSystem {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    if let Some(family) = first_installed(&database, &SANS_SERIF_CANDIDATES) {
        database.set_sans_serif_family(family);
    }
    if let Some(family) = first_installed(&database, &SERIF_CANDIDATES) {
        database.set_serif_family(family);
    }
    if let Some(family) = first_installed(&database, &MONOSPACE_CANDIDATES) {
        database.set_monospace_family(family);
    }
    FontSystem::new_with_locale_and_db("en-US".to_owned(), database)
}
