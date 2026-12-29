//! The patterns of a design at true size, on one sheet that is laid out over the pages of a printer.

use std::collections::BTreeMap;

use kurbo::{BezPath, ParamCurve, ParamCurveNearest, PathSeg, Rect, Shape};
use seamwright_core::{Design, Label, Pattern, Point, Units, Vec2, few};

use crate::canvas::{Anchor, BLUE, Canvas, GRAY, INK, Line, RED, corners, text_width, wrapped};

const CUT: Line = Line {
    color: INK,
    width: 0.5,
    dash: "",
};
const SEW: Line = Line {
    color: RED,
    width: 0.3,
    dash: "3 1.6",
};
const MARK: Line = Line {
    color: BLUE,
    width: 0.3,
    dash: "0.8 1.2",
};
const GRAIN: Line = Line {
    color: GRAY,
    width: 0.3,
    dash: "",
};
const SHADES: [&str; 5] = ["#dfe8ec", "#f3e2d3", "#e2e8d5", "#ecdfe9", "#f4ebc9"];

/// What a printer leaves white at each side of a page.
pub const MARGIN: f64 = 10.0;
/// Neighboring pages repeat a strip this wide.
pub const OVERLAP: f64 = 10.0;
const GAP: f64 = 8.0;

/// The size of a page.
#[derive(Clone, Copy)]
pub struct Paper {
    pub width: f64,
    pub height: f64,
}

impl Paper {
    pub const A4: Self = Self {
        width: 210.0,
        height: 297.0,
    };
    pub const LETTER: Self = Self {
        width: 215.9,
        height: 279.4,
    };
    /// What print shops take. It fits on a roll that is 36 inches wide, and on a sheet of 36 x 48 inches.
    pub const A0: Self = Self {
        width: 841.0,
        height: 1189.0,
    };

    /// What is printed on a page.
    pub fn area(self) -> Vec2 {
        Vec2::new(self.width - 2.0 * MARGIN, self.height - 2.0 * MARGIN)
    }

    /// How far one page goes on from the last one.
    pub fn step(self) -> Vec2 {
        self.area() - Vec2::new(OVERLAP, OVERLAP)
    }
}

/// What a sheet is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Medium {
    /// It has the colors of the fabrics, and text that is still legible when all of it is shown at once.
    Screen,
    /// It is printed at home, on pages that are taped together.
    Pages,
    /// It is printed by a shop. A piece that is too wide lies on its side, and there is a square to measure.
    Shop,
}

/// The side of the square that shows whether a printer kept the scale, and what is written in it.
pub fn square(units: Units) -> (f64, &'static str) {
    match units {
        Units::Millimeters => (100.0, "100 x 100 mm"),
        Units::Inches => (101.6, "4 x 4 in"),
    }
}

/// A pattern on a sheet, or the square to measure.
struct Item<'a> {
    pattern: Option<&'a Pattern>,
    size: Vec2,
    is_on_side: bool,
}

pub struct Sheet {
    pub canvas: Canvas,
    pub paper: Paper,
}

impl Sheet {
    pub fn new(design: &Design, all: &[Pattern], paper: Paper, medium: Medium) -> Self {
        /// The name of a small piece is wider than the piece.
        const NARROWEST: f64 = 80.0;
        let area = paper.area();
        let item = |pattern| {
            let size = Vec2::from(Pattern::size_mm(pattern));
            let is_on_side = medium == Medium::Shop && size.x > area.x && size.y <= area.x;
            Item {
                pattern: Some(pattern),
                size: if is_on_side {
                    Vec2::new(size.y, size.x)
                } else {
                    size
                },
                is_on_side,
            }
        };
        let side = square(design.units).0;
        let square = (medium == Medium::Shop).then_some(Item {
            pattern: None,
            size: Vec2::new(side, side),
            is_on_side: false,
        });
        let shapes = all.iter().filter(|p| !p.is_strip).map(item);
        let mut drawn: Vec<Item> = shapes.chain(square).collect();
        drawn.sort_by(|a, b| b.size.y.total_cmp(&a.size.y));
        let widest = drawn.iter().map(|item| item.size.x).fold(0.0, f64::max);
        let sizes: Vec<Vec2> = drawn.iter().map(|item| item.size).collect();
        let fewest = (widest / paper.step().x).ceil().max(1.0);
        // A roll is as long as it has to be, and no wider than one sheet.
        let most = if medium == Medium::Shop { 1 } else { 8 };
        let layouts = (0..most).map(|more| lay_out(&sizes, paper, fewest + f64::from(more)));
        let layout = layouts.min_by(|a, b| a.cost(paper).total_cmp(&b.cost(paper)));
        let layout = layout.expect("there is one");
        let colors = colors(design);
        let mut canvas = Canvas::new(layout.width.max(NARROWEST), layout.height);
        let longest = layout.width.max(layout.height);
        let zoom = if medium == Medium::Screen {
            (longest / 400.0).max(1.0)
        } else {
            1.0
        };
        for (item, corner) in drawn.iter().zip(&layout.corners) {
            let Some(pattern) = item.pattern else {
                square_at(&mut canvas, *corner, design.units);
                continue;
            };
            let color = &colors[pattern.cuts[0].material.as_str()];
            let fill = (medium == Medium::Screen).then_some(color.as_str());
            draw(&mut canvas, pattern, *corner, item.is_on_side, fill, zoom);
        }
        Self { canvas, paper }
    }

    /// The corner of each page that has something on it, with its name: a letter for the column and a number
    /// for the row.
    pub fn pages(&self) -> Vec<(String, Point)> {
        let (step, area) = (self.paper.step(), self.paper.area());
        let mut out = Vec::new();
        for (row, y) in stops(self.canvas.height, step.y).enumerate() {
            for (column, x) in stops(self.canvas.width, step.x).enumerate() {
                let corner = Point::new(x, y);
                if self.canvas.has_any(corner, area) {
                    out.push((format!("{}{}", letters(column), row + 1), corner));
                }
            }
        }
        out
    }
}

/// A to Z for the first columns, and AA, AB and so on after them.
fn letters(column: usize) -> String {
    let last = char::from(b'A' + u8::try_from(column % 26).unwrap_or(0));
    match column / 26 {
        0 => last.to_string(),
        before => letters(before - 1) + &last.to_string(),
    }
}

fn stops(length: f64, step: f64) -> impl Iterator<Item = f64> {
    std::iter::successors(Some(0.0), move |at| Some(at + step))
        .take_while(move |at| *at == 0.0 || *at + OVERLAP < length)
}

struct Layout {
    corners: Vec<Point>,
    width: f64,
    height: f64,
}

impl Layout {
    /// How many pages it takes. Of two that take the same, the one that is closer to a square is better.
    fn cost(&self, paper: Paper) -> f64 {
        let step = paper.step();
        let pages = |length: f64, step: f64| ((length - OVERLAP) / step).ceil().max(1.0);
        let pages = pages(self.width, step.x) * pages(self.height, step.y);
        let (long, short) = (self.width.max(self.height), self.width.min(self.height));
        pages + (1.0 - short / long)
    }
}

/// Puts shapes into rows. One that fits on a page is not divided over two.
fn lay_out(sizes: &[Vec2], paper: Paper, columns: f64) -> Layout {
    let (step, area) = (paper.step(), paper.area());
    let on_page = |at: f64, length: f64, step: f64, area: f64| {
        let page = (at / step).floor();
        if length > area || at + length <= page * step + area {
            return at;
        }
        // Where there is room, clear of the strip that the page before has as well.
        (page + 1.0) * step + (area - length).min(OVERLAP + 1.0)
    };
    let width = columns * step.x + OVERLAP;
    let (mut x, mut y, mut high, mut used) = (0.0, 0.0, 0.0_f64, 0.0_f64);
    let mut corners = Vec::new();
    for size in sizes {
        let mut at = on_page(x, size.x, step.x, area.x);
        if at + size.x > width && x > 0.0 {
            (y, high, at) = (y + high + GAP, 0.0, 0.0);
        }
        if high == 0.0 {
            y = on_page(y, size.y, step.y, area.y);
        }
        corners.push(Point::new(at, y));
        used = used.max(at + size.x);
        x = at + size.x + GAP;
        high = high.max(size.y);
    }
    Layout {
        corners,
        width: used + 1.0,
        height: y + high + 1.0,
    }
}

/// The fabrics' own colors, light enough to write on, or one shade for each.
pub fn colors(design: &Design) -> BTreeMap<&str, String> {
    let shades = SHADES.iter().cycle();
    let named = design.materials.iter().zip(shades);
    let color = |(material, shade): (Option<[u8; 3]>, &&str)| {
        let Some(own) = material else {
            return (*shade).to_owned();
        };
        let [r, g, b] = own.map(|part| 255 - (255 - part) / 2);
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    named
        .map(|((name, material), shade)| (name.as_str(), color((material.color, shade))))
        .collect()
}

/// Draws the square that shows whether a printer kept the scale.
pub fn square_at(canvas: &mut Canvas, corner: Point, units: Units) {
    let (side, text) = square(units);
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let line = corners.map(|(x, y)| corner + side * Vec2::new(x, y));
    canvas.line(&line, true, CUT);
    let middle = corner + Vec2::new(side, side) / 2.0;
    canvas.title(text, middle, 5.0, Anchor::Middle);
}

/// `zoom` enlarges the text, which is upright also on a pattern that lies on its side.
fn draw(
    canvas: &mut Canvas,
    pattern: &Pattern,
    corner: Point,
    is_on_side: bool,
    fill: Option<&str>,
    zoom: f64,
) {
    let small = 2.6 * zoom;
    let (low, high) = corners(&pattern.cut_line);
    let turned = |v: Vec2| {
        if is_on_side {
            Vec2::new(v.y, v.x)
        } else {
            Vec2::new(v.x, -v.y)
        }
    };
    // The corner of the pattern that comes to the upper left.
    let first = if is_on_side {
        low
    } else {
        Point::new(low.x, high.y)
    };
    let place = |p: &Point| corner + turned(*p - first);
    let placed = |line: &[Point]| line.iter().map(place).collect::<Vec<Point>>();
    let sewing = placed(&pattern.sewing_line);
    if let Some(fill) = fill {
        canvas.area(&placed(&pattern.cut_line), fill);
    }
    canvas.line(&sewing, true, SEW);
    for (_, mark) in &pattern.marks {
        match placed(mark)[..] {
            [at] => canvas.dot(at, 1.0, BLUE),
            ref line => canvas.line(line, false, MARK),
        }
    }
    canvas.line(&placed(&pattern.cut_line), true, CUT);
    for notch in &pattern.notches {
        canvas.line(&[place(&notch.outer), place(&notch.inner)], false, CUT);
    }
    let inward = |label: &Label| turned(label.inward);
    // A circle stays at its edge, and the texts keep clear of it.
    let is_circle = |label: &&Label| label.is_letter() && label.text.len() <= 3;
    let mut texts = Texts {
        canvas,
        outline: closed(&placed(&pattern.cut_line)),
        taken: Vec::new(),
    };
    for label in pattern.labels.iter().filter(is_circle) {
        let at = place(&label.at) + inward(label) * 2.0 * small;
        texts.canvas.dot(at, small, RED);
        texts.write(&label.text, at, 1.15 * small, "#ffffff", Anchor::Middle);
    }
    for label in pattern.labels.iter().filter(|l| !is_circle(l)) {
        let (at, inward) = (place(&label.at), inward(label));
        let side = match inward.x {
            x if x > 0.4 => Anchor::Start,
            x if x < -0.4 => Anchor::End,
            _ => Anchor::Middle,
        };
        // Closer to the edge where the pattern is narrow.
        let near = [3.0, 2.2, 1.5].map(|far| (at + inward * far * small, side));
        texts.write_near(&label.text, &near, small, RED);
    }
    for (name, mark) in pattern.marks.iter().filter(|(name, _)| !name.is_empty()) {
        let line = placed(mark);
        let (low, high) = corners(&line);
        // Below a form, and beside a line or a dot.
        let y = if line.len() > 2 {
            high.y + small
        } else {
            f64::midpoint(low.y, high.y) - small
        };
        let right = (Point::new(low.x + 2.0, y), Anchor::Start);
        let left = (high.x - 2.0).max(low.x) - 2.0;
        let left = (Point::new(left, y), Anchor::End);
        let middle = Point::new(f64::midpoint(low.x, high.x), y);
        texts.write_near(name, &[right, left, (middle, Anchor::Middle)], small, BLUE);
    }
    let marks = pattern.marks.iter().map(|(_, mark)| placed(mark));
    let sides = |line: Vec<Point>| {
        let side = |ends: &[Point]| PathSeg::Line(kurbo::Line::new(ends[0], ends[1]));
        line.windows(2).map(side).collect::<Vec<_>>()
    };
    let up = turned(Vec2::new(0.0, 1.0));
    name(texts, pattern, &sewing, marks.flat_map(sides), up, zoom);
}

/// The texts on a pattern, which keep clear of each other and inside of the pattern where there is room.
struct Texts<'a> {
    canvas: &'a mut Canvas,
    outline: BezPath,
    taken: Vec<Rect>,
}

/// The height of a line of text, as a share of its size.
const ROW: f64 = 1.3;

/// The box around some lines of text, with the first line at a place.
fn around(rows: &[&str], at: Point, size: f64, anchor: Anchor) -> Rect {
    let wide = rows.iter().map(|row| text_width(row, size));
    let wide = wide.fold(0.0, f64::max);
    let left = match anchor {
        Anchor::Start => 0.0,
        Anchor::Middle => wide / 2.0,
        Anchor::End => wide,
    };
    let count = f64::from(u32::try_from(rows.len()).unwrap_or(1));
    let corner = at - Vec2::new(left, ROW / 2.0 * size);
    Rect::from_origin_size(corner, (wide, count * ROW * size))
}

impl Texts<'_> {
    /// Writes a text at the first of some places that has room for it, or above or below one of them. Its parts,
    /// with a slash between them, go below each other when they do not fit in one line. Without room anywhere, it
    /// is at the first place.
    fn write_near(&mut self, text: &str, places: &[(Point, Anchor)], size: f64, color: &str) {
        let parts: Vec<&str> = text.split(" / ").collect();
        let whole = [text];
        // Letters are short enough for one line. Names are read more easily in several.
        let layouts: &[&[&str]] = if text.contains('(') {
            &[&parts]
        } else {
            &[&whole, &parts]
        };
        let shifts = [0.0, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0, -4.0, 4.0, -6.0, 6.0];
        let mut tried = layouts.iter().flat_map(|rows| {
            let at = |shift: f64| {
                let by = Vec2::new(0.0, shift * ROW * size);
                places
                    .iter()
                    .map(move |(at, anchor)| (*rows, *at + by, *anchor))
            };
            shifts.into_iter().flat_map(at).collect::<Vec<_>>()
        });
        let is_free = |(rows, at, anchor): &(&[&str], Point, Anchor)| {
            let own = around(rows, *at, size, *anchor);
            self.is_inside(own) && self.is_free(own)
        };
        let first = || (layouts[0], places[0].0, places[0].1);
        let (rows, at, anchor) = tried.find(is_free).unwrap_or_else(first);
        self.taken.push(around(rows, at, size, anchor));
        for (row, line) in (0..).map(f64::from).zip(rows) {
            let below = Vec2::new(0.0, row * ROW * size);
            self.canvas.text(line, at + below, size, color, anchor);
        }
    }

    fn write(&mut self, text: &str, at: Point, size: f64, color: &str, anchor: Anchor) {
        self.taken.push(around(&[text], at, size, anchor));
        self.canvas.text(text, at, size, color, anchor);
    }

    fn is_free(&self, own: Rect) -> bool {
        let mut taken = self.taken.iter();
        taken.all(|other| own.intersect(*other).area() == 0.0)
    }

    /// No side of the outline goes through the box, as between two fingers of a glove.
    fn is_inside(&self, own: Rect) -> bool {
        let sides = || self.outline.segments();
        self.outline.contains(own.center())
            && !sides().any(|side| crosses(own, side.start(), side.end()))
    }
}

/// Whether a part of a straight line lies in a box.
fn crosses(area: Rect, from: Point, to: Point) -> bool {
    let along = to - from;
    let mut part = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [
        (from.x, along.x, area.x0, area.x1),
        (from.y, along.y, area.y0, area.y1),
    ] {
        if step.abs() < 1e-9 {
            if start < low || start > high {
                return false;
            }
            continue;
        }
        let (a, b) = ((low - start) / step, (high - start) / step);
        part = (part.0.max(a.min(b)), part.1.min(a.max(b)));
    }
    part.0 <= part.1
}

fn closed(line: &[Point]) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(line[0]);
    line[1..].iter().for_each(|p| path.line_to(*p));
    path.close_path();
    path
}

/// The name of a pattern and what to cut by it, in lines, and how many of them the name takes.
///
/// No line is wider than `widest`, as a multiple of the size of the text.
fn told(pattern: &Pattern, widest: f64) -> (Vec<String>, usize) {
    /// Of the pieces of one fabric.
    const MOST: usize = 8;
    let mut lines = wrapped(&pattern.name, 1.0, 1.5 * widest);
    let titles = lines.len();
    for cut in &pattern.cuts {
        let turned = match cut.turned.len() {
            0 => String::new(),
            count => format!(", {count} turned over"),
        };
        let pieces: Vec<&String> = cut.pieces.iter().chain(&cut.turned).collect();
        let of = format!("{} of {}{turned}", pieces.len(), cut.material);
        // The steps call the pieces by their own names.
        let is_named = pieces[..] == [&pattern.name];
        // More names than that help nobody.
        let text = if is_named || pieces.len() > MOST {
            of
        } else {
            format!("{of}: {}", few(&pieces, MOST, ", "))
        };
        lines.extend(wrapped(&text, 1.0, widest));
    }
    (lines, titles)
}

/// The lines of [`told`], with the widest one and their count as multiples of the size of the text.
struct Lines {
    all: Vec<String>,
    titles: usize,
    widest: f64,
    rows: f64,
}

impl Lines {
    fn new(pattern: &Pattern, width: f64) -> Self {
        let (all, titles) = told(pattern, width);
        let wide = all.iter().map(|line| text_width(line, 1.0));
        Self {
            titles,
            widest: wide.fold(0.0, f64::max),
            rows: f64::from(u32::try_from(all.len()).unwrap_or(1)),
            all,
        }
    }
}

/// The largest text that has room, with its place, and how much is clear around that. `roomiest` finds the place for
/// a text of half a width.
fn fitted(
    layouts: &[Lines],
    largest: f64,
    roomiest: impl Fn(f64) -> (Point, f64),
) -> (f64, &Lines, Point, f64) {
    /// The last size that is tried is not much below this.
    const SMALLEST_MM: f64 = 2.0;
    let mut size = largest;
    loop {
        let tried = layouts.iter().map(|lines| {
            let (at, clear) = roomiest(lines.widest * size / 2.0);
            (lines, at, clear, clear - lines.rows * size * 0.7)
        });
        let tried: Vec<_> = tried.collect();
        let mut fits = tried.iter().filter(|(.., spare)| *spare > 0.0);
        let first = fits.next();
        let found = first.or_else(|| {
            let is_last = size < SMALLEST_MM;
            let best = tried.iter().max_by(|a, b| a.3.total_cmp(&b.3));
            best.filter(|_| is_last)
        });
        if let Some((lines, at, clear, _)) = found {
            return (size, lines, *at, *clear);
        }
        size *= 0.8;
    }
}

/// The name of a pattern, what to cut by it, and the grain, where they have the most room. The arrow has one head, at
/// the top of the pattern, for a fabric that has an up.
fn name(
    texts: Texts,
    pattern: &Pattern,
    sewing: &[Point],
    marks: impl Iterator<Item = PathSeg>,
    up: Vec2,
    zoom: f64,
) {
    const SHORT_MM: f64 = 6.0;
    /// About 30 letters, and fewer for a narrow pattern.
    const WIDTHS: [f64; 3] = [18.0, 12.0, 8.0];
    let outline = closed(sewing);
    let edges: Vec<_> = outline.segments().chain(marks).collect();
    let room = |at: Point| {
        let distance = |s: &PathSeg| s.nearest(at, 0.1).distance_sq;
        let nearest = edges
            .iter()
            .map(distance)
            .fold(f64::INFINITY, f64::min)
            .sqrt();
        if outline.contains(at) {
            nearest
        } else {
            -nearest
        }
    };
    let Texts { canvas, taken, .. } = texts;
    let area = outline.bounding_box();
    let room = |at: Point| {
        let distance = |text: &Rect| {
            let aside = (text.x0 - at.x).max(at.x - text.x1);
            aside.max(text.y0 - at.y).max(at.y - text.y1)
        };
        taken.iter().map(distance).fold(room(at), f64::min)
    };
    // Wide texts need room to both sides more than above and below.
    let score = |at: Point, half: f64| {
        let ends = [at, at - Vec2::new(half, 0.0), at + Vec2::new(half, 0.0)];
        ends.into_iter().map(room).fold(f64::INFINITY, f64::min)
    };
    let places = || {
        (1..20)
            .flat_map(|i| (1..20).map(move |j| (f64::from(i) / 20.0, f64::from(j) / 20.0)))
            .map(|(i, j)| Point::new(area.x0 + i * area.width(), area.y0 + j * area.height()))
    };
    let layouts = WIDTHS.map(|width| Lines::new(pattern, width));
    let roomiest = |half: f64| {
        let scored = places().map(|at| (at, score(at, half)));
        let best = scored.max_by(|a, b| a.1.total_cmp(&b.1));
        best.expect("there are places")
    };
    let (size, lines, at, clear) = fitted(&layouts, 4.5 * zoom, roomiest);
    let Lines {
        all,
        titles,
        widest,
        rows,
    } = lines;
    let first = at.y - (rows - 1.0) * size * 0.7;
    // Wholly on the sheet.
    let half = widest * size / 2.0;
    let middle = at.x.min(canvas.width - half).max(half);
    for ((i, row), line) in (0..).zip((0..).map(f64::from)).zip(all) {
        let at = Point::new(middle, first + row * size * 1.4);
        if i < *titles {
            canvas.title(line, at, size, Anchor::Middle);
        } else {
            canvas.text(line, at, size, GRAY, Anchor::Middle);
        }
    }
    // The grain, below the text or above it.
    let (long, wing) = ((2.0 * clear).clamp(6.0, 40.0), 1.2 * zoom);
    let half = up * long / 2.0;
    let aside = half.y.abs() + 2.0;
    let below = first + rows * size * 1.4 + aside;
    let above = first - size - aside;
    let has_room = |middle: &Point| room(*middle - half).min(room(*middle + half)) > wing;
    let mut beside = [below, above].map(|y| Point::new(at.x, y)).into_iter();
    // Fabric with an up needs the arrow, so a short one goes where there is most room.
    let elsewhere = || {
        let half = up * SHORT_MM / 2.0;
        let text = Rect::new(
            middle - widest * size / 2.0,
            first - size,
            middle + widest * size / 2.0,
            below - aside,
        );
        let free = places().filter(|at| !text.inflate(wing, half.y.abs()).contains(*at));
        let scored = free.map(|at| (at, room(at - half).min(room(at + half))));
        let best = scored.max_by(|a, b| a.1.total_cmp(&b.1));
        best.map(|(at, _)| (at, half))
    };
    let found = beside.find(has_room).map(|at| (at, half));
    let Some((middle, half)) = found.or_else(|| pattern.has_up.then(elsewhere).flatten()) else {
        return;
    };
    let heads = if pattern.has_up { 1 } else { 2 };
    arrow(canvas, [middle - half, middle + half], wing, heads);
}

/// An arrow with a head at its second end, and with two heads at both ends.
fn arrow(canvas: &mut Canvas, [from, to]: [Point; 2], wing: f64, heads: usize) {
    canvas.line(&[from, to], false, GRAIN);
    let back = (from - to) / from.distance(to) * wing;
    let across = Vec2::new(back.y, back.x);
    for (tip, back) in [(to, back), (from, -back)].into_iter().take(heads) {
        let back = tip + back * 2.0;
        canvas.line(&[back - across, tip, back + across], false, GRAIN);
    }
}
