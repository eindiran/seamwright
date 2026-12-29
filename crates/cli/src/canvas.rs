//! A drawing in millimeters, with y pointing down. It is SVG, and becomes a PNG or the page of a PDF.

use std::fmt::Write;
use std::sync::{Arc, LazyLock};

use anyhow::{Context, anyhow, ensure};
use krilla::Document;
use krilla::geom::Size;
use krilla::page::PageSettings;
use krilla_svg::{SurfaceExt, SvgSettings};
use resvg::usvg::fontdb::{Database, Family, Query};
use resvg::{tiny_skia, usvg};
use seamwright_core::{Point, Vec2};

/// Every letter is this wide, as a share of the font's size.
const LETTER: f64 = 0.602;
/// The first one that is installed is used. No letter in them is wider than 0.62 of the font's size, so that a
/// text keeps to its place.
const FONTS: [&str; 27] = [
    "JetBrains Mono",
    "SF Mono",
    "Menlo",
    "Fira Code",
    "Fira Mono",
    "Source Code Pro",
    "IBM Plex Mono",
    "Hack",
    "Cascadia Mono",
    "Cascadia Code",
    "Adwaita Mono",
    "Ubuntu Sans Mono",
    "Ubuntu Mono",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Roboto Mono",
    "Cousine",
    "Noto Mono",
    "Inconsolata",
    "Go Mono",
    "FreeMono",
    "Nimbus Mono PS",
    "Consolas",
    "Lucida Console",
    "Lucida Sans Typewriter",
    "Courier New",
];
const POINTS_PER_MM: f64 = 72.0 / 25.4;
/// A line is drawn to both sides of its points. No half of a line is wider than this.
const EDGE: Vec2 = Vec2::new(0.5, 0.5);

pub const INK: &str = "#1d2a33";
pub const GRAY: &str = "#5d6b74";
pub const RED: &str = "#c2412d";
pub const BLUE: &str = "#2b6f8f";

#[derive(Clone, Copy)]
pub struct Line {
    pub color: &'static str,
    pub width: f64,
    pub dash: &'static str,
}

/// Which part of a text is at its place.
#[derive(Clone, Copy)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// An element, and the corners of the box around it.
#[derive(Clone)]
struct Element {
    low: Point,
    high: Point,
    svg: String,
}

#[derive(Clone)]
pub struct Canvas {
    pub width: f64,
    pub height: f64,
    elements: Vec<Element>,
}

impl Canvas {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            elements: Vec::new(),
        }
    }

    fn add(&mut self, low: Point, high: Point, svg: String) {
        self.elements.push(Element { low, high, svg });
    }

    /// A closed area. `fill` is a color.
    pub fn area(&mut self, points: &[Point], fill: &str) {
        let shape = format!("<path d=\"{}Z\" fill=\"{fill}\"/>", path(points));
        let (low, high) = corners(points);
        self.add(low, high, shape);
    }

    pub fn line(&mut self, points: &[Point], is_closed: bool, line: Line) {
        let Line { color, width, dash } = line;
        let end = if is_closed { "Z" } else { "" };
        let shape = format!(
            "<path d=\"{}{end}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-dasharray=\"{dash}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            path(points)
        );
        let (low, high) = corners(points);
        self.add(low, high, shape);
    }

    pub fn dot(&mut self, at: Point, radius: f64, fill: &str) {
        let shape = format!(
            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{radius}\" fill=\"{fill}\"/>",
            at.x, at.y
        );
        let reach = Vec2::new(radius, radius);
        self.add(at - reach, at + reach, shape);
    }

    /// One line of text, whose middle is at the height of its place.
    pub fn text(&mut self, text: &str, at: Point, size: f64, color: &str, anchor: Anchor) {
        self.write(text, at, size, color, anchor, "400");
    }

    pub fn title(&mut self, text: &str, at: Point, size: f64, anchor: Anchor) {
        self.write(text, at, size, INK, anchor, "700");
    }

    fn write(
        &mut self,
        text: &str,
        at: Point,
        size: f64,
        color: &str,
        anchor: Anchor,
        weight: &str,
    ) {
        let width = text_width(text, size);
        let (anchor, left) = match anchor {
            Anchor::Start => ("start", at.x),
            Anchor::Middle => ("middle", at.x - width / 2.0),
            Anchor::End => ("end", at.x - width),
        };
        let is_unknown = |c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}');
        let plain = text
            .replace(is_unknown, " ")
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let shape = format!(
            "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{size}\" font-weight=\"{weight}\" text-anchor=\"{anchor}\" fill=\"{color}\">{plain}</text>",
            at.x,
            at.y + 0.35 * size
        );
        let low = Point::new(left, at.y - size);
        self.add(low, low + Vec2::new(width, 2.0 * size), shape);
    }

    /// Whether anything lies in a part of the canvas.
    pub fn has_any(&self, low: Point, size: Vec2) -> bool {
        self.within(low, size).next().is_some()
    }

    fn within(&self, low: Point, size: Vec2) -> impl Iterator<Item = &Element> {
        let (low, high) = (low - EDGE, low + size + EDGE);
        self.elements.iter().filter(move |e| {
            e.low.x < high.x && e.high.x > low.x && e.low.y < high.y && e.high.y > low.y
        })
    }

    /// Draws a part of another canvas, cut off behind the lines at its borders, with its corner at a place of
    /// this one.
    pub fn place(&mut self, other: &Self, low: Point, size: Vec2, at: Point, scale: f64) {
        let elements = other.within(low, size);
        let (low, size, at) = (low - EDGE, size + 2.0 * EDGE, at - EDGE * scale);
        let shown = size * scale;
        let mut svg = format!(
            "<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\">",
            at.x, at.y, shown.x, shown.y, low.x, low.y, size.x, size.y
        );
        elements.for_each(|e| svg.push_str(&e.svg));
        svg.push_str("</svg>");
        self.add(at, at + shown, svg);
    }

    /// This one, and another one below it.
    pub fn above(&self, other: &Self, gap: f64) -> Self {
        let mut out = Self::new(
            self.width.max(other.width),
            self.height + gap + other.height,
        );
        let below = Point::new(0.0, self.height + gap);
        for (one, at) in [(self, Point::ZERO), (other, below)] {
            out.place(one, Point::ZERO, Vec2::new(one.width, one.height), at, 1.0);
        }
        out
    }

    /// All of it with a border around it.
    pub fn framed(&self, border: f64) -> Self {
        let size = Vec2::new(self.width, self.height).ceil();
        let mut out = Self::new(size.x + 2.0 * border, size.y + 2.0 * border);
        out.place(self, Point::ZERO, size, Point::new(border, border), 1.0);
        out
    }

    pub fn svg(&self) -> String {
        let Self { width, height, .. } = self;
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\" font-family=\"{}, monospace\">",
            FONTS.join(", ")
        );
        self.elements.iter().for_each(|e| out.push_str(&e.svg));
        out.push_str("</svg>\n");
        out
    }

    fn tree(&self) -> anyhow::Result<usvg::Tree> {
        static INSTALLED: LazyLock<Arc<Database>> = LazyLock::new(|| {
            let mut fonts = Database::new();
            fonts.load_system_fonts();
            Arc::new(fonts)
        });
        ensure!(
            can_write(&INSTALLED),
            "there is no font to write with: install a monospaced one, such as DejaVu Sans Mono"
        );
        let options = usvg::Options {
            fontdb: Arc::clone(&INSTALLED),
            ..usvg::Options::default()
        };
        usvg::Tree::from_str(&self.svg(), &options).context("reading back the drawing")
    }

    /// A PNG on white, whose longer side has so many pixels.
    pub fn png(&self, pixels: u16) -> anyhow::Result<Vec<u8>> {
        let tree = self.tree()?;
        let size = tree.size();
        let scale = f32::from(pixels) / size.width().max(size.height());
        let whole = size
            .to_int_size()
            .scale_by(scale)
            .context("sizing the picture")?;
        let mut picture =
            tiny_skia::Pixmap::new(whole.width(), whole.height()).context("sizing the picture")?;
        picture.fill(tiny_skia::Color::WHITE);
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut picture.as_mut(),
        );
        picture.encode_png().context("writing the picture")
    }
}

/// Whether there is a font for the texts. usvg leaves them out without one, and tries the serif font last.
fn can_write(fonts: &Database) -> bool {
    let names = FONTS.map(Family::Name).into_iter();
    let families: Vec<Family> = names.chain([Family::Monospace, Family::Serif]).collect();
    let query = Query {
        families: &families,
        ..Query::default()
    };
    fonts.query(&query).is_some()
}

/// A PDF at true size, with one page for each canvas.
pub fn pdf(pages: &[Canvas]) -> anyhow::Result<Vec<u8>> {
    let mut document = Document::new();
    for canvas in pages {
        #[expect(clippy::cast_possible_truncation, reason = "a page has few points")]
        let [width, height] = [canvas.width, canvas.height].map(|mm| (mm * POINTS_PER_MM) as f32);
        let settings = PageSettings::from_wh(width, height).context("sizing a page")?;
        let size = Size::from_wh(width, height).context("sizing a page")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        surface.draw_svg(&canvas.tree()?, size, SvgSettings::default());
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|e| anyhow!("writing the PDF: {e:?}"))
}

pub fn text_width(text: &str, size: f64) -> f64 {
    /// Chinese and Japanese letters come from another font, and are as wide as high.
    const WIDE: f64 = 1.0 / LETTER;
    let letter = |c: char| if c < '\u{2e80}' { 1.0 } else { WIDE };
    text.chars().map(letter).sum::<f64>() * LETTER * size
}

/// The start of a text that fits into a width, as a count of bytes.
fn fitting(text: &str, size: f64, width: f64) -> usize {
    let ends = text.char_indices().map(|(i, c)| i + c.len_utf8());
    let fits = |end: &usize| text_width(&text[..*end], size) <= width;
    ends.take_while(fits).last().unwrap_or(0)
}

/// A text that is cut short when it is too long.
pub fn shortened(text: &str, size: f64, width: f64) -> String {
    if text_width(text, size) <= width {
        return text.to_owned();
    }
    let end = fitting(text, size, width - text_width("...", size));
    format!("{}...", text[..end].trim_end())
}

/// Breaks a text into lines of a width, between words where that is possible.
pub fn wrapped(text: &str, size: f64, width: f64) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let mut rest = word;
        while !rest.is_empty() {
            let line = lines.last_mut().expect("there is a first line");
            let gap = if line.is_empty() { "" } else { " " };
            if text_width(line, size) + text_width(gap, size) + text_width(rest, size) <= width {
                line.push_str(gap);
                line.push_str(rest);
                rest = "";
            } else if line.is_empty() {
                let first = rest.chars().next().map_or(0, char::len_utf8);
                let end = fitting(rest, size, width).max(first);
                line.push_str(&rest[..end]);
                rest = &rest[end..];
                lines.push(String::new());
            } else {
                lines.push(String::new());
            }
        }
    }
    if lines.len() > 1 && lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

fn path(points: &[Point]) -> String {
    let mut out = String::new();
    for (i, p) in points.iter().enumerate() {
        let to = if i == 0 { 'M' } else { 'L' };
        let _ = write!(out, "{to}{:.2} {:.2}", p.x, p.y); // A String takes everything.
    }
    out
}

/// The corners of the box around some points.
pub fn corners(points: &[Point]) -> (Point, Point) {
    let far = f64::INFINITY;
    let (mut low, mut high) = (Point::new(far, far), Point::new(-far, -far));
    for p in points {
        low = Point::new(low.x.min(p.x), low.y.min(p.y));
        high = Point::new(high.x.max(p.x), high.y.max(p.y));
    }
    (low, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_need_a_font() {
        let mut fonts = Database::new();
        assert!(!can_write(&fonts));
        fonts.load_system_fonts();
        assert!(can_write(&fonts));
    }
}
