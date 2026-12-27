//! Puts the parts of a small drawing onto the page: colors, lines, letters, and names.

use kurbo::{Affine, Point, Rect, Vec2};

use crate::drawing::{Anchor, Drawing, Look};
use crate::figure::{bounds, unit};
use crate::room::Room;
use crate::style::{BoxStyle, Line, Paint, Rgb, Role, lightness, mixed};

pub(crate) const WHITE: Rgb = [255; 3];
pub(crate) const ZIP: Rgb = [62, 70, 76];
/// A fabric that the style gives no color, such as for a printer without any.
const GRAY: Rgb = [196, 196, 196];

/// The two sides of a fabric in a small drawing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sides {
    pub right: Rgb,
    pub wrong: Rgb,
}

impl Sides {
    /// The colors of the patterns are pale, to save ink on large areas. Small ones can be stronger.
    pub fn new(paint: Paint) -> Self {
        let right = paint.0.map_or(GRAY, |color| {
            let [r, g, b] = color.map(u32::from);
            if r + g + b < 3 * 200 {
                return color;
            }
            #[expect(clippy::cast_possible_truncation, reason = "at most 255")]
            color.map(|part| (255 - 3 * (255 - u32::from(part)).min(75)) as u8)
        });
        Self::of(right)
    }

    /// A fabric whose right side has this color.
    pub fn of(right: Rgb) -> Self {
        Self {
            right,
            wrong: mixed(right, WHITE, 0.72),
        }
    }
}

/// What a drawing is made of, in millimeters on the table. Later parts cover earlier ones.
pub(crate) enum Part {
    /// `cut` is a point and the direction in which the fabric is cut away.
    Fabric {
        points: Vec<Point>,
        color: Rgb,
        cut: Option<(Point, Vec2)>,
    },
    Band {
        points: Vec<Point>,
        color: Rgb,
    },
    Stitches(Vec<Point>),
    /// What lies below the upper layers.
    Hidden(Vec<Point>),
    /// A zip that was sewn in before, seen from the side.
    Zip(Vec<Point>),
    /// The opening of a seam: its middle on the sewing line and on the cut line, and the way
    /// into the fabric.
    Gap {
        at: Point,
        edge: Point,
        into: Vec2,
    },
    /// The edges that a step is about.
    Edge(Vec<Point>),
    /// A place that has to meet the same one of another piece.
    Dot(Point),
    Letter {
        at: Point,
        out: Vec2,
        text: String,
    },
    /// In a free place inside a shape that has the color `on`.
    Name {
        inside: Vec<Point>,
        text: String,
        on: Rgb,
    },
    Arrow {
        at: Point,
        way: Vec2,
    },
}

/// A drawing while its parts are put onto the page.
pub(crate) struct Page<'a> {
    look: &'a Look,
    /// From the table to the page.
    to: Affine,
    size: Vec2,
    out: Drawing,
    /// The places of letters and names.
    boxes: Vec<(Point, Vec2)>,
}

impl Page<'_> {
    /// Brings the parts to their size: the whole width, or less where that is too high.
    pub fn draw(mut parts: Vec<Part>, look: &Look, size: Vec2) -> Drawing {
        /// Room for letters and arrows outside the fabric.
        const PAD_MM: f64 = 6.0;
        let points = parts.iter().flat_map(|part| match part {
            Part::Fabric { points, .. } | Part::Band { points, .. } => points.clone(),
            _ => Vec::new(),
        });
        let area: Rect = bounds(points);
        let room = size - Vec2::new(2.0 * PAD_MM, 2.0 * PAD_MM);
        let scale = (room.x / area.width()).min(room.y / area.height());
        let height = area.height() * scale + 2.0 * PAD_MM;
        let left = (size.x - area.width() * scale) / 2.0;
        let mut page = Page {
            look,
            to: Affine::translate((left, PAD_MM))
                * Affine::scale(scale)
                * Affine::translate((-area.x0, -area.y0)),
            size: Vec2::new(size.x, height),
            out: Drawing {
                width_mm: size.x,
                height_mm: height,
                ..Drawing::default()
            },
            boxes: Vec::new(),
        };
        // Words go where nothing else is.
        parts.sort_by_key(|part| match part {
            Part::Name { .. } => 2,
            Part::Gap { .. } => 1,
            _ => 0,
        });
        for part in parts {
            page.part(part);
        }
        page.out
    }

    fn all(&self, points: Vec<Point>) -> Vec<Point> {
        points.into_iter().map(|p| self.to * p).collect()
    }

    /// A line in the color of another one.
    fn line(&mut self, points: Vec<Point>, closed: bool, color: Paint, width: f64, dash: &[f64]) {
        let line = Line {
            color,
            width,
            dash: dash.to_vec(),
        };
        self.out.line(points, closed, "figure", &line);
    }

    fn part(&mut self, part: Part) {
        let lines = &self.look.style.lines;
        let (ink, thread) = (lines.cut.color, lines.sew.color);
        match part {
            Part::Fabric { points, color, cut } => {
                let points = self.all(points);
                self.out.area(points.clone(), "figure", Paint(Some(color)));
                match cut {
                    None => self.line(points, true, ink, 0.25, &[]),
                    Some((at, way)) => self.torn(&points, self.to * at, way, ink),
                }
            }
            Part::Band { points, color } => {
                let points = self.all(points);
                self.out.area(points.clone(), "figure", Paint(Some(color)));
                self.line(points, true, ink, 0.25, &[]);
            }
            Part::Stitches(points) => {
                let line = Line {
                    color: thread,
                    width: 0.5,
                    dash: vec![1.7, 1.0],
                };
                let points = self.all(points);
                self.out.line(points, false, "stitches", &line);
            }
            Part::Edge(points) => self.line(self.all(points), false, thread, 0.9, &[]),
            Part::Hidden(points) => {
                let is_closed = points.len() > 2;
                self.line(self.all(points), is_closed, ink, 0.25, &[0.8, 0.8]);
            }
            Part::Zip(points) => self.line(self.all(points), false, Paint(Some(ZIP)), 1.3, &[]),
            Part::Dot(at) => {
                let round = BoxStyle {
                    fill: thread,
                    border: Paint(None),
                    border_width: 0.0,
                    radius: 5.0,
                    padding: 0.0,
                };
                let size = Vec2::new(2.2, 2.2);
                self.out.boxed(self.to * at, size, 0.0, &round, "dot");
            }
            Part::Gap { at, edge, into } => self.gap(at, edge, into),
            Part::Letter { at, out, text } => self.letter(at, out, &text),
            Part::Name { inside, text, on } => self.name(self.all(inside), &text, on),
            Part::Arrow { at, way } => self.arrow(self.to * at, unit(way), ink),
        }
    }

    fn gap(&mut self, at: Point, edge: Point, into: Vec2) {
        let (look, text) = (self.look, "leave open");
        let size = Vec2::new(look.width(Role::Note, text), look.capital(Role::Note));
        let reach = into.x.abs() * size.x / 2.0 + into.y.abs() * size.y / 2.0 + 1.4;
        let is_free = |center: Point| {
            let half = size / 2.0;
            let on_page = (half.x..=self.size.x - half.x).contains(&center.x)
                && (half.y..=self.size.y - half.y).contains(&center.y);
            on_page
                && self.boxes.iter().all(|(other, taken)| {
                    let (apart, least) = (center - *other, (size + *taken) / 2.0);
                    apart.x.abs() > least.x || apart.y.abs() > least.y
                })
        };
        // Outside the fabric, where nothing else is drawn, or inside.
        let outside = self.to * edge - into * reach;
        let center = if is_free(outside) {
            outside
        } else {
            self.to * at + into * reach
        };
        self.boxes.push((center, size + Vec2::new(1.0, 1.0)));
        let base = center - Vec2::new(0.0, size.y / 2.0);
        self.out
            .text(look, Role::Note, base, Anchor::Middle, 0.0, text);
    }

    /// The letter of a seam outside the fabric, on the side that `way` points to.
    fn letter(&mut self, at: Point, way: Vec2, text: &str) {
        let look = self.look;
        let style = &look.style.boxes.letter;
        let high = look.capital(Role::Letter) + 1.4 * style.padding;
        let wide = (look.width(Role::Letter, text) + 1.4 * style.padding).max(high);
        let size = Vec2::new(wide, high);
        let reach = way.x.abs() * wide / 2.0 + way.y.abs() * high / 2.0 + 1.0;
        let center = self.to * at + way * reach;
        let center = Point::new(
            center.x.clamp(wide / 2.0, self.size.x - wide / 2.0),
            center.y.clamp(high / 2.0, self.size.y - high / 2.0),
        );
        self.boxes.push((center, size));
        self.out.boxed(center, size, 0.0, style, "letter");
        let base = center - Vec2::new(0.0, look.capital(Role::Letter) / 2.0);
        self.out
            .text(look, Role::Letter, base, Anchor::Middle, 0.0, text);
    }

    /// A name in a free place inside a shape, smaller where there is little room, or left out.
    fn name(&mut self, inside: Vec<Point>, text: &str, on: Rgb) {
        if inside.len() < 3 {
            return;
        }
        let mut free = Room::new(inside);
        for (center, size) in &self.boxes {
            free.fill(*center, *size, 0.0);
        }
        let wish = free.bounds().center();
        for scale in [1.0, 0.85, 0.7] {
            let mut style = self.look.style.scaled(scale);
            if lightness(on) < 0.62 {
                style.text.note.color = Paint(Some(WHITE));
            }
            let look = Look {
                style,
                fonts: self.look.fonts.clone(),
            };
            let capital = look.capital(Role::Note);
            let size = Vec2::new(look.width(Role::Note, text) + 1.0, capital + 1.2);
            if let Some(center) = free.find(size, wish) {
                self.boxes.push((center, size));
                let base = center - Vec2::new(0.0, capital / 2.0);
                self.out
                    .text(&look, Role::Note, base, Anchor::Middle, 0.0, text);
                return;
            }
        }
    }

    /// The outline of a fabric that is cut away at a line, which is drawn as a wave.
    fn torn(&mut self, points: &[Point], at: Point, way: Vec2, color: Paint) {
        const WAVE_MM: f64 = 2.4;
        let is_cut = |p: Point| (p - at).dot(way).abs() < 1e-6;
        let next = points.iter().cycle().skip(1);
        for (a, b) in points.iter().zip(next) {
            if !(is_cut(*a) && is_cut(*b)) {
                self.line(vec![*a, *b], false, color, 0.25, &[]);
                continue;
            }
            let count = (a.distance(*b) / WAVE_MM).round().max(1.0);
            let sides = [0.0, 0.35, 0.0, -0.35].into_iter().cycle();
            let parts = (0..400).map(f64::from).take_while(|i| *i <= 2.0 * count);
            let wave = parts.zip(sides);
            let wave = wave.map(|(i, side)| a.lerp(*b, i / (2.0 * count)) + way * side);
            self.line(wave.collect(), false, color, 0.25, &[]);
        }
    }

    fn arrow(&mut self, at: Point, way: Vec2, color: Paint) {
        const LONG_MM: f64 = 9.0;
        let (from, tip) = (at - way * (LONG_MM / 2.0), at + way * (LONG_MM / 2.0));
        let back = tip - way * 2.6;
        let half = way.turn_90() * 1.3;
        self.line(vec![from, back], false, color, 0.7, &[]);
        self.out
            .area(vec![back - half, tip, back + half], "arrow", color);
    }
}
