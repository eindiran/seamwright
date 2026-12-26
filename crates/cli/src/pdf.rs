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
use seamwright_kernel::CutPattern;
use seamwright_model::Design;

use crate::cover;
use crate::drawing::{Anchor, Drawing, Look, Mark, Stroke, pattern};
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

    /// The borders of the pages, with their names, over the pattern.
    pub fn draw_grid(&self, look: &Look, out: &mut Drawing) {
        let line = Line {
            dash: vec![0.6 * look.style.text.note.size; 2],
            ..look.style.lines.grain.clone()
        };
        let (size, half) = (self.size(), OVERLAP_MM / 2.0);
        for column in 1..self.across {
            let x = self.corner(column, 0).x + half;
            out.line(
                vec![Point::new(x, 0.0), Point::new(x, size.y)],
                false,
                "page",
                &line,
            );
        }
        for row in 1..self.up {
            let y = self.corner(0, row - 1).y + half;
            out.line(
                vec![Point::new(0.0, y), Point::new(size.x, y)],
                false,
                "page",
                &line,
            );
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

/// The pages of a pattern, in rows from the top, as they lie on the table.
fn tiles(shape: &CutPattern, drawn: &Drawing, plan: &Plan, look: &Look) -> Vec<Page> {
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
                "{} {}: column {} of {}, row {} of {}",
                shape.title,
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
    design: &Design,
    patterns: &[CutPattern],
    look: &Look,
    paper: Paper,
) -> anyhow::Result<Vec<u8>> {
    let on_paper = Look {
        style: look.style.on_paper(),
        fonts: look.fonts.clone(),
    };
    // Where the author wants colored areas printed, the lines keep the colors that go with them.
    let with_color = look.style.pieces.print;
    let shown = if with_color { look } else { &on_paper };
    let colors = colors(patterns, &shown.style);
    let mut drawings: Vec<Drawing> = Vec::new();
    for shape in patterns {
        let mut drawn = pattern(shape, shown, colors[&shape.material], &design.name);
        if !with_color {
            let is_tint = |mark: &Mark| matches!(mark, Mark::Area { class, .. } if ["piece", "allowance"].contains(class));
            drawn.marks.retain(|mark| !is_tint(mark));
        }
        drawings.push(drawn);
    }
    let plan = |(shape, drawn): (&CutPattern, &Drawing)| {
        let mut plan = Plan::new(drawn, paper);
        if shape.is_strip || shape.same_as.is_some() {
            plan.used.clear();
        }
        plan
    };
    let plans: Vec<Plan> = patterns.iter().zip(&drawings).map(plan).collect();

    let cover = cover::pages(design, patterns, &on_paper, &plans, paper).into_iter();
    let cover = cover.map(|page| Page {
        size: Vec2::new(page.width_mm, page.height_mm),
        layers: vec![(page.marks, Vec2::ZERO, None)],
    });
    let mut pages: Vec<Page> = cover.collect();
    for ((shape, drawn), plan) in patterns.iter().zip(&drawings).zip(&plans) {
        pages.extend(tiles(shape, drawn, plan, &on_paper));
    }
    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        let mut footer = Drawing::default();
        let at = Point::new(page.size.x - MARGIN_MM, MARGIN_MM - 5.0);
        let text = format!("{}, page {} of {count}", design.name, i + 1);
        footer.text(&on_paper, Role::Note, at, Anchor::End, 0.0, &text);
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
