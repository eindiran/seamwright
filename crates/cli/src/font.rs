//! Fonts for the texts of a style: finding them, measuring with them, and their outlines.

use std::sync::Arc;

use anyhow::{Context, anyhow, bail};
use kurbo::{Affine, BezPath, Point};
use skrifa::instance::{Location, LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider};

use crate::style::{Role, Style, is_font_file};

/// One font at one weight.
#[derive(Clone)]
pub(crate) struct Font {
    pub family: String,
    pub weight: u16,
    pub data: Arc<Vec<u8>>,
    /// The font's place in a collection file.
    pub index: u32,
    /// True when none of the fonts that were asked for is there.
    pub is_stand_in: bool,
}

/// The font of every text role.
#[derive(Clone)]
pub(crate) struct Fonts([Font; 5]);

impl Fonts {
    pub fn load(style: &Style) -> anyhow::Result<Self> {
        let mut installed = fontdb::Database::new();
        installed.load_system_fonts();
        let find = |role: Role| {
            let text = style.text.of(role);
            Font::find(&text.font, text.weight, &installed)
                .with_context(|| format!("in text.{}", role.name()))
        };
        Ok(Self([
            find(Role::Header)?,
            find(Role::Title)?,
            find(Role::Body)?,
            find(Role::Letter)?,
            find(Role::Note)?,
        ]))
    }

    pub fn of(&self, role: Role) -> &Font {
        &self.0[role as usize]
    }
}

impl Font {
    /// The first of the named fonts that is there. A single name has to be there. A list that has
    /// none is a wish, so any font with letters will do.
    fn find(names: &[String], weight: u16, installed: &fontdb::Database) -> anyhow::Result<Self> {
        let query = |families: &[fontdb::Family]| {
            installed.query(&fontdb::Query {
                families,
                weight: fontdb::Weight(weight),
                ..fontdb::Query::default()
            })
        };
        let load = |family: &str, id| {
            let found = installed.with_face_data(id, |data, index| (data.to_vec(), index));
            let (data, index) = found.with_context(|| format!("reading the font \"{family}\""))?;
            Self::new(family, weight, data, index)
        };
        for name in names {
            if is_font_file(name) {
                let data =
                    std::fs::read(name).with_context(|| format!("reading the font {name}"))?;
                return Self::new(&family_in(&data).unwrap_or_default(), weight, data, 0)
                    .with_context(|| format!("in the font {name}"));
            }
            if let Some(id) = query(&[fontdb::Family::Name(name)]) {
                return load(name, id);
            }
        }
        if let [only] = names {
            bail!(
                "no font \"{only}\" is installed. Give the family as the system lists it, or the path of a .ttf or .otf file"
            );
        }
        let any = query(&[fontdb::Family::Monospace, fontdb::Family::SansSerif]);
        let any = any.or(installed
            .faces()
            .find(|f| f.style == fontdb::Style::Normal)
            .map(|f| f.id));
        let id = any.ok_or_else(|| anyhow!("no fonts are installed. Name a font file instead"))?;
        let name = installed
            .face(id)
            .and_then(|f| f.families.first().map(|(name, _)| name.clone()));
        let found = load(name.as_deref().unwrap_or("monospace"), id)?;
        Ok(Self {
            is_stand_in: true,
            ..found
        })
    }

    fn new(family: &str, weight: u16, data: Vec<u8>, index: u32) -> anyhow::Result<Self> {
        if FontRef::from_index(&data, index).is_err() {
            bail!("\"{family}\" is not a font that can be read");
        }
        Ok(Self {
            family: family.to_owned(),
            weight,
            data: Arc::new(data),
            index,
            is_stand_in: false,
        })
    }

    fn read(&self) -> (FontRef<'_>, Location) {
        let font = FontRef::from_index(&self.data, self.index);
        let font = font.expect("the font was read once before");
        // A font with fixed weights has no such axis, and stays as it is.
        let place = font.axes().location([("wght", f32::from(self.weight))]);
        (font, place)
    }

    /// The width of a text on one line.
    pub fn width(&self, text: &str, size: f64) -> f64 {
        let (font, place) = self.read();
        let em = units(&font);
        let (letters, metrics) = (font.charmap(), font.glyph_metrics(Size::unscaled(), &place));
        let advance = |c: char| {
            let glyph = letters.map(c).unwrap_or_default();
            f64::from(metrics.advance_width(glyph).unwrap_or(0.0))
        };
        text.chars().map(advance).sum::<f64>() * size / em
    }

    /// The height of a capital letter.
    pub fn capital(&self, size: f64) -> f64 {
        let (font, place) = self.read();
        let height = font
            .metrics(Size::unscaled(), &place)
            .cap_height
            .filter(|h| *h > 0.0);
        height.map_or(0.7, |h| f64::from(h) / units(&font)) * size
    }

    /// The letters of a text as one shape, with y pointing up. `at` is the start of its baseline,
    /// and `angle` turns it around that point.
    pub fn outline(&self, text: &str, size: f64, at: Point, angle: f64) -> BezPath {
        let (font, location) = self.read();
        let (letters, metrics) = (
            font.charmap(),
            font.glyph_metrics(Size::unscaled(), &location),
        );
        let shapes = font.outline_glyphs();
        let scale = size / units(&font);
        let place = Affine::translate(at.to_vec2()) * Affine::rotate(angle) * Affine::scale(scale);
        let mut out = BezPath::new();
        let mut walked = 0.0;
        for c in text.chars() {
            let glyph = letters.map(c).unwrap_or_default();
            let mut letter = Outline(BezPath::new());
            if let Some(shape) = shapes.get(glyph) {
                // A letter that the font cannot draw leaves its space empty.
                let _ = shape.draw(
                    DrawSettings::unhinted(Size::unscaled(), &location),
                    &mut letter,
                );
            }
            out.extend(place * Affine::translate((walked, 0.0)) * letter.0);
            walked += f64::from(metrics.advance_width(glyph).unwrap_or(0.0));
        }
        out
    }
}

/// The size of the square that a font's letters are drawn in. Letters are read in these units,
/// because a font read at a small size has its points rounded.
fn units(font: &FontRef) -> f64 {
    f64::from(
        font.metrics(Size::unscaled(), LocationRef::default())
            .units_per_em,
    )
}

/// The family name that a font file gives itself.
fn family_in(data: &[u8]) -> Option<String> {
    let font = FontRef::from_index(data, 0).ok()?;
    let names = font.localized_strings(StringId::FAMILY_NAME);
    names.english_or_first().map(|name| name.chars().collect())
}

struct Outline(BezPath);

fn point(x: f32, y: f32) -> Point {
    Point::new(x.into(), y.into())
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(point(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(point(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(point(x1, y1), point(x, y));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.curve_to(point(x1, y1), point(x2, y2), point(x, y));
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

#[cfg(test)]
mod tests {
    use kurbo::Shape;

    use super::*;

    fn installed() -> fontdb::Database {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        database
    }

    #[test]
    fn a_text_is_as_wide_as_its_outline() {
        let list = ["No Such Font".to_owned(), "Arial".to_owned()];
        let font = Font::find(&list, 400, &installed()).unwrap();
        let shape = font
            .outline("HIH", 10.0, Point::new(5.0, 3.0), 0.0)
            .bounding_box();
        // The outline leaves out the space at both sides of the text, which is about a tenth.
        let width = font.width("HIH", 10.0);
        assert!(
            (shape.width() - width).abs() < 0.12 * width,
            "{shape:?} and {width}"
        );
        assert!(
            (shape.height() - font.capital(10.0)).abs() < 0.1,
            "{shape:?}"
        );
        assert!((shape.y0 - 3.0).abs() < 0.05);
    }

    #[test]
    fn a_single_font_has_to_be_installed() {
        let found = Font::find(&["No Such Font".to_owned()], 400, &installed());
        let error = found.err().unwrap();
        assert!(
            error
                .to_string()
                .contains("no font \"No Such Font\" is installed")
        );
    }
}
