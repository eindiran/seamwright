//! Whether the work goes through its own narrow places when it is turned, such as a shoulder or a finger.
//!
//! The form is laid out in small cells. From each of its openings a front moves over it, and what lies
//! ahead of the front hangs on it as one part or as several. The front is a line around the form there. When it is
//! short, and a lot of fabric is behind it, that fabric has to come through a small hole.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::f64::consts::PI;

use kurbo::{Point, Vec2};

use crate::geometry::outline::{EdgeShape, bounds, outward, sewing_line, signed_area};
use crate::sewability::gap::narrow;
use crate::sewability::{Ease, Found, Handling};
use crate::work::form::Form;

struct Cell<'a> {
    piece: &'a str,
    at: Point,
    area: f64,
    thick_mm: f64,
    /// Of the fabric with its allowances.
    volume: f64,
    links: Vec<Link>,
}

struct Link {
    to: usize,
    long: f64,
    /// The length of a front that passes between the two cells.
    wide: f64,
}

struct Cells<'a> {
    all: Vec<Cell<'a>>,
    size_mm: f64,
    /// The cells of each piece by their column and row.
    places: BTreeMap<(&'a str, i64, i64), usize>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a column of cells of at least 2 mm in a piece of fabric"
)]
fn column(mm: f64, size: f64) -> i64 {
    (mm / size).floor() as i64
}

#[expect(clippy::cast_precision_loss, reason = "see column()")]
fn middle(column: i64, size: f64) -> f64 {
    (column as f64 + 0.5) * size
}

fn is_inside(polygon: &[Point], p: Point) -> bool {
    let next = polygon.iter().cycle().skip(1);
    let crossed = polygon.iter().zip(next).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
    });
    crossed.count() % 2 == 1
}

/// What lies ahead of a front.
#[derive(Debug, Clone, Default)]
struct Part {
    area: f64,
    volume: f64,
    front_mm: f64,
    /// Whether another opening lies in it.
    is_open: bool,
    /// How much of the front lies along another opening, which then is no closed line around a tube.
    loose_mm: f64,
    boxes: BTreeMap<usize, (Point, Point)>,
}

impl Part {
    fn grow(&mut self, piece: usize, low: Point, high: Point) {
        let known = self.boxes.entry(piece).or_insert((low, high));
        known.0 = Point::new(known.0.x.min(low.x), known.0.y.min(low.y));
        known.1 = Point::new(known.1.x.max(high.x), known.1.y.max(high.y));
    }

    /// The area across it when it is pulled lengthwise.
    fn across(&self) -> f64 {
        let sides = self.boxes.values().map(|(low, high)| *high - *low);
        let long = sides.map(|s| s.x.max(s.y)).fold(1.0, f64::max);
        self.volume / long
    }
}

/// A place that is too narrow for what lies behind it.
struct Neck<'a> {
    /// The area of the hole there as a share of what has to go through.
    share: f64,
    wide_mm: f64,
    bundle_mm: f64,
    piece: &'a str,
    at: Point,
}

impl<'a> Cells<'a> {
    /// `None` when a thickness is not known.
    fn new(handling: &Handling<'a, '_>, form: &Form<'a>) -> Option<Self> {
        /// Enough to see a place of 2 cm in a shirt.
        const COUNT: f64 = 12_000.0;
        const SMALLEST_MM: f64 = 2.0;
        let design = handling.design;
        let lines: Vec<(&str, Vec<Point>)> = form
            .pieces
            .iter()
            .filter_map(|p| Some((*p, sewing_line(design.panel_of(p)?))))
            .collect();
        let area: f64 = lines.iter().map(|(_, l)| signed_area(l).abs()).sum();
        let size = (area / COUNT).sqrt().max(SMALLEST_MM);
        let mut cells = Self {
            all: Vec::new(),
            size_mm: size,
            places: BTreeMap::new(),
        };
        for (piece, line) in &lines {
            let thick = handling.pulled_thickness(piece)?;
            let (low, high) = bounds(line);
            for i in column(low.x, size)..=column(high.x, size) {
                for j in column(low.y, size)..=column(high.y, size) {
                    let at = Point::new(middle(i, size), middle(j, size));
                    if !is_inside(line, at) {
                        continue;
                    }
                    cells.places.insert((*piece, i, j), cells.all.len());
                    cells.all.push(Cell {
                        piece,
                        at,
                        area: size * size,
                        thick_mm: thick,
                        volume: size * size * thick,
                        links: Vec::new(),
                    });
                }
            }
        }
        cells.link_neighbors(&lines);
        cells.link_seams(handling, form);
        Some(cells)
    }

    fn link(&mut self, a: usize, b: usize, long: f64, wide: f64) {
        self.all[a].links.push(Link { to: b, long, wide });
        self.all[b].links.push(Link { to: a, long, wide });
    }

    fn link_neighbors(&mut self, lines: &[(&'a str, Vec<Point>)]) {
        let lines: BTreeMap<&str, &Vec<Point>> = lines.iter().map(|(p, l)| (*p, l)).collect();
        // With these shares of the size of a cell, a front in any direction gets about its true length.
        let straight = self.size_mm * PI / 8.0;
        let ways = [(1, 0), (0, 1), (1, 1), (1, -1)];
        let places: Vec<_> = self.places.iter().map(|(k, v)| (*k, *v)).collect();
        for ((piece, i, j), here) in places {
            for (across, up) in ways {
                let Some(&there) = self.places.get(&(piece, i + across, j + up)) else {
                    continue;
                };
                let (a, b) = (self.all[here].at, self.all[there].at);
                if !is_inside(lines[piece], a.midpoint(b)) {
                    continue;
                }
                let long = a.distance(b);
                self.link(here, there, long, straight * self.size_mm / long);
            }
        }
    }

    /// The cell of a piece that is closest to a place on its outline.
    fn beside(&self, piece: &'a str, at: Point, into: Vec2) -> Option<usize> {
        let size = self.size_mm;
        let near = at + 0.5 * size * into;
        let (i, j) = (column(near.x, size), column(near.y, size));
        let around = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b)));
        let cells = around.filter_map(|(i, j)| self.places.get(&(piece, i, j)).copied());
        cells.min_by(|a, b| {
            let away = |i: &usize| self.all[*i].at.distance(near);
            away(a).total_cmp(&away(b))
        })
    }

    fn link_seams(&mut self, handling: &Handling<'a, '_>, form: &Form<'a>) {
        /// About what is left of an allowance when it is trimmed.
        const ALLOWANCE_MM: f64 = 7.0;
        let design = handling.design;
        for glue in &form.glues {
            let shapes = glue.sides.each_ref().map(|side| {
                let panel = design.panel_of(side.piece)?;
                EdgeShape::new(panel, panel.edges.get(side.edge)?)
            });
            let [Some(low), Some(high)] = shapes else {
                continue;
            };
            let count = (glue.length_mm / self.size_mm).ceil().max(1.0);
            let wide = glue.length_mm / count;
            let mut k = 0.5;
            while k < count {
                let share = k / count;
                k += 1.0;
                let place = |side: &crate::work::form::Side<'a>, shape: &EdgeShape| {
                    let (at, along) = shape.at(side.from + share * (side.to - side.from));
                    let cell = self.beside(side.piece, at, -outward(along))?;
                    Some((cell, self.all[cell].at.distance(at)))
                };
                let (Some((a, here)), Some((b, there))) =
                    (place(&glue.sides[0], &low), place(&glue.sides[1], &high))
                else {
                    continue;
                };
                for cell in [a, b] {
                    let cell = &mut self.all[cell];
                    cell.volume += wide * ALLOWANCE_MM.min(glue.allowance_mm) * cell.thick_mm;
                }
                self.link(a, b, here + there, wide);
            }
        }
    }

    /// The cells along each opening.
    fn openings(&self, form: &Form<'a>) -> Vec<BTreeSet<usize>> {
        let along = |(piece, line): &(&'a str, Vec<Point>)| {
            let mut cells = BTreeSet::new();
            for pair in line.windows(2).filter(|pair| pair[0] != pair[1]) {
                let long = pair[0].distance(pair[1]);
                let into = -outward((pair[1] - pair[0]) / long);
                let count = (long / self.size_mm).ceil().max(1.0);
                let mut k = 0.5;
                while k < count {
                    cells.extend(self.beside(piece, pair[0].lerp(pair[1], k / count), into));
                    k += 1.0;
                }
            }
            cells
        };
        let openings = form.openings.iter();
        openings
            .map(|o| o.lines.iter().flat_map(along).collect())
            .collect()
    }

    fn depths(&self, from: &BTreeSet<usize>) -> Vec<f64> {
        /// Hundredths of a millimeter, which can be sorted.
        const UNITS: f64 = 100.0;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a way over a piece of work, in hundredths of a millimeter"
        )]
        let units = |mm: f64| (mm * UNITS) as u64;
        let mut depths = vec![f64::INFINITY; self.all.len()];
        let mut heap = BinaryHeap::new();
        for cell in from {
            depths[*cell] = 0.0;
            heap.push((Reverse(0_u64), *cell));
        }
        while let Some((Reverse(at), here)) = heap.pop() {
            if at > units(depths[here]) {
                continue;
            }
            for link in &self.all[here].links {
                let depth = depths[here] + link.long;
                if depth < depths[link.to] {
                    depths[link.to] = depth;
                    heap.push((Reverse(units(depth)), link.to));
                }
            }
        }
        depths
    }

    fn grow(&self, part: &mut Part, cell: &Cell, numbers: &BTreeMap<&str, usize>) {
        let half = Vec2::new(self.size_mm, self.size_mm) / 2.0;
        part.grow(numbers[cell.piece], cell.at - half, cell.at + half);
    }

    /// All that is not in a part.
    fn behind(
        &self,
        part: usize,
        of: &[Option<usize>],
        up: &mut [usize],
        numbers: &BTreeMap<&str, usize>,
    ) -> Part {
        let mut rest = Part::default();
        for (cell, own) in self.all.iter().zip(of) {
            if own.is_none_or(|own| root(up, own) != part) {
                rest.volume += cell.volume;
                self.grow(&mut rest, cell, numbers);
            }
        }
        rest
    }

    /// The narrowest place for what lies behind it, seen from one opening.
    fn neck(
        &self,
        from: &BTreeSet<usize>,
        others: &BTreeSet<usize>,
        opening_mm: f64,
    ) -> Option<Neck<'a>> {
        /// A tip is poked out. What is longer than so many times its width is pulled through itself.
        const LONG: f64 = 2.5;
        const CELLS: f64 = 1.5;
        /// What the front loses at the edges of a tube, as a share of a cell.
        const LOST: f64 = 0.6;
        // Behind an opening that is as narrow, the opening is what is told.
        let widest = 0.95 * opening_mm / 2.0;
        let depths = self.depths(from);
        let names: BTreeSet<&str> = self.all.iter().map(|c| c.piece).collect();
        let numbers: BTreeMap<&str, usize> = names.into_iter().zip(0..).collect();
        let mut order: Vec<usize> = (0..self.all.len())
            .filter(|i| depths[*i].is_finite())
            .collect();
        order.sort_by(|a, b| depths[*b].total_cmp(&depths[*a]));
        let mut of: Vec<Option<usize>> = vec![None; self.all.len()];
        let mut parts: Vec<Part> = Vec::new();
        let mut up: Vec<usize> = Vec::new();
        let mut best: Option<Neck> = None;
        for here in order {
            let cell = &self.all[here];
            let mut part = Part {
                area: cell.area,
                volume: cell.volume,
                is_open: others.contains(&here),
                ..Part::default()
            };
            self.grow(&mut part, cell, &numbers);
            let own = parts.len();
            up.push(own);
            parts.push(Part::default());
            for link in &cell.links {
                let is_loose = others.contains(&here) && others.contains(&link.to);
                let loose = if is_loose { link.wide } else { 0.0 };
                let Some(there) = of[link.to] else {
                    part.front_mm += link.wide;
                    part.loose_mm += loose;
                    continue;
                };
                part.front_mm -= link.wide;
                part.loose_mm -= loose;
                let root = root(&mut up, there);
                if root != own {
                    let known = std::mem::take(&mut parts[root]);
                    up[root] = own;
                    part = joined(part, known);
                }
            }
            of[here] = Some(own);
            let wide = part.front_mm / 2.0 + LOST * self.size_mm;
            let is_long = part.area / 2.0 > LONG * wide * wide;
            // At the opening itself, the front shrinks to nothing cell by cell.
            let is_behind = depths[here] > CELLS * self.size_mm;
            let is_closed = part.loose_mm < 1e-6;
            let is_neck = is_long && is_behind && is_closed && wide < widest;
            if is_neck && part.front_mm / 2.0 > CELLS * self.size_mm {
                let mut found = across(wide, &part);
                let is_worse = |share: f64| {
                    share < EASY && best.as_ref().is_none_or(|b: &Neck| share < b.share)
                };
                if part.is_open && is_worse(found.0) {
                    // The other part can go through instead.
                    let rest = self.behind(own, &of, &mut up, &numbers);
                    let other = across(wide, &rest);
                    found = if other.0 > found.0 { other } else { found };
                }
                if is_worse(found.0) {
                    best = Some(Neck {
                        share: found.0,
                        wide_mm: wide,
                        bundle_mm: found.1,
                        piece: cell.piece,
                        at: cell.at,
                    });
                }
            }
            parts[own] = part;
        }
        best
    }
}

/// The least hole that the work slips through, as a share of its bundle. It is the one of the opening itself.
const EASY: f64 = 1.5;

/// The hole of a flat tube as a share of what goes through it, and how thick that is as a bundle.
fn across(wide: f64, part: &Part) -> (f64, f64) {
    let bundle = part.across().max(1e-9);
    let hole = PI / 4.0 * (2.0 * wide / PI).powi(2);
    (hole / bundle, (4.0 * bundle / PI).sqrt())
}

fn joined(mut one: Part, other: Part) -> Part {
    one.area += other.area;
    one.volume += other.volume;
    one.front_mm += other.front_mm;
    one.loose_mm += other.loose_mm;
    one.is_open |= other.is_open;
    for (piece, (low, high)) in other.boxes {
        one.grow(piece, low, high);
    }
    one
}

fn root(up: &mut [usize], mut at: usize) -> usize {
    while up[at] != at {
        up[at] = up[up[at]];
        at = up[at];
    }
    at
}

impl<'a> Handling<'a, '_> {
    /// A place that the work is pulled through when it is turned, behind its opening.
    pub(super) fn narrow_place(&self, piece: &'a str) -> Option<Found> {
        const LEAST: f64 = 0.3;
        let (_, seams) = self.work.whole_form(piece);
        let is_open = |seam: &str| !self.work.closed.contains(seam);
        let form = Form::new(self.design, piece, seams, is_open);
        let cells = Cells::new(self, &form)?;
        let openings = cells.openings(&form);
        let necks = openings.iter().enumerate().filter_map(|(i, from)| {
            let others = openings.iter().enumerate().filter(|(j, _)| *j != i);
            let others = others.flat_map(|(_, cells)| cells).copied().collect();
            cells.neck(from, &others, form.openings[i].around_mm)
        });
        let neck = necks.min_by(|a, b| a.share.total_cmp(&b.share))?;
        let ease = match neck.share {
            s if s < LEAST => Ease::Impossible,
            _ => Ease::Difficult,
        };
        let reason = format!(
            "the work is only {} mm wide on \"{}\" near ({:.0} mm, {:.0} mm), and what is pulled through there is a bundle about {:.0} mm across",
            narrow(neck.wide_mm),
            neck.piece,
            neck.at.x,
            neck.at.y,
            neck.bundle_mm
        );
        let instead = "make it wider there, use a thinner fabric, or join what is behind it after the turning";
        Some((ease, reason, Some(instead.to_owned())))
    }
}
