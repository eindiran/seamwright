//! The patterns of a design at true size, on one sheet that is laid out over the pages of a printer.

use std::collections::BTreeMap;

use kurbo::{BezPath, ParamCurveNearest, Shape};
use seamwright_core::{Design, Pattern, Point, Vec2, patterns};

use crate::canvas::{Anchor, BLUE, Canvas, GRAY, INK, Line, RED, corners, text_width};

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

    /// What is printed on a page.
    pub fn area(self) -> Vec2 {
        Vec2::new(self.width - 2.0 * MARGIN, self.height - 2.0 * MARGIN)
    }

    /// How far one page goes on from the last one.
    pub fn step(self) -> Vec2 {
        self.area() - Vec2::new(OVERLAP, OVERLAP)
    }
}

pub struct Sheet {
    pub canvas: Canvas,
    pub paper: Paper,
}

impl Sheet {
    /// A sheet for a screen has the colors of the fabrics, and text that is still legible when all of it is
    /// shown at once.
    pub fn new(design: &Design, paper: Paper, is_for_screen: bool) -> Self {
        /// The name of a small piece is wider than the piece.
        const NARROWEST: f64 = 80.0;
        let all = patterns(design);
        let mut drawn: Vec<(&Pattern, Vec2)> = all
            .iter()
            .filter(|p| !p.is_strip)
            .map(|p| (p, Vec2::from(p.size_mm())))
            .collect();
        drawn.sort_by(|a, b| b.1.y.total_cmp(&a.1.y));
        let widest = drawn.iter().map(|(_, size)| size.x).fold(0.0, f64::max);
        let sizes: Vec<Vec2> = drawn.iter().map(|(_, size)| *size).collect();
        let fewest = (widest / paper.step().x).ceil().max(1.0);
        let layouts = (0..8).map(|more| lay_out(&sizes, paper, fewest + f64::from(more)));
        let layout = layouts.min_by(|a, b| a.cost(paper).total_cmp(&b.cost(paper)));
        let layout = layout.expect("there are eight");
        let colors = colors(design);
        let mut canvas = Canvas::new(layout.width.max(NARROWEST), layout.height);
        let longest = layout.width.max(layout.height);
        let zoom = if is_for_screen {
            (longest / 400.0).max(1.0)
        } else {
            1.0
        };
        for ((pattern, _), corner) in drawn.iter().zip(&layout.corners) {
            let fill = is_for_screen.then(|| colors[pattern.cuts[0].material.as_str()].as_str());
            draw(&mut canvas, pattern, *corner, fill, zoom);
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
        if length <= area && at + length > page * step + area {
            (page + 1.0) * step
        } else {
            at
        }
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

/// `zoom` enlarges the text.
fn draw(canvas: &mut Canvas, pattern: &Pattern, corner: Point, fill: Option<&str>, zoom: f64) {
    let small = 2.6 * zoom;
    let (low, high) = corners(&pattern.cut_line);
    let (left, top) = (low.x, high.y);
    let place = |p: &Point| Point::new(corner.x + p.x - left, corner.y + top - p.y);
    let placed = |line: &[Point]| line.iter().map(place).collect::<Vec<Point>>();
    let sewing = placed(&pattern.sewing_line);
    if let Some(fill) = fill {
        canvas.area(&placed(&pattern.cut_line), fill);
    }
    canvas.line(&sewing, true, SEW);
    for (name, mark) in &pattern.marks {
        let line = placed(mark);
        match line[..] {
            [at] => canvas.dot(at, 1.0, BLUE),
            _ => canvas.line(&line, false, MARK),
        }
        let (low, high) = corners(&line);
        // Below a form, and beside a line or a dot.
        let y = if line.len() > 2 {
            high.y + small
        } else {
            f64::midpoint(low.y, high.y) - small
        };
        let beside = Point::new(low.x + 2.0, y);
        canvas.text(name, beside, small, BLUE, Anchor::Start);
    }
    canvas.line(&placed(&pattern.cut_line), true, CUT);
    for notch in &pattern.notches {
        canvas.line(&[place(&notch.outer), place(&notch.inner)], false, CUT);
    }
    for label in &pattern.labels {
        let inward = Vec2::new(label.inward.x, -label.inward.y);
        if label.text.len() <= 3 {
            let at = place(&label.at) + inward * 2.0 * small;
            canvas.dot(at, small, RED);
            canvas.text(&label.text, at, 1.15 * small, "#ffffff", Anchor::Middle);
        } else {
            let anchor = match inward.x {
                x if x > 0.4 => Anchor::Start,
                x if x < -0.4 => Anchor::End,
                _ => Anchor::Middle,
            };
            // An opening is on an edge that has a letter as well.
            let deep = if label.text.starts_with("leave ") {
                3.0
            } else {
                1.5
            };
            let at = place(&label.at) + inward * deep * small;
            canvas.text(&label.text, at, small, RED, anchor);
        }
    }
    name(canvas, pattern, &sewing, zoom);
}

/// The name of a pattern, what to cut by it, and the grain, where they have the most room.
fn name(canvas: &mut Canvas, pattern: &Pattern, sewing: &[Point], zoom: f64) {
    let mut lines = vec![pattern.name.clone()];
    for cut in &pattern.cuts {
        let turned = match cut.turned.len() {
            0 => String::new(),
            count => format!(", {count} turned over"),
        };
        lines.push(format!(
            "{} of {}{turned}",
            cut.pieces.len() + cut.turned.len(),
            cut.material
        ));
    }
    let widest = lines.iter().map(|l| text_width(l, 1.0)).fold(0.0, f64::max);
    let rows = f64::from(u32::try_from(lines.len()).unwrap_or(1));
    let mut outline = BezPath::new();
    outline.move_to(sewing[0]);
    sewing[1..].iter().for_each(|p| outline.line_to(*p));
    outline.close_path();
    let edges: Vec<_> = outline.segments().collect();
    let room = |at: Point| {
        let distance = |s: &kurbo::PathSeg| s.nearest(at, 0.1).distance_sq;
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
    let area = outline.bounding_box();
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
    let mut size = 4.5 * zoom;
    let (at, clear) = loop {
        let half = widest * size / 2.0;
        let scored = places().map(|at| (at, score(at, half)));
        let best = scored
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("there are places");
        if best.1 > rows * size * 0.7 || size < 2.0 {
            break best;
        }
        size *= 0.8;
    };
    let first = at.y - (rows - 1.0) * size * 0.7;
    // Wholly on the sheet.
    let half = widest * size / 2.0;
    let middle = at.x.min(canvas.width - half).max(half);
    for (i, line) in (0..).zip(&lines) {
        let at = Point::new(middle, first + f64::from(i) * size * 1.4);
        if i == 0 {
            canvas.title(line, at, size, Anchor::Middle);
        } else {
            canvas.text(line, at, size, GRAY, Anchor::Middle);
        }
    }
    // The grain, below the text or above it.
    let (long, wing) = ((2.0 * clear).clamp(6.0, 40.0), 1.2 * zoom);
    let below = first + rows * size * 1.4 + 2.0;
    let above = first - size - 2.0 - long;
    let has_room = |from: &f64| {
        room(Point::new(at.x, *from)) > wing && room(Point::new(at.x, from + long)) > wing
    };
    let Some(start) = [below, above].into_iter().find(has_room) else {
        return;
    };
    let (top, end) = (Point::new(at.x, start), Point::new(at.x, start + long));
    canvas.line(&[top, end], false, GRAIN);
    for (tip, way) in [(top, 2.0 * wing), (end, -2.0 * wing)] {
        let wings = [tip + Vec2::new(-wing, way), tip, tip + Vec2::new(wing, way)];
        canvas.line(&wings, false, GRAIN);
    }
}
