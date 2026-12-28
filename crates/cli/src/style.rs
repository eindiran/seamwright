//! How patterns look: colors, lines, fonts, and boxes.
//!
//! The defaults are in `styles/studio.toml`, which lists and explains every setting. Another style
//! holds only what it changes.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, anyhow, bail};
use serde::{Deserialize, Deserializer, de::Error as _};

/// Name, contents.
const BUILT_IN: [(&str, &str); 3] = [
    ("studio", include_str!("../styles/studio.toml")),
    ("mono", include_str!("../styles/mono.toml")),
    ("blueprint", include_str!("../styles/blueprint.toml")),
];

pub(crate) type Rgb = [u8; 3];

/// A color, or nothing for what is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Paint(pub Option<Rgb>);

impl<'de> Deserialize<'de> for Paint {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        if text == "none" {
            return Ok(Self(None));
        }
        let digits = text.strip_prefix('#').filter(|d| d.is_ascii());
        let byte = |hex: &str| u8::from_str_radix(hex, 16).ok();
        let rgb = digits.and_then(|d| match d.len() {
            3 => Some([0, 1, 2].map(|i| byte(&d[i..=i].repeat(2)))),
            6 => Some([0, 2, 4].map(|i| byte(&d[i..i + 2]))),
            _ => None,
        });
        match rgb {
            Some([Some(r), Some(g), Some(b)]) => Ok(Self(Some([r, g, b]))),
            _ => Err(D::Error::custom(format!(
                "\"{text}\" is no color. Write it as \"#c2412d\", or \"none\""
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Allowance {
    /// A lighter shade of the piece's own color.
    Tint,
    Paint(Paint),
}

impl<'de> Deserialize<'de> for Allowance {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let value = toml::Value::deserialize(from)?;
        if value.as_str() == Some("tint") {
            return Ok(Self::Tint);
        }
        let paint = Paint::deserialize(value).map_err(D::Error::custom)?;
        Ok(Self::Paint(paint))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Style {
    pub page: Page,
    pub header: Header,
    pub pieces: Pieces,
    pub lines: Lines,
    pub sizes: SizeLines,
    pub notches: Notches,
    pub text: Texts,
    pub boxes: Boxes,
    pub title: Title,
    pub show: Show,
    pub svg: Svg,
    #[serde(default)]
    pub materials: BTreeMap<String, Material>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Page {
    pub color: Paint,
    pub gap: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Header {
    pub show: bool,
    pub legend: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pieces {
    pub palette: Vec<Paint>,
    pub allowance: Allowance,
    pub print: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Line {
    pub color: Paint,
    pub width: f64,
    pub dash: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lines {
    pub cut: Line,
    pub sew: Line,
    pub dart: Line,
    pub fold: Line,
    pub notch: Line,
    pub grain: Line,
    pub mark: Line,
}

impl Lines {
    fn all_mut(&mut self) -> [(&'static str, &mut Line); 7] {
        [
            ("cut", &mut self.cut),
            ("sew", &mut self.sew),
            ("dart", &mut self.dart),
            ("fold", &mut self.fold),
            ("notch", &mut self.notch),
            ("grain", &mut self.grain),
            ("mark", &mut self.mark),
        ]
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SizeLines {
    pub colors: Vec<Paint>,
    pub dashes: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NotchShape {
    Line,
    Triangle,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Notches {
    pub shape: NotchShape,
    pub size: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Case {
    AsWritten,
    Upper,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Text {
    #[serde(deserialize_with = "one_or_many")]
    pub font: Vec<String>,
    pub weight: u16,
    pub size: f64,
    pub color: Paint,
    #[serde(default = "as_written")]
    pub case: Case,
}

/// One name, or a list of names to try in order.
fn one_or_many<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Names {
        One(String),
        Many(Vec<String>),
    }
    match Names::deserialize(from) {
        Ok(Names::One(name)) => Ok(vec![name]),
        Ok(Names::Many(names)) if !names.is_empty() => Ok(names),
        _ => Err(D::Error::custom("a font is a name, or a list of names")),
    }
}

fn as_written() -> Case {
    Case::AsWritten
}

/// What a text is for. Each has its own style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Header,
    Title,
    Body,
    Letter,
    Note,
}

impl Role {
    pub const ALL: [Self; 5] = [
        Self::Header,
        Self::Title,
        Self::Body,
        Self::Letter,
        Self::Note,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Title => "title",
            Self::Body => "body",
            Self::Letter => "letter",
            Self::Note => "note",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Texts {
    pub header: Text,
    pub title: Text,
    pub body: Text,
    pub letter: Text,
    pub note: Text,
}

impl Texts {
    pub fn of(&self, role: Role) -> &Text {
        match role {
            Role::Header => &self.header,
            Role::Title => &self.title,
            Role::Body => &self.body,
            Role::Letter => &self.letter,
            Role::Note => &self.note,
        }
    }

    fn of_mut(&mut self, role: Role) -> &mut Text {
        match role {
            Role::Header => &mut self.header,
            Role::Title => &mut self.title,
            Role::Body => &mut self.body,
            Role::Letter => &mut self.letter,
            Role::Note => &mut self.note,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BoxStyle {
    pub fill: Paint,
    pub border: Paint,
    pub border_width: f64,
    pub radius: f64,
    pub padding: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Boxes {
    pub title: BoxStyle,
    pub letter: BoxStyle,
    pub note: BoxStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TitleLine {
    Name,
    Cut,
    Pieces,
    Size,
    Design,
    /// The style's own `title.text`, such as the name of a shop.
    Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Title {
    pub lines: Vec<TitleLine>,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a separate switch in the style file"
)]
pub(crate) struct Show {
    pub sewing_line: bool,
    pub letters: bool,
    pub grain: bool,
    pub marks: bool,
    pub notes: bool,
    pub edges: bool,
    pub sizes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SvgText {
    Outlines,
    Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Svg {
    pub text: SvgText,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Material {
    pub color: Paint,
}

/// A style that comes with the program, as text.
#[must_use]
pub fn built_in(name: &str) -> Option<&'static str> {
    let found = BUILT_IN.iter().find(|(known, _)| *known == name);
    found.map(|(_, text)| *text)
}

#[must_use]
pub fn built_in_names() -> Vec<&'static str> {
    BUILT_IN.iter().map(|(name, _)| *name).collect()
}

/// Puts the settings of one table over those of another.
fn lay_over(under: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (under.get_mut(&key), value) {
            (Some(toml::Value::Table(below)), toml::Value::Table(above)) => lay_over(below, above),
            (_, value) => {
                under.insert(key, value);
            }
        }
    }
}

impl Style {
    /// A style by the name of a built-in one, or from a file.
    pub fn load(name_or_file: &str) -> anyhow::Result<Self> {
        if let Some(text) = built_in(name_or_file) {
            return Self::read(text, Path::new(""));
        }
        let path = Path::new(name_or_file);
        let text = std::fs::read_to_string(path).with_context(|| {
            format!(
                "reading the style {name_or_file}. The built-in styles are {}",
                built_in_names().join(", ")
            )
        })?;
        let folder = path.parent().unwrap_or(Path::new(""));
        Self::read(&text, folder).with_context(|| format!("in the style {name_or_file}"))
    }

    fn read(text: &str, folder: &Path) -> anyhow::Result<Self> {
        let mut own: toml::Table = text.parse()?;
        let base = match own.remove("base") {
            None => "studio".to_owned(),
            Some(toml::Value::String(name)) => name,
            Some(other) => bail!("base is {other}, but has to be the name of a style"),
        };
        let mut all: toml::Table = built_in("studio").context("studio is built in")?.parse()?;
        if base != "studio" {
            let text = built_in(&base).ok_or_else(|| {
                let known = built_in_names().join(", ");
                anyhow!("there is no style \"{base}\" to use as the base. There are {known}")
            })?;
            lay_over(&mut all, text.parse()?);
        }
        lay_over(&mut all, own);
        let mut style: Self = all.try_into()?;
        for role in Role::ALL {
            for font in style
                .text
                .of_mut(role)
                .font
                .iter_mut()
                .filter(|f| is_font_file(f))
            {
                *font = folder.join(&*font).to_string_lossy().into_owned();
            }
        }
        style.check()?;
        Ok(style)
    }

    fn check(&mut self) -> anyhow::Result<()> {
        let positive = |what: String, value: f64| {
            (value.is_finite() && value > 0.0)
                .then_some(())
                .ok_or_else(|| anyhow!("{what} is {value}, but has to be more than 0"))
        };
        let not_negative = |what: String, value: f64| {
            (value.is_finite() && value >= 0.0)
                .then_some(())
                .ok_or_else(|| anyhow!("{what} is {value}, but cannot be negative"))
        };
        for (name, line) in self.lines.all_mut() {
            not_negative(format!("lines.{name}.width"), line.width)?;
            if line.dash.len() % 2 == 1 {
                bail!("lines.{name}.dash needs a gap for every stretch of ink, so an even count");
            }
            for part in &line.dash {
                positive(format!("a part of lines.{name}.dash"), *part)?;
            }
        }
        if self.sizes.colors.is_empty() || self.sizes.dashes.is_empty() {
            bail!("sizes.colors and sizes.dashes need at least one entry each");
        }
        if self.sizes.colors.iter().any(|c| c.0.is_none()) {
            bail!("sizes.colors has \"none\", but nobody can cut along a line that is not there");
        }
        for dash in &self.sizes.dashes {
            if dash.len() % 2 == 1 {
                bail!(
                    "a list in sizes.dashes needs a gap for every stretch of ink, so an even count"
                );
            }
            for part in dash {
                positive("a part of sizes.dashes".into(), *part)?;
            }
        }
        for role in Role::ALL {
            positive(
                format!("text.{}.size", role.name()),
                self.text.of(role).size,
            )?;
        }
        let boxes = [
            ("title", &self.boxes.title),
            ("letter", &self.boxes.letter),
            ("note", &self.boxes.note),
        ];
        for (name, style) in boxes {
            not_negative(format!("boxes.{name}.padding"), style.padding)?;
            not_negative(format!("boxes.{name}.radius"), style.radius)?;
            not_negative(format!("boxes.{name}.border_width"), style.border_width)?;
        }
        if self.lines.cut.color.0.is_none() || self.lines.cut.width <= 0.0 {
            bail!(
                "lines.cut needs a color and a width: nobody can cut along a line that is not there"
            );
        }
        if self.pieces.palette.is_empty() {
            bail!("pieces.palette needs at least one color, or \"none\"");
        }
        not_negative("page.gap".into(), self.page.gap)?;
        positive("notches.size".into(), self.notches.size)
    }

    /// The same look with larger letters, lines, and boxes, for a picture that is shown small.
    pub fn scaled(&self, by: f64) -> Self {
        let mut out = self.clone();
        for (_, line) in out.lines.all_mut() {
            line.width *= by;
            line.dash.iter_mut().for_each(|part| *part *= by);
        }
        for part in out.sizes.dashes.iter_mut().flatten() {
            *part *= by;
        }
        for role in Role::ALL {
            out.text.of_mut(role).size *= by;
        }
        for style in [
            &mut out.boxes.title,
            &mut out.boxes.letter,
            &mut out.boxes.note,
        ] {
            style.border_width *= by;
            style.radius *= by;
            style.padding *= by;
        }
        out.notches.size *= by;
        out.page.gap *= by;
        out
    }

    /// The same look with the lines of one of several nested sizes, by its place in the table.
    pub fn for_size(&self, place: usize) -> Self {
        let mut out = self.clone();
        let color = self.sizes.colors[place % self.sizes.colors.len()];
        for (_, line) in out.lines.all_mut() {
            line.color = color;
        }
        let dash = &self.sizes.dashes[place % self.sizes.dashes.len()];
        // A dart is told from the others by its line as well, which is thinner than a cut line.
        out.lines.cut.dash.clone_from(dash);
        out.lines.dart.dash.clone_from(dash);
        out.text.note.color = color;
        out
    }

    /// The same look for white paper. Light lines and letters get darker, and dark areas light.
    pub fn on_paper(&self) -> Self {
        let mut out = self.clone();
        let darker = |paint: &mut Paint| paint.0 = paint.0.map(darkened);
        let lighter = |paint: &mut Paint| paint.0 = paint.0.map(lightened);
        for (_, line) in out.lines.all_mut() {
            darker(&mut line.color);
        }
        out.sizes.colors.iter_mut().for_each(darker);
        // Letters of seams have a box of their own color behind them, unless it is left out.
        let has_box = out.boxes.letter.fill.0.is_some();
        for role in Role::ALL
            .into_iter()
            .filter(|r| *r != Role::Letter || !has_box)
        {
            darker(&mut out.text.of_mut(role).color);
        }
        for style in [&mut out.boxes.title, &mut out.boxes.note] {
            lighter(&mut style.fill);
            darker(&mut style.border);
        }
        out.pieces.palette.iter_mut().for_each(lighter);
        out.materials
            .values_mut()
            .for_each(|m| lighter(&mut m.color));
        out.page.color = Paint(None);
        out
    }

    /// Takes over the colors that a design gives its fabrics, as pale as a palette, where the
    /// style does not say otherwise. On a dark page the palette stays.
    pub fn take_fabrics<'a>(&mut self, fabrics: impl Iterator<Item = (&'a str, Rgb)>) {
        if self.page.color.0.is_some_and(|c| lightness(c) < 0.5) || self.has_no_color() {
            return;
        }
        for (name, color) in fabrics {
            let pale = Paint(Some(lightened(mixed(color, [255; 3], 0.55))));
            let own = Material { color: pale };
            self.materials.entry(name.to_owned()).or_insert(own);
        }
    }

    fn has_no_color(&self) -> bool {
        self.pieces.palette.iter().all(|p| p.0.is_none())
    }

    /// The color of each material, by the order of the materials.
    pub fn material_colors<'a>(
        &self,
        materials: impl Iterator<Item = &'a str>,
    ) -> BTreeMap<&'a str, Paint> {
        let own = |name: &str| self.materials.get(name).map(|m| m.color);
        let colors = self.pieces.palette.iter().cycle();
        materials
            .zip(colors)
            .map(|(name, next)| (name, own(name).unwrap_or(*next)))
            .collect()
    }
}

pub(crate) fn is_font_file(font: &str) -> bool {
    let ending = Path::new(font)
        .extension()
        .map(std::ffi::OsStr::to_ascii_lowercase);
    ending.is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|known| e == *known))
}

/// How light a color looks, from 0 for black to 1 for white.
pub(crate) fn lightness([r, g, b]: Rgb) -> f64 {
    (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.0
}

/// Dark enough to be seen as a thin line on white.
fn darkened(color: Rgb) -> Rgb {
    let too_light = (lightness(color) - 0.55).max(0.0);
    mixed(color, [0; 3], too_light / lightness(color).max(1e-9))
}

/// Light enough to read dark letters on.
fn lightened(color: Rgb) -> Rgb {
    let too_dark = (0.86 - lightness(color)).max(0.0);
    let is_dark = lightness(color) < 0.6;
    if is_dark {
        mixed(color, [255; 3], too_dark / (1.0 - lightness(color)))
    } else {
        color
    }
}

/// A color between two others.
pub(crate) fn mixed(color: Rgb, with: Rgb, share: f64) -> Rgb {
    let mix = |a: u8, b: u8| f64::from(a) + (f64::from(b) - f64::from(a)) * share;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a value between two bytes fits a byte"
    )]
    let byte = |value: f64| value.round() as u8;
    [0, 1, 2].map(|i| byte(mix(color[i], with[i])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> anyhow::Result<Style> {
        Style::read(text, Path::new("/brand"))
    }

    #[test]
    fn every_built_in_style_loads() {
        for name in built_in_names() {
            Style::load(name).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        }
    }

    #[test]
    fn a_style_changes_only_what_it_names() {
        let style = read(
            "base = \"mono\"\n[lines.sew]\ncolor = \"#f0a\"\n[text.title]\nfont = \"fonts/Own.ttf\"\n",
        )
        .unwrap();
        assert_eq!(style.lines.sew.color, Paint(Some([0xff, 0x00, 0xaa])));
        assert_eq!(style.lines.sew.dash, [3.0, 1.6], "from studio");
        assert_eq!(style.lines.cut.color, Paint(Some([0, 0, 0])), "from mono");
        assert_eq!(style.text.title.font, ["/brand/fonts/Own.ttf"]);
        assert!(style.text.body.font.len() > 1, "a list from studio");
    }

    #[test]
    fn a_fabric_has_the_color_of_the_style_then_of_the_design() {
        let mut style = read("[materials.canvas]\ncolor = \"#ddeeff\"\n").unwrap();
        let own = [("canvas", [200, 0, 0]), ("felt", [0, 90, 0])];
        style.take_fabrics(own.into_iter());
        let colors = style.material_colors(["canvas", "felt"].into_iter());
        assert_eq!(colors["canvas"], Paint(Some([0xdd, 0xee, 0xff])));
        let Paint(Some([red, green, blue])) = colors["felt"] else {
            panic!("felt has no color");
        };
        assert!(green > red && green > blue, "{red} {green} {blue}");
        assert!(lightness([red, green, blue]) > 0.6, "pale enough for text");

        let mut plain = Style::load("mono").unwrap();
        plain.take_fabrics(own.into_iter());
        assert!(plain.materials.is_empty(), "a style without any color");
    }

    #[test]
    fn a_style_for_a_dark_screen_can_be_read_on_paper() {
        let style = Style::load("blueprint").unwrap().on_paper();
        for role in [Role::Header, Role::Title, Role::Body, Role::Note] {
            assert!(
                lightness(style.text.of(role).color.0.unwrap()) < 0.56,
                "{role:?}"
            );
        }
        assert!(lightness(style.lines.cut.color.0.unwrap()) < 0.56);
        assert!(lightness(style.boxes.title.fill.0.unwrap()) > 0.8);
        let studio = Style::load("studio").unwrap();
        assert_eq!(studio.on_paper().lines.sew.color, studio.lines.sew.color);
    }

    #[test]
    fn mistakes_say_where_and_what() {
        for (text, wanted) in [
            ("[lines.cut]\ncolour = \"#000000\"", "colour"),
            ("[lines.cut]\ncolor = \"red\"", "\"red\" is no color"),
            ("[lines.cut]\ndash = [1.0]", "lines.cut.dash"),
            ("[text.title]\nsize = 0.0", "text.title.size"),
            ("base = \"fancy\"", "studio, mono, blueprint"),
            ("[lines.cut]\ncolor = \"none\"", "lines.cut needs a color"),
            ("[title]\nlines = [\"name\", \"price\"]", "price"),
        ] {
            let error = format!("{:#}", read(text).unwrap_err());
            assert!(error.contains(wanted), "{text}: {error}");
        }
    }
}
