//! A PDF for a home printer: cover pages, then every pattern at true size across pages.
//!
//! Neighboring pages repeat a strip of the pattern. A cross marks each corner of the area that
//! belongs to the page alone, so two pages are aligned by laying cross on cross.

use anyhow::{Context, anyhow};
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Transform};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineJoin, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, Tag, TextDirection};
use kurbo::{BezPath, PathEl, Point, Rect, Shape, Vec2};

use crate::cover;
use crate::drawing::{Anchor, Drawing, Look, Mark, Stroke, pattern_across};
use crate::range::{Nest, SizeRange};
use crate::report::Handling;
use crate::room::{crosses, is_inside};
use crate::sheet::colors;
use crate::style::{Line, Rgb, Role};

const POINTS_PER_MM: f64 = 72.0 / 25.4;
/// Most home printers cannot print closer to the edge than this.
const MARGIN_MM: f64 = 10.0;
const OVERLAP_MM: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A4,
    Letter,
}

impl Paper {
    pub(crate) fn size_mm(self) -> (f64, f64) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::Letter => (215.9, 279.4),
        }
    }
}

/// The pages of one pattern.
pub(crate) struct Plan {
    page: Vec2,
    pub across: u32,
    pub up: u32,
    /// The size of the drawing.
    drawn: Vec2,
    /// Columns and rows of the pages that something is printed on.
    used: Vec<(u32, u32)>,
}

/// How many pages of a printable length cover a pattern.
fn pages_across(pattern_mm: f64, printable_mm: f64) -> u32 {
    let step = printable_mm - OVERLAP_MM;
    let mut count = 1;
    while f64::from(count) * step + OVERLAP_MM < pattern_mm {
        count += 1;
    }
    count
}

impl Plan {
    /// Upright pages, unless sideways ones cover the pattern with fewer.
    fn new(drawn: &Drawing, paper: Paper) -> Self {
        let (short, long) = paper.size_mm();
        let size = Vec2::new(drawn.width_mm, drawn.height_mm);
        let plan = |page: Vec2| {
            let mut plan = Self {
                page,
                across: pages_across(size.x, page.x - 2.0 * MARGIN_MM),
                up: pages_across(size.y, page.y - 2.0 * MARGIN_MM),
                drawn: size,
                used: Vec::new(),
            };
            let pages = (0..plan.up).flat_map(|row| (0..plan.across).map(move |c| (c, row)));
            let is_used = |(column, row): &(u32, u32)| {
                let corner = plan.corner(*column, *row).to_point();
                let area = Rect::from_origin_size(corner, plan.area().to_size());
                drawn.marks.iter().any(|mark| touches(mark, area))
            };
            plan.used = pages.filter(is_used).collect();
            plan
        };
        let (upright, sideways) = (plan(Vec2::new(short, long)), plan(Vec2::new(long, short)));
        if sideways.pages() < upright.pages() {
            sideways
        } else {
            upright
        }
    }

    pub fn pages(&self) -> usize {
        self.used.len()
    }

    /// The part of a page that is printed on.
    fn area(&self) -> Vec2 {
        self.page - Vec2::new(MARGIN_MM, MARGIN_MM) * 2.0
    }

    /// From one page to the next.
    fn step(&self) -> Vec2 {
        self.area() - Vec2::new(OVERLAP_MM, OVERLAP_MM)
    }

    /// The size of the pattern with all of its pages.
    pub fn size(&self) -> Vec2 {
        self.drawn
    }

    /// Where a page's printed area starts on the pattern. Rows count from the top.
    fn corner(&self, column: u32, row: u32) -> Vec2 {
        let step = self.step();
        Vec2::new(
            f64::from(column) * step.x,
            f64::from(self.up - 1 - row) * step.y,
        )
    }

    /// The page as in a spreadsheet: A1 is at the top left, and B1 to its right.
    fn name(column: u32, row: u32) -> String {
        let letter = char::from_u32(u32::from(b'A') + column).filter(char::is_ascii_uppercase);
        letter.map_or_else(
            || format!("{}/{}", column + 1, row + 1),
            |l| format!("{l}{}", row + 1),
        )
    }

    /// The lines between the pages, in the middle of what both of them have.
    fn borders(&self) -> Vec<[Point; 2]> {
        let (size, half) = (self.size(), OVERLAP_MM / 2.0);
        let upright = (1..self.across).map(|column| {
            let x = self.corner(column, 0).x + half;
            [Point::new(x, 0.0), Point::new(x, size.y)]
        });
        let level = (1..self.up).map(|row| {
            let y = self.corner(0, row - 1).y + half;
            [Point::new(0.0, y), Point::new(size.x, y)]
        });
        upright.chain(level).collect()
    }

    /// The borders of the pages, with their names, over the pattern.
    pub fn draw_grid(&self, look: &Look, out: &mut Drawing) {
        let line = Line {
            dash: vec![0.6 * look.style.text.note.size; 2],
            ..look.style.lines.grain.clone()
        };
        let (size, half) = (self.size(), OVERLAP_MM / 2.0);
        for border in self.borders() {
            out.line(border.to_vec(), false, "page", &line);
        }
        if self.across * self.up == 1 {
            return;
        }
        let note = look.style.text.note.size;
        for (column, row) in self.used.iter().copied() {
            {
                let low = self.corner(column, row) + Vec2::new(half, half);
                let top = (low.y + self.step().y).min(size.y);
                let at = Point::new(low.x + 0.5 * note, top - 1.3 * note);
                out.text(
                    look,
                    Role::Note,
                    at,
                    Anchor::Start,
                    0.0,
                    &Self::name(column, row),
                );
            }
        }
    }
}

/// True when any of a mark is inside an area.
fn touches(mark: &Mark, area: Rect) -> bool {
    match mark {
        Mark::Area { points, .. } | Mark::Line { points, .. } => {
            let closes = !matches!(mark, Mark::Line { closed: false, .. });
            let last = points.last().copied().zip(points.first().copied());
            points.windows(2).any(|w| crosses((w[0], w[1]), area))
                || (closes && last.is_some_and(|side| crosses(side, area)))
                || (closes && is_inside(points, area.center()))
        }
        Mark::Shape { path, .. } => path.bounding_box().overlaps(area),
        // A text belongs to a box or a line that is on the same page.
        Mark::Text { at, .. } => area.contains(*at),
    }
}

struct Page {
    size: Vec2,
    /// Marks, with where to put them, and the area outside which they are cut off.
    layers: Vec<(Vec<Mark>, Vec2, Option<Rect>)>,
}

impl From<Drawing> for Page {
    fn from(page: Drawing) -> Self {
        Self {
            size: Vec2::new(page.width_mm, page.height_mm),
            layers: vec![(page.marks, Vec2::ZERO, None)],
        }
    }
}

/// The pages of a pattern, in rows from the top, as they lie on the table.
fn tiles(name: &str, drawn: &Drawing, plan: &Plan, look: &Look) -> Vec<Page> {
    let margin = Vec2::new(MARGIN_MM, MARGIN_MM);
    let area = Rect::from_origin_size(margin.to_point(), plan.area().to_size());
    let mut out = Vec::new();
    for (column, row) in plan.used.iter().copied() {
        {
            let mut frame = Drawing::default();
            if plan.across * plan.up > 1 {
                draw_crosses(plan, look, &mut frame);
            }
            let label = format!(
                "{name} {}: column {} of {}, row {} of {}",
                Plan::name(column, row),
                column + 1,
                plan.across,
                row + 1,
                plan.up
            );
            let at = Point::new(MARGIN_MM, MARGIN_MM - 5.0);
            frame.text(look, Role::Note, at, Anchor::Start, 0.0, &label);
            out.push(Page {
                size: plan.page,
                layers: vec![
                    (
                        drawn.marks.clone(),
                        margin - plan.corner(column, row),
                        Some(area),
                    ),
                    (frame.marks, Vec2::ZERO, None),
                ],
            });
        }
    }
    out
}

/// Patterns that fit on one page, several of them together where there is room.
fn shared(small: &[(&str, &Drawing, &Plan)], look: &Look) -> Vec<Page> {
    /// Room for the scissors.
    const APART_MM: f64 = 8.0;
    let margin = Vec2::new(MARGIN_MM, MARGIN_MM);
    let mut left: Vec<&(&str, &Drawing, &Plan)> = small.iter().collect();
    // The highest ones first, in rows from the top of the page.
    left.sort_by(|a, b| b.1.height_mm.total_cmp(&a.1.height_mm));
    let mut out = Vec::new();
    while let Some(first) = left.first() {
        let (page, area) = (first.2.page, first.2.area());
        let area_rect = Rect::from_origin_size(margin.to_point(), area.to_size());
        let mut names = Vec::new();
        let mut layers = Vec::new();
        // The lower left corner of the next place in a row, and the top of the row below.
        let (mut x, mut top, mut next) = (0.0, area.y, area.y);
        left.retain(|(name, drawn, plan)| {
            if plan.page != page {
                return true;
            }
            if x > 0.0 && x + drawn.width_mm > area.x {
                (x, top) = (0.0, next - APART_MM);
            }
            let low = top - drawn.height_mm;
            let is_over = x + drawn.width_mm > area.x || low < 0.0;
            if is_over && !names.is_empty() {
                return true;
            }
            let place = margin + Vec2::new(x, low);
            layers.push((drawn.marks.clone(), place, Some(area_rect)));
            names.push(*name);
            x += drawn.width_mm + APART_MM;
            next = next.min(low);
            false
        });
        let mut frame = Drawing::default();
        let at = Point::new(MARGIN_MM, MARGIN_MM - 5.0);
        frame.text(look, Role::Note, at, Anchor::Start, 0.0, &names.join(", "));
        layers.push((frame.marks, Vec2::ZERO, None));
        out.push(Page { size: page, layers });
    }
    out
}

/// The crosses are at whole steps, so the same cross is on up to four pages.
fn draw_crosses(plan: &Plan, look: &Look, frame: &mut Drawing) {
    let line = Line {
        dash: Vec::new(),
        width: 0.2,
        ..look.style.lines.cut.clone()
    };
    let half = OVERLAP_MM / 2.0;
    let step = plan.step();
    // A light frame along the crosses, so that no page is without anything to go by.
    let light = Line {
        width: 0.1,
        color: look.style.lines.grain.color,
        dash: vec![0.5, 2.5],
    };
    let low = Point::new(MARGIN_MM + half, MARGIN_MM + half);
    let right = Vec2::new(step.x, 0.0);
    let up = Vec2::new(0.0, step.y);
    frame.line(
        vec![low, low + right, low + right + up, low + up],
        true,
        "frame",
        &light,
    );
    for x in [half, half + step.x] {
        for y in [half, half + step.y] {
            let at = Point::new(MARGIN_MM + x, MARGIN_MM + y);
            for arm in [Vec2::new(4.0, 0.0), Vec2::new(0.0, 4.0)] {
                frame.line(vec![at - arm, at + arm], false, "cross", &line);
            }
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "PDF numbers are single precision"
)]
fn points(mm: f64) -> f32 {
    (mm * POINTS_PER_MM) as f32
}

/// From millimeters with y pointing up to PDF points with y pointing down.
struct Place {
    by: Vec2,
    height_mm: f64,
}

impl Place {
    fn at(&self, p: Point) -> (f32, f32) {
        (
            points(p.x + self.by.x),
            points(self.height_mm - p.y - self.by.y),
        )
    }

    fn path(&self, path: &BezPath) -> Option<Path> {
        let mut out = PathBuilder::new();
        for element in path {
            match element {
                PathEl::MoveTo(p) => {
                    let (x, y) = self.at(p);
                    out.move_to(x, y);
                }
                PathEl::LineTo(p) => {
                    let (x, y) = self.at(p);
                    out.line_to(x, y);
                }
                PathEl::QuadTo(a, p) => {
                    let ((ax, ay), (x, y)) = (self.at(a), self.at(p));
                    out.quad_to(ax, ay, x, y);
                }
                PathEl::CurveTo(a, b, p) => {
                    let [a, b, p] = [a, b, p].map(|p| self.at(p));
                    out.cubic_to(a.0, a.1, b.0, b.1, p.0, p.1);
                }
                PathEl::ClosePath => out.close(),
            }
        }
        out.finish()
    }
}

fn polygon(line: &[Point], closed: bool) -> BezPath {
    let mut out = BezPath::new();
    for (i, p) in line.iter().enumerate() {
        if i == 0 {
            out.move_to(*p);
        } else {
            out.line_to(*p);
        }
    }
    if closed {
        out.close_path();
    }
    out
}

fn fill([r, g, b]: Rgb) -> Fill {
    Fill {
        paint: rgb::Color::new(r, g, b).into(),
        ..Fill::default()
    }
}

fn stroke(stroke: &Stroke) -> krilla::paint::Stroke {
    let [r, g, b] = stroke.color;
    krilla::paint::Stroke {
        paint: rgb::Color::new(r, g, b).into(),
        width: points(stroke.width_mm),
        line_join: LineJoin::Round,
        dash: (!stroke.dash_mm.is_empty()).then(|| StrokeDash {
            array: stroke.dash_mm.iter().map(|d| points(*d)).collect(),
            offset: 0.0,
        }),
        ..krilla::paint::Stroke::default()
    }
}

/// The fonts as the PDF holds them, by role.
type Embedded = [Font; 5];

fn embed(look: &Look) -> anyhow::Result<Embedded> {
    let font = |role: Role| {
        let font = look.fonts.of(role);
        let weight = [(Tag::new(b"wght"), f32::from(font.weight))];
        // A font with fixed weights ignores the axis.
        Font::new_variable(font.data.clone().into(), font.index, &weight)
            .ok_or_else(|| anyhow!("the font \"{}\" cannot be put into a PDF", font.family))
    };
    let [header, title, body, letter, note] = Role::ALL.map(font);
    Ok([header?, title?, body?, letter?, note?])
}

fn draw(surface: &mut Surface, marks: &[Mark], place: &Place, fonts: &Embedded) {
    for mark in marks {
        let (path, inside, outline) = match mark {
            Mark::Area { points, color, .. } => (polygon(points, true), Some(*color), None),
            Mark::Line {
                points,
                closed,
                stroke,
                ..
            } => (polygon(points, *closed), None, Some(stroke)),
            Mark::Shape {
                path, fill, stroke, ..
            } => (path.clone(), *fill, stroke.as_ref()),
            Mark::Text {
                at,
                angle,
                role,
                size_mm,
                color,
                text,
            } => {
                let (x, y) = place.at(*at);
                #[expect(clippy::cast_possible_truncation, reason = "an angle in degrees")]
                let turn = -angle.to_degrees() as f32;
                surface.push_transform(&Transform::from_rotate_at(turn, x, y));
                surface.set_stroke(None);
                surface.set_fill(Some(fill(*color)));
                let start = krilla::geom::Point::from_xy(x, y);
                let font = fonts[*role as usize].clone();
                surface.draw_text(
                    start,
                    font,
                    points(*size_mm),
                    text,
                    false,
                    TextDirection::Auto,
                );
                surface.pop();
                continue;
            }
        };
        if let Some(path) = place.path(&path) {
            surface.set_fill(inside.map(fill));
            surface.set_stroke(outline.map(stroke));
            surface.draw_path(&path);
        }
    }
}

/// The whole design as a PDF. The design must have no errors.
pub fn pdf(
    range: &SizeRange,
    nests: &[Nest],
    look: &Look,
    paper: Paper,
    handling: &[Handling],
) -> anyhow::Result<Vec<u8>> {
    let title = range.title();
    let on_paper = Look {
        style: look.style.on_paper(),
        fonts: look.fonts.clone(),
    };
    // Where the author wants colored areas printed, the lines keep the colors that go with them.
    let with_color = look.style.pieces.print;
    let shown = if with_color { look } else { &on_paper };
    let colors = colors(nests, &shown.style);
    let sketch = |nest: &Nest, borders: &[[Point; 2]]| {
        let color = colors[&nest.base().material];
        let mut drawn = pattern_across(nest, shown, color, &title, borders);
        if !with_color {
            drawn.marks.retain(|mark| match mark {
                Mark::Area { class, .. } => !["piece", "allowance"].contains(class),
                _ => true,
            });
        }
        drawn
    };
    let plan = |nest: &Nest| {
        let first = sketch(nest, &[]);
        let plan = Plan::new(&first, paper);
        let borders = plan.borders();
        // The pages decide where texts can be, and a text beside a piece can need another page.
        let (drawn, mut plan) = if borders.is_empty() {
            (first, plan)
        } else {
            let drawn = sketch(nest, &borders);
            let plan = Plan::new(&drawn, paper);
            (drawn, plan)
        };
        if nest.is_unprinted() {
            plan.used.clear();
        }
        (drawn, plan)
    };
    let (drawings, plans): (Vec<Drawing>, Vec<Plan>) = nests.iter().map(plan).unzip();

    let all = || nests.iter().zip(&drawings).zip(&plans);
    let is_small = |plan: &Plan| plan.pages() == 1 && plan.across * plan.up == 1;
    let small = all().filter(|(_, plan)| is_small(plan));
    let small: Vec<_> = small
        .map(|((nest, drawn), plan)| (nest.base().title.as_str(), drawn, plan))
        .collect();
    let large = all().filter(|(_, plan)| !is_small(plan));
    let mut sheets: Vec<Page> = large
        .flat_map(|((nest, drawn), plan)| tiles(&nest.base().title, drawn, plan, &on_paper))
        .collect();
    sheets.extend(shared(&small, &on_paper));

    let looks = [&on_paper, look];
    let cover =
        cover::pages(range, nests, looks, (&plans, sheets.len()), paper, handling).into_iter();
    let mut pages: Vec<Page> = cover.map(Page::from).collect();
    pages.extend(sheets);
    bound(pages, &title, &on_paper, look)
}

/// A PDF of finished pages.
pub(crate) fn plain_pdf(pages: Vec<Drawing>, title: &str, look: &Look) -> anyhow::Result<Vec<u8>> {
    bound(
        pages.into_iter().map(Page::from).collect(),
        title,
        look,
        look,
    )
}

/// Numbers the pages, and writes them with the fonts of a look.
fn bound(
    mut pages: Vec<Page>,
    title: &str,
    on_paper: &Look,
    look: &Look,
) -> anyhow::Result<Vec<u8>> {
    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        let mut footer = Drawing::default();
        let at = Point::new(page.size.x - MARGIN_MM, MARGIN_MM - 5.0);
        let text = format!("{title}, page {} of {count}", i + 1);
        footer.text(on_paper, Role::Note, at, Anchor::End, 0.0, &text);
        page.layers.push((footer.marks, Vec2::ZERO, None));
    }

    let fonts = embed(look)?;
    let mut document = krilla::Document::new();
    for page in pages {
        let settings = PageSettings::from_wh(points(page.size.x), points(page.size.y));
        let mut sheet = document.start_page_with(settings.context("paper has a size")?);
        let mut surface = sheet.surface();
        for (marks, by, area) in page.layers {
            let place = Place {
                by: Vec2::ZERO,
                height_mm: page.size.y,
            };
            let clip = area.and_then(|area| place.path(&area.to_path(1e-3)));
            if let Some(clip) = &clip {
                surface.push_clip_path(clip, &FillRule::NonZero);
            }
            draw(&mut surface, &marks, &Place { by, ..place }, &fonts);
            if clip.is_some() {
                surface.pop();
            }
        }
        surface.finish();
        sheet.finish();
    }
    document
        .finish()
        .map_err(|e| anyhow!("writing the PDF: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::range::Sized;
    use crate::style::Paint;

    fn nests(example: &str) -> Vec<Nest> {
        let file = format!(
            "{}/../../examples/{example}.star",
            env!("CARGO_MANIFEST_DIR")
        );
        let source = std::fs::read_to_string(&file).unwrap();
        let design = seamwright_lang::evaluate(&file, &source).unwrap();
        let sizes = vec![Sized::new(design)];
        SizeRange { sizes }.nests().unwrap()
    }

    #[test]
    fn titles_and_letters_are_whole_on_one_page() {
        let look = Look::load("studio").unwrap();
        for nest in nests("tote").iter().filter(|n| !n.is_unprinted()) {
            let color = colors(std::slice::from_ref(nest), &look.style)[&nest.base().material];
            let first = pattern_across(nest, &look, color, "tote", &[]);
            let borders = Plan::new(&first, Paper::A4).borders();
            assert_ne!(borders.len(), 0);
            let drawn = pattern_across(nest, &look, color, "tote", &borders);
            let mut count = 0;
            for mark in &drawn.marks {
                let Mark::Text { at, role, text, .. } = mark else {
                    continue;
                };
                if !matches!(role, Role::Title | Role::Body | Role::Letter) {
                    continue;
                }
                count += 1;
                let end = at.x + look.width(*role, text);
                for [from, to] in &borders {
                    let is_level = (from.y - to.y).abs() < 1e-9;
                    let is_cut = if is_level {
                        at.y < from.y && from.y < at.y + look.capital(*role)
                    } else {
                        at.x < from.x && from.x < end
                    };
                    assert!(!is_cut, "{text} at {at:?} lies across {from:?} to {to:?}");
                }
            }
            assert!(count >= 3, "a title and some letters");
        }
    }

    #[test]
    fn small_patterns_share_pages_without_touching() {
        let look = Look::load("studio").unwrap();
        let sizes = [
            (90.0, 120.0),
            (60.0, 40.0),
            (120.0, 200.0),
            (30.0, 30.0),
            (190.0, 270.0),
        ];
        let drawings = sizes.map(|(width_mm, height_mm)| {
            let corners = [
                (0.0, 0.0),
                (width_mm, 0.0),
                (width_mm, height_mm),
                (0.0, height_mm),
            ];
            let mut drawn = Drawing {
                width_mm,
                height_mm,
                ..Drawing::default()
            };
            drawn.area(
                corners.map(Point::from).to_vec(),
                "piece",
                Paint(Some([9; 3])),
            );
            drawn
        });
        let plans = drawings.each_ref().map(|d| Plan::new(d, Paper::A4));
        let small: Vec<_> = drawings
            .iter()
            .zip(&plans)
            .map(|(d, p)| ("one", d, p))
            .collect();
        let pages = shared(&small, &look);
        assert_eq!(pages.len(), 3);
        let mut found = 0;
        for page in &pages {
            // The last layer has the names.
            let (_, patterns) = page.layers.split_last().unwrap();
            let places: Vec<Rect> = patterns
                .iter()
                .map(|(marks, by, _)| {
                    let Mark::Area { points, .. } = &marks[0] else {
                        panic!("a filled pattern");
                    };
                    Rect::from_points(points[0] + *by, points[2] + *by)
                })
                .collect();
            let paper = Rect::from_origin_size(Point::ORIGIN, page.size.to_size());
            for (i, place) in places.iter().enumerate() {
                assert_eq!(
                    paper.inset(-MARGIN_MM).union(*place),
                    paper.inset(-MARGIN_MM)
                );
                let is_clear = |other: &Rect| place.intersect(*other).area() <= 0.0;
                assert!(places[..i].iter().all(is_clear), "{places:?}");
            }
            found += places.len();
        }
        assert_eq!(found, sizes.len());
    }
}
