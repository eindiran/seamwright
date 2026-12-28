//! Shapes and text in millimeters, which the SVG and PDF writers both draw from.

use std::ops::Range;

use kurbo::{
    Affine, BezPath, Circle, ParamCurve, ParamCurveNearest, Point, Rect, RoundedRect, Shape, Vec2,
};
use seamwright_kernel::{CutPattern, LabelKind, PleatLines};

use crate::describe::capitalized;
use crate::font::Fonts;
use crate::lists::turned_names;
use crate::nested::nested;
use crate::range::Nest;
use crate::room::Room;
use crate::style::{
    Allowance, BoxStyle, Case, Line, NotchShape, Paint, Rgb, Role, Style, Title, TitleLine, mixed,
};

/// A style with its fonts.
pub struct Look {
    pub(crate) style: Style,
    pub(crate) fonts: Fonts,
}

impl Look {
    /// A look by the name of a built-in style, or from a style file.
    pub fn load(name_or_file: &str) -> anyhow::Result<Self> {
        let style = Style::load(name_or_file)?;
        let fonts = Fonts::load(&style)?;
        Ok(Self { style, fonts })
    }

    /// Texts whose fonts are not installed, with what is used instead.
    #[must_use]
    pub fn missing_fonts(&self) -> Vec<String> {
        let missing = Role::ALL
            .into_iter()
            .filter(|role| self.fonts.of(*role).is_stand_in);
        missing
            .map(|role| {
                let wanted = self.style.text.of(role).font.join(", ");
                let used = &self.fonts.of(role).family;
                format!(
                    "none of the fonts for text.{} is installed ({wanted}), so it is in {used}",
                    role.name()
                )
            })
            .collect()
    }

    /// The materials that the style colors and the patterns do not use.
    #[must_use]
    pub fn unused_materials(&self, nests: &[Nest]) -> Vec<&str> {
        let is_unused = |name: &&String| nests.iter().all(|n| n.base().material != **name);
        let named = self.style.materials.keys();
        named.filter(is_unused).map(String::as_str).collect()
    }

    pub(crate) fn width(&self, role: Role, text: &str) -> f64 {
        let font = self.fonts.of(role);
        font.width(&self.cased(role, text), self.style.text.of(role).size)
    }

    pub(crate) fn capital(&self, role: Role) -> f64 {
        self.fonts.of(role).capital(self.style.text.of(role).size)
    }

    fn cased(&self, role: Role, text: &str) -> String {
        match self.style.text.of(role).case {
            Case::AsWritten => text.to_owned(),
            Case::Upper => text.to_uppercase(),
        }
    }

    /// Breaks a text into lines that are at most this wide, at spaces.
    pub(crate) fn wrap(&self, role: Role, text: &str, width_mm: f64) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let last = lines.last_mut().expect("there is always a line");
            let longer = if last.is_empty() {
                word.to_owned()
            } else {
                format!("{last} {word}")
            };
            if last.is_empty() || self.width(role, &longer) <= width_mm {
                *last = longer;
            } else {
                lines.push(word.to_owned());
            }
        }
        lines
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    pub color: Rgb,
    pub width_mm: f64,
    /// Lengths of ink and gap in turn. Empty for a line without gaps.
    pub dash_mm: Vec<f64>,
}

impl Stroke {
    fn new(line: &Line) -> Option<Self> {
        let color = line.color.0.filter(|_| line.width > 0.0)?;
        Some(Self {
            color,
            width_mm: line.width,
            dash_mm: line.dash.clone(),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Mark {
    /// The inside of a polygon.
    Area {
        points: Vec<Point>,
        class: &'static str,
        color: Rgb,
    },
    Line {
        points: Vec<Point>,
        closed: bool,
        class: &'static str,
        stroke: Stroke,
    },
    Shape {
        path: BezPath,
        class: &'static str,
        fill: Option<Rgb>,
        stroke: Option<Stroke>,
    },
    Text {
        /// The start of the baseline.
        at: Point,
        /// In radians, counterclockwise.
        angle: f64,
        role: Role,
        size_mm: f64,
        color: Rgb,
        text: String,
    },
}

/// The marks that belong to one pattern.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub name: String,
    pub pieces: Vec<String>,
    pub marks: Range<usize>,
}

/// Marks on a page with its origin at the lower left and y pointing up.
#[derive(Debug, Clone, Default)]
pub struct Drawing {
    pub width_mm: f64,
    pub height_mm: f64,
    /// Behind everything, on a screen.
    pub(crate) background: Option<Rgb>,
    pub(crate) marks: Vec<Mark>,
    /// Only on a sheet with all patterns.
    pub(crate) groups: Vec<Group>,
}

/// Where a text starts, in relation to a point on its baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchor {
    Start,
    Middle,
    End,
}

impl Drawing {
    pub(crate) fn area(&mut self, points: Vec<Point>, class: &'static str, color: Paint) {
        if let Some(color) = color.0 {
            self.marks.push(Mark::Area {
                points,
                class,
                color,
            });
        }
    }

    pub(crate) fn line(
        &mut self,
        points: Vec<Point>,
        closed: bool,
        class: &'static str,
        line: &Line,
    ) {
        if let Some(stroke) = Stroke::new(line) {
            self.marks.push(Mark::Line {
                points,
                closed,
                class,
                stroke,
            });
        }
    }

    pub(crate) fn text(
        &mut self,
        look: &Look,
        role: Role,
        at: Point,
        anchor: Anchor,
        angle: f64,
        text: &str,
    ) {
        let style = look.style.text.of(role);
        let Some(color) = style.color.0.filter(|_| !text.is_empty()) else {
            return;
        };
        let back = match anchor {
            Anchor::Start => 0.0,
            Anchor::Middle => 0.5,
            Anchor::End => 1.0,
        } * look.width(role, text);
        self.marks.push(Mark::Text {
            at: at - Vec2::from_angle(angle) * back,
            angle,
            role,
            size_mm: style.size,
            color,
            text: look.cased(role, text),
        });
    }

    /// A box around a center, turned by an angle.
    pub(crate) fn boxed(
        &mut self,
        center: Point,
        size: Vec2,
        angle: f64,
        style: &BoxStyle,
        class: &'static str,
    ) {
        let border = Line {
            color: style.border,
            width: style.border_width,
            dash: Vec::new(),
        };
        let stroke = Stroke::new(&border);
        if style.fill.0.is_none() && stroke.is_none() {
            return;
        }
        let rect = Rect::from_center_size(Point::ORIGIN, size.to_size());
        let radius = style.radius.min(size.x.min(size.y) / 2.0);
        let path = RoundedRect::from_rect(rect, radius).to_path(1e-3);
        self.marks.push(Mark::Shape {
            path: Affine::translate(center.to_vec2()) * Affine::rotate(angle) * path,
            class,
            fill: style.fill.0,
            stroke,
        });
    }

    fn circle(&mut self, center: Point, radius: f64, class: &'static str, line: &Line) {
        let solid = Line {
            dash: Vec::new(),
            ..line.clone()
        };
        if let Some(stroke) = Stroke::new(&solid) {
            self.marks.push(Mark::Shape {
                path: Circle::new(center, radius).to_path(1e-3),
                class,
                fill: None,
                stroke: Some(stroke),
            });
        }
    }

    /// Adds another drawing, made larger or smaller and then moved.
    pub(crate) fn place(&mut self, other: Self, scale: f64, by: Vec2) {
        let moved = |p: Point| (p.to_vec2() * scale + by).to_point();
        let all = |points: Vec<Point>| points.into_iter().map(moved).collect();
        let resized = |stroke: Stroke| Stroke {
            color: stroke.color,
            width_mm: stroke.width_mm * scale,
            dash_mm: stroke.dash_mm.iter().map(|d| d * scale).collect(),
        };
        self.marks
            .extend(other.marks.into_iter().map(|mark| match mark {
                Mark::Area {
                    points,
                    class,
                    color,
                } => Mark::Area {
                    points: all(points),
                    class,
                    color,
                },
                Mark::Line {
                    points,
                    closed,
                    class,
                    stroke,
                } => Mark::Line {
                    points: all(points),
                    closed,
                    class,
                    stroke: resized(stroke),
                },
                Mark::Shape {
                    path,
                    class,
                    fill,
                    stroke,
                } => Mark::Shape {
                    path: Affine::translate(by) * Affine::scale(scale) * path,
                    class,
                    fill,
                    stroke: stroke.map(resized),
                },
                Mark::Text {
                    at,
                    angle,
                    role,
                    size_mm,
                    color,
                    text,
                } => Mark::Text {
                    at: moved(at),
                    angle,
                    role,
                    size_mm: size_mm * scale,
                    color,
                    text,
                },
            }));
    }
}

/// The angle of a line, turned so that a text along it is not upside down.
fn readable(direction: Vec2) -> f64 {
    let angle = direction.atan2();
    let half = std::f64::consts::FRAC_PI_2;
    if angle > half + 1e-9 {
        angle - 2.0 * half
    } else if angle <= -half + 1e-9 {
        angle + 2.0 * half
    } else {
        angle
    }
}

fn unit(v: Vec2) -> Vec2 {
    v / v.hypot().max(1e-9)
}

/// A pattern while it is drawn.
pub(crate) struct Sketch<'a> {
    pub look: &'a Look,
    pub out: Drawing,
    pub room: Room,
}

impl Sketch<'_> {
    /// The size and the angle of a text's box beside a line, and how far its center is from it.
    fn box_beside(&self, inward: Vec2, role: Role, text: &str) -> (Vec2, f64, f64) {
        let style = match role {
            Role::Letter => &self.look.style.boxes.letter,
            _ => &self.look.style.boxes.note,
        };
        let capital = self.look.capital(role);
        let height = capital + 2.0 * style.padding;
        let width = (self.look.width(role, text) + 2.0 * style.padding).max(height);
        // Letters stay upright, so that they are found quickly. Longer texts follow the line.
        let (angle, reach) = if role == Role::Letter {
            (
                0.0,
                inward.x.abs() * width / 2.0 + inward.y.abs() * height / 2.0,
            )
        } else {
            (readable(Vec2::new(-inward.y, inward.x)), height / 2.0)
        };
        (Vec2::new(width, height), angle, reach + 0.4 * capital)
    }

    /// A text in a box beside a line, on the side that `inward` points to.
    fn beside(&mut self, on_line: Point, inward: Vec2, role: Role, text: &str) {
        let _ = self.beside_if(on_line, inward, role, text, false); // Always drawn.
    }

    /// The same, for a text that can be left out where there is no room for it. False when it is.
    fn beside_if(
        &mut self,
        on_line: Point,
        inward: Vec2,
        role: Role,
        text: &str,
        can_be_left_out: bool,
    ) -> bool {
        let (size, angle, reach) = self.box_beside(inward, role, text);
        let (width, height) = (size.x, size.y);
        // Beside the line, or as little as possible along it or away from it to a free place.
        let first = on_line + inward * reach;
        let along = inward.turn_90();
        // In small steps, as a narrow space can be missed, and up to where the next text lies clear.
        let level = Vec2::from_angle(angle);
        let extent = width * along.dot(level).abs() + height * along.cross(level).abs();
        let step = 0.5 * height;
        let shifts = std::iter::successors(Some(0.0), |s| Some(s + step));
        let shifts: Vec<f64> = shifts.take_while(|s| *s <= 2.0 * extent + step).collect();
        let mut places = Vec::new();
        // A name that can be left out says nothing far away from its line.
        let (far, wide) = if can_be_left_out {
            (1.0, 0.8 * extent)
        } else {
            (3.0, f64::INFINITY)
        };
        for away in [0.0, 1.0, 2.0, 3.0].into_iter().filter(|a| *a <= far) {
            for shift in shifts.iter().flat_map(|s| [*s, -*s]) {
                if shift.abs() > wide {
                    continue;
                }
                let place = first + along * shift + inward * (away * height);
                places.push((shift.abs() + 1.5 * away * height, place));
            }
        }
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        let is_whole = |center: Point| self.room.is_uncrossed(center, size, angle);
        let has_room = |center: Point| self.room.has_room(center, size, angle);
        let hides_no_text = |center: Point| self.room.covers_no_box(center, size, angle);
        // Lines are also the borders of the pages, where a text would be cut in two.
        let mut places = places.into_iter().map(|p| p.1);
        let free = places.clone().find(|p| has_room(*p) && is_whole(*p));
        let center = match free {
            Some(place) => place,
            // On a narrow piece, a name would only hide the lines.
            None if can_be_left_out => return false,
            None => {
                let next = places.clone().find(|p| hides_no_text(*p) && is_whole(*p));
                next.or_else(|| places.find(|p| hides_no_text(*p)))
                    .unwrap_or(first)
            }
        };
        self.put(center, size, angle, role, text);
        true
    }

    /// The name of a size beside its cut line, in the line's color. False when there is no room.
    pub fn tag(&mut self, on_line: Point, inward: Vec2, name: &str, own: &Look) -> bool {
        let (size, angle, reach) = self.box_beside(inward, Role::Note, name);
        let center = on_line + inward * reach;
        if self.room.hides_text(center, size, angle) {
            return false;
        }
        let down = Vec2::from_angle(angle).turn_90() * (self.look.capital(Role::Note) / 2.0);
        self.out
            .text(own, Role::Note, center - down, Anchor::Middle, angle, name);
        self.room.fill(center, size, angle);
        true
    }

    /// The name of a size, level or upright, past the end of its notch. False when there is no room.
    pub fn name_ahead(&mut self, end: Point, inward: Vec2, name: &str, own: &Look) -> bool {
        let capital = self.look.capital(Role::Note);
        let size = Vec2::new(
            self.look.width(Role::Note, name) + 0.4 * capital,
            1.3 * capital,
        );
        let reach = f64::midpoint(inward.x.abs() * size.x, inward.y.abs() * size.y);
        let center = end + inward * (reach + 0.2 * capital);
        if self.room.hides_text(center, size, 0.0) {
            return false;
        }
        let baseline = center - Vec2::new(0.0, capital / 2.0);
        self.out
            .text(own, Role::Note, baseline, Anchor::Middle, 0.0, name);
        self.room.fill(center, size, 0.0);
        true
    }

    /// A text that goes on from the end of a mark, where there is room for it.
    fn ahead(&mut self, end: Point, inward: Vec2, role: Role, text: &str) {
        let (size, _, _) = self.box_beside(inward, role, text);
        let center = end + inward * (size.x / 2.0 + 0.4 * self.look.capital(role));
        let angle = readable(inward);
        if self.room.has_room(center, size, angle) {
            self.put(center, size, angle, role, text);
        }
    }

    fn put(&mut self, center: Point, size: Vec2, angle: f64, role: Role, text: &str) {
        let (style, class) = match role {
            Role::Letter => (&self.look.style.boxes.letter, "letter"),
            _ => (&self.look.style.boxes.note, "note"),
        };
        self.out.boxed(center, size, angle, style, class);
        let baseline = center - Vec2::from_angle(angle).turn_90() * (self.look.capital(role) / 2.0);
        self.out
            .text(self.look, role, baseline, Anchor::Middle, angle, text);
        self.room.fill(center, size, angle);
    }

    fn sewing_line(&mut self, pattern: &CutPattern) {
        let lines = &self.look.style.lines;
        let is_leg = |a: Point, b: Point| {
            pattern.darts.iter().any(|[from, tip, to]| {
                let same = |p: Point, q: &Point| p.distance(*q) < 1e-6;
                (same(a, from) && same(b, tip)) || (same(a, tip) && same(b, to))
            })
        };
        let line = &pattern.sewing_line;
        let count = if pattern.fold.is_some() {
            line.len() - 1
        } else {
            line.len()
        };
        // The stretches between darts, so that each has its own look.
        let mut stretch: Vec<Point> = Vec::new();
        let mut stretches: Vec<Vec<Point>> = Vec::new();
        for i in 0..count {
            let (a, b) = (line[i], line[(i + 1) % line.len()]);
            if is_leg(a, b) {
                stretches.push(std::mem::take(&mut stretch));
                continue;
            }
            if stretch.is_empty() {
                stretch.push(a);
            }
            stretch.push(b);
        }
        stretches.push(stretch);
        if pattern.darts.is_empty() {
            self.out
                .line(line.clone(), pattern.fold.is_none(), "sew", &lines.sew);
        } else {
            for stretch in stretches.into_iter().filter(|s| s.len() > 1) {
                self.out.line(stretch, false, "sew", &lines.sew);
            }
        }
        for dart in &pattern.darts {
            self.out.line(dart.to_vec(), false, "dart", &lines.dart);
            let radius = 0.4 * self.look.style.text.note.size;
            self.out.circle(dart[1], radius, "dart", &lines.dart);
        }
        for line in &pattern.dart_hems {
            self.out.line(line.clone(), false, "dart", &lines.dart);
        }
    }

    pub fn notches(&mut self, pattern: &CutPattern) {
        let style = &self.look.style;
        let own = pattern.own_notches.iter().map(|(_, notch)| notch);
        for notch in pattern.notches.iter().chain(own) {
            let deepest = notch.outer.distance(notch.inner);
            let inward = unit(notch.inner - notch.outer);
            if deepest < 1e-6 {
                continue;
            }
            // The kernel's mark leaves room before the stitching.
            let depth = style.notches.size.min(1.5 * deepest);
            let tip = notch.outer + inward * depth;
            if style.notches.shape == NotchShape::Line {
                self.out
                    .line(vec![notch.outer, tip], false, "notch", &style.lines.notch);
                continue;
            }
            let half = inward.turn_90() * (0.45 * depth);
            let corners = vec![notch.outer - half, tip, notch.outer + half];
            self.out.area(corners, "notch", style.lines.notch.color);
        }
    }

    /// The seam that has a notch, where the other piece of a pair has none in its place.
    pub fn notch_owners(&mut self, pattern: &CutPattern) {
        /// Notches this close to each other share one text.
        const NEAR_MM: f64 = 30.0;
        if !self.look.style.show.notes {
            return;
        }
        let mut told: Vec<(&String, Point)> = Vec::new();
        for (letter, notch) in &pattern.own_notches {
            let is_near =
                |(l, at): &(&String, Point)| *l == letter && at.distance(notch.outer) < NEAR_MM;
            // At a cut edge without allowance, there is no notch to name.
            let is_drawn = notch.outer.distance(notch.inner) > 1e-6;
            if !is_drawn || told.iter().any(is_near) {
                continue;
            }
            told.push((letter, notch.outer));
            let inward = unit(notch.inner - notch.outer);
            let line = &pattern.sewing_line;
            let sides = (0..line.len()).map(|i| (line[i], line[(i + 1) % line.len()]));
            let near = sides.map(|(a, b)| {
                let side = kurbo::Line::new(a, b);
                let nearest = side.nearest(notch.outer, 1e-6);
                (nearest.distance_sq, side.eval(nearest.t))
            });
            let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
            let on_line = near.map_or(notch.inner, |(_, place)| place);
            self.beside(on_line, inward, Role::Note, &format!("{letter} only"));
        }
    }

    /// Where a seam has to start or stop, on the sewing line.
    pub fn dots(&mut self, pattern: &CutPattern) {
        let line = &self.look.style.lines.notch;
        let ink = Line {
            dash: Vec::new(),
            ..line.clone()
        };
        for dot in &pattern.dots {
            // The pen fills the circle.
            self.out.circle(*dot, line.width / 2.0, "dot", &ink);
        }
    }

    /// Marks and the tips of darts stay where they are, so they take their space first.
    pub fn marks(&mut self, pattern: &CutPattern) {
        let line = &self.look.style.lines.mark;
        let arm = self.look.style.text.note.size;
        for strap in &pattern.caught {
            self.out.line(strap.line.clone(), false, "strap", line);
            self.room.block(&strap.line);
        }
        for pleat in &pattern.pleats {
            self.pleat(pleat);
        }
        for (_, mark) in &pattern.marks {
            if let [place] = mark[..] {
                let solid = Line {
                    dash: Vec::new(),
                    ..line.clone()
                };
                for arm in [Vec2::new(arm, 0.0), Vec2::new(0.0, arm)] {
                    let cross = vec![place - arm, place + arm];
                    self.out.line(cross, false, "mark", &solid);
                }
                self.out.circle(place, 0.55 * arm, "mark", line);
                self.room.fill(place, Vec2::new(2.0 * arm, 2.0 * arm), 0.0);
            } else {
                self.out.line(mark.clone(), false, "mark", line);
                self.room.block(mark);
            }
        }
    }

    /// The line to fold along, the dotted line that the fold is laid onto, and an arrow from one
    /// to the other.
    fn pleat(&mut self, pleat: &PleatLines) {
        let style = &self.look.style;
        let solid = Line {
            dash: Vec::new(),
            ..style.lines.fold.clone()
        };
        self.out.line(pleat.fold.to_vec(), false, "pleat", &solid);
        self.out
            .line(pleat.onto.to_vec(), false, "pleat", &style.lines.mark);
        self.room.block(&pleat.fold);
        self.room.block(&pleat.onto);
        let size = style.text.note.size;
        for share in [0.3, 0.7] {
            let from = pleat.fold[0].lerp(pleat.fold[1], share);
            let tip = pleat.onto[0].lerp(pleat.onto[1], share);
            let along = unit(tip - from);
            let back = tip - along * size.min(0.6 * tip.distance(from));
            let half = along.turn_90() * (0.35 * size);
            self.out.line(vec![from, back], false, "pleat", &solid);
            self.out.area(
                vec![back - half, tip, back + half],
                "pleat",
                style.lines.fold.color,
            );
        }
    }

    pub fn mark_names(&mut self, pattern: &CutPattern) {
        let arm = self.look.style.text.note.size;
        for strap in &pattern.caught {
            let (foot, inward) = (strap.foot, strap.inward);
            if !self.beside_if(foot, inward, Role::Note, &strap.name, true) {
                self.ahead(foot, inward, Role::Note, &strap.name);
            }
        }
        for (name, mark) in &pattern.marks {
            if let [place] = mark[..] {
                let below = Vec2::new(0.0, -1.0);
                self.beside(place + below * arm, below, Role::Note, name);
            } else if let [first, second, ..] = mark[..] {
                let side = -unit(second - first).turn_90();
                self.beside(first.lerp(second, 0.25), side, Role::Note, name);
            }
        }
    }

    pub fn labels(&mut self, pattern: &CutPattern) {
        let style = &self.look.style;
        let groups = alike(pattern);
        for label in &pattern.labels {
            let (role, show) = match label.kind {
                LabelKind::Seam => (Role::Letter, style.show.letters),
                LabelKind::Finish => (Role::Note, style.show.notes),
            };
            if !show {
                continue;
            }
            let text = all_texts(&label.texts, &groups);
            let dart = pattern
                .darts
                .iter()
                .find(|d| d[1].distance(label.at) < 1e-6);
            let (at, inward) = dart.map_or((label.at, label.inward), |dart| {
                self.beside_dart(*dart, label.inward, &text)
            });
            self.beside(at, inward, role, &text);
        }
    }

    /// Where a seam stays open, and for which of the pieces when that is not so for all.
    /// The gaps of another size, where they are not at the place of the first one's.
    pub fn more_openings(&mut self, pattern: &CutPattern, first: &CutPattern) {
        const SAME_MM: f64 = 3.0;
        if !self.look.style.show.notes {
            return;
        }
        for opening in &pattern.openings {
            let mut known = first.openings.iter();
            if known.any(|o| o.at.distance(opening.at) < SAME_MM) {
                continue;
            }
            // The larger sizes reach beyond the space that is kept free inside the smallest one.
            let text = "leave open";
            let (size, angle, reach) = self.box_beside(opening.inward, Role::Note, text);
            let center = opening.at + opening.inward * reach;
            if !self.room.hides_text(center, size, angle) {
                self.put(center, size, angle, Role::Note, text);
            }
        }
    }

    pub fn openings(&mut self, pattern: &CutPattern) {
        if !self.look.style.show.notes {
            return;
        }
        for opening in &pattern.openings {
            let is_everywhere = opening.names.len() == pattern.all_pieces().len();
            let of = if is_everywhere {
                String::new()
            } else {
                format!(" at {} only", opening.letters.join(" / "))
            };
            let (at, inward) = (opening.at, opening.inward);
            // In a narrow tip, a shorter text says enough. The instructions name the piece.
            let short = if is_everywhere { "leave open" } else { "open" };
            let mut texts = [format!("leave open{of}"), format!("{short}{of}")].into_iter();
            if !texts.any(|text| self.beside_if(at, inward, Role::Note, &text, true)) {
                let letters = opening.letters.join(" / ");
                let text = if is_everywhere {
                    "open".to_owned()
                } else {
                    format!("open: {letters}")
                };
                self.beside(at, inward, Role::Note, &text);
            }
        }
    }

    /// The names of the edges, where there is room for them.
    pub fn edges(&mut self, pattern: &CutPattern) {
        if !self.look.style.show.edges {
            return;
        }
        for edge in &pattern.edges {
            let name = &edge.names[0];
            self.beside_if(edge.at, edge.inward, Role::Note, name, true);
        }
    }

    /// Past the tip of a dart, or beside one of its legs where the tip is crowded.
    fn beside_dart(&self, [from, tip, to]: [Point; 3], ahead: Vec2, text: &str) -> (Point, Vec2) {
        // Clear of the circle at the tip.
        let past = tip + ahead * (0.4 * self.look.style.text.note.size);
        let legs = [
            (from.lerp(tip, 0.5), unit(tip - from).turn_90()),
            (to.lerp(tip, 0.5), -unit(tip - to).turn_90()),
        ];
        let is_free = |(at, inward): &(Point, Vec2)| {
            let (size, angle, reach) = self.box_beside(*inward, Role::Letter, text);
            self.room.has_room(*at + *inward * reach, size, angle)
        };
        let mut places = std::iter::once((past, ahead)).chain(legs);
        places.find(is_free).unwrap_or((past, ahead))
    }

    /// The edge that lies on a fold of the fabric, with a bracket that points to it.
    pub fn fold(&mut self, [from, to]: [Point; 2]) {
        let line = &self.look.style.lines.fold;
        self.out.line(vec![from, to], false, "fold", line);
        let size = self.look.style.text.note.size;
        let along = unit(to - from);
        let inward = along.turn_90();
        let (first, second) = (from.lerp(to, 0.36), from.lerp(to, 0.64));
        let solid = Line {
            dash: Vec::new(),
            ..line.clone()
        };
        let inset = inward * (2.6 * size);
        let bracket = vec![first, first + inset, second + inset, second];
        self.room.block(&bracket);
        self.out.line(bracket, false, "fold", &solid);
        for tip in [first, second] {
            let half = along * (0.35 * size);
            let back = tip + inward * size;
            self.out
                .area(vec![back - half, tip, back + half], "fold", line.color);
        }
        if self.look.style.show.notes {
            let middle = first.midpoint(second) + inset;
            self.beside(middle, inward, Role::Note, "place on the fold");
        }
    }

    /// An arrow along the grain, where it crosses nothing.
    pub fn grain(&mut self) {
        let line = &self.look.style.lines.grain;
        let size = self.look.style.text.note.size;
        let Some((bottom, top)) = self.room.upright(3.0 * size) else {
            return;
        };
        self.out.line(vec![bottom, top], false, "grain", line);
        self.room.block(&[bottom, top]);
        for (tip, up) in [(top, 1.0), (bottom, -1.0)] {
            let back = tip - Vec2::new(0.0, 1.3 * size * up);
            let half = Vec2::new(0.4 * size, 0.0);
            self.out
                .area(vec![back - half, tip, back + half], "grain", line.color);
        }
        self.beside(
            bottom.midpoint(top),
            Vec2::new(-1.0, 0.0),
            Role::Note,
            "grain",
        );
    }

    /// The box that says what the piece is, in a free place near the middle of the shape, or to
    /// the right of a shape that is too small for it.
    pub fn title(&mut self, nest: &Nest, design: &str) {
        let texts = title(nest, design, &self.look.style.title);
        if texts.is_empty() {
            return;
        }
        let area = self.room.bounds();
        let wish = area.origin() + Vec2::new(0.5 * area.width(), 0.55 * area.height());
        for scale in [1.0, 0.8, 0.65, 0.5] {
            for width in [32.0, 22.0, 14.0] {
                let card = Card::new(self.look, &texts, width, scale);
                if let Some(center) = self.room.find(card.size, wish) {
                    self.room.fill(center, card.size, 0.0);
                    card.draw(self.look, center, &mut self.out);
                    return;
                }
            }
        }
        let card = Card::new(self.look, &texts, 22.0, 0.8);
        let gap = 0.5 * self.look.style.text.title.size;
        let center = Point::new(
            self.out.width_mm + gap + card.size.x / 2.0,
            (self.out.height_mm / 2.0).max(card.size.y / 2.0),
        );
        self.out.width_mm += gap + card.size.x;
        self.out.height_mm = self.out.height_mm.max(center.y + card.size.y / 2.0);
        card.draw(self.look, center, &mut self.out);
    }
}

/// Lines of text with room around them.
struct Card {
    lines: Vec<(Role, String)>,
    scale: f64,
    size: Vec2,
}

/// From one baseline to the next, as a multiple of the text's size.
pub(crate) const LINE: f64 = 1.4;

impl Card {
    /// `letters` is the width to wrap at, in letters of the body text.
    fn new(look: &Look, texts: &[(Role, String)], letters: f64, scale: f64) -> Self {
        let limit = letters * look.style.text.body.size * 0.55;
        let mut lines = Vec::new();
        for (role, text) in texts {
            let limit = limit.max(look.width(Role::Title, &texts[0].1));
            lines.extend(
                look.wrap(*role, text, limit)
                    .into_iter()
                    .map(|line| (*role, line)),
            );
        }
        let widths = lines.iter().map(|(role, text)| look.width(*role, text));
        let width = widths.fold(0.0, f64::max);
        let mut height = 0.0;
        let mut before = None;
        for (role, _) in &lines {
            height += Self::drop(look, before, *role);
            before = Some(*role);
        }
        let padding = 2.0 * look.style.boxes.title.padding;
        Self {
            lines,
            scale,
            size: Vec2::new(width + padding, height + padding) * scale,
        }
    }

    /// From the line before, or the top of the text, down to a line's baseline.
    fn drop(look: &Look, before: Option<Role>, role: Role) -> f64 {
        let size = |role| look.style.text.of(role).size;
        match before {
            None => look.capital(role),
            Some(Role::Title) if role != Role::Title => {
                size(role) * LINE + 0.35 * size(Role::Title)
            }
            Some(_) => size(role) * LINE,
        }
    }

    fn draw(self, look: &Look, center: Point, out: &mut Drawing) {
        let mut card = Drawing::default();
        let size = self.size / self.scale;
        card.boxed(Point::ORIGIN, size, 0.0, &look.style.boxes.title, "title");
        let mut y = size.y / 2.0 - look.style.boxes.title.padding;
        let mut before = None;
        for (role, text) in &self.lines {
            y -= Self::drop(look, before, *role);
            before = Some(*role);
            card.text(look, *role, Point::new(0.0, y), Anchor::Middle, 0.0, text);
        }
        out.place(card, self.scale, center.to_vec2());
    }
}

/// How many to cut from each fabric, the pattern's own first.
fn cuts(pattern: &CutPattern) -> Vec<String> {
    /// More names than this are not read one by one.
    const MOST_NAMED: usize = 3;
    let (count, make) = (pattern.pieces.len(), pattern.make);
    let all = count * make;
    let each = if make > 1 {
        format!(" ({count} for each)")
    } else {
        String::new()
    };
    // With several fabrics on one pattern, each line says what it is for.
    let has_names = !pattern.twins.is_empty();
    let use_of = |pieces: &[String], mirrored: &[String]| {
        if has_names && pieces.len() <= MOST_NAMED && mirrored.is_empty() {
            format!(": {}", pieces.join(", "))
        } else {
            String::new()
        }
    };
    let cut = match pattern.mirrored.len() {
        // Unfolded, a piece is the same turned over.
        _ if pattern.fold.is_some() => {
            format!("Cut {all} on the fold from {}{each}", pattern.material)
        }
        0 => format!("Cut {all} from {}{each}", pattern.material),
        m if m == count => format!(
            "Cut {all} from {}{each}, pattern turned over",
            pattern.material
        ),
        m => format!(
            "Cut {} as drawn and {} turned over{}, from {}{each}",
            (count - m) * make,
            m * make,
            turned_names(pattern),
            pattern.material
        ),
    };
    let also = pattern.twins.iter().map(|twin| {
        let count = twin.pieces.len();
        let turned = match twin.mirrored.len() {
            _ if pattern.fold.is_some() => String::new(),
            0 => String::new(),
            m if m == count => ", pattern turned over".to_owned(),
            m if m > MOST_NAMED => format!(", {} of them turned over", m * make),
            m => {
                let names = twin.mirrored.join(", ");
                format!(", {} of them turned over ({names})", m * make)
            }
        };
        let what = use_of(&twin.pieces, &twin.mirrored);
        format!("Cut {} from {}{turned}{what}", count * make, twin.material)
    });
    let cut = cut + &use_of(&pattern.pieces, &pattern.mirrored);
    std::iter::once(cut).chain(also).collect()
}

fn title(nest: &Nest, design: &str, style: &Title) -> Vec<(Role, String)> {
    /// So many letters fit into one line beside the pieces.
    const LONG: usize = 60;
    let pattern = nest.base();
    let all_names = pattern.all_pieces();
    let wanted = &style.lines;
    let has_letters = wanted.iter().any(|w| *w != TitleLine::Name);
    let mut lines = Vec::new();
    for line in wanted {
        match line {
            TitleLine::Name => {
                lines.push((Role::Title, pattern.title.clone()));
                let sizes = nest.sizes_text();
                lines.extend(sizes.map(|text| (Role::Body, capitalized(&text))));
            }
            TitleLine::Cut => {
                lines.extend(cuts(pattern).into_iter().map(|text| (Role::Body, text)));
            }
            TitleLine::Pieces
                if all_names.len() > 1
                    && pattern.title != all_names.join(" + ")
                    && alike(pattern).len() <= MOST_GROUPS =>
            {
                let groups = alike(pattern);
                // Only names in groups are read with the letters.
                let names = |group: &Vec<usize>| {
                    let names = group.iter().map(|i| all_names[*i]);
                    names.collect::<Vec<_>>().join(" + ")
                };
                if groups.len() == 1 {
                    lines.push((Role::Body, all_names.join(" / ")));
                } else {
                    // Many names do not fit into one line.
                    let is_long = all_names.iter().map(|n| n.len()).sum::<usize>() > LONG;
                    let names: Vec<String> = groups.iter().map(names).collect();
                    if is_long {
                        let last = names.len() - 1;
                        let ends = names.into_iter().enumerate();
                        let ends = ends.map(|(i, n)| if i < last { n + " /" } else { n });
                        lines.extend(ends.map(|n| (Role::Body, n)));
                    } else {
                        lines.push((Role::Body, names.join(" / ")));
                    }
                }
            }
            TitleLine::Pieces => {}
            // The cutting list has the measures of each size.
            TitleLine::Size if nest.sizes.len() > 1 => {}
            TitleLine::Size => {
                let (_, height) = pattern.size_mm();
                let unfolded = if pattern.fold.is_some() {
                    " unfolded"
                } else {
                    ""
                };
                let width = pattern.fabric_width_mm();
                lines.push((
                    Role::Body,
                    format!("{width:.0} \u{d7} {height:.0} mm{unfolded}"),
                ));
            }
            TitleLine::Design => lines.push((Role::Body, design.to_owned())),
            TitleLine::Text if style.text.is_empty() => {}
            TitleLine::Text => lines.push((Role::Body, style.text.clone())),
        }
    }
    let differs = |texts: &Vec<String>| texts.iter().any(|t| *t != texts[0]);
    if has_letters && pattern.labels.iter().any(|l| differs(&l.texts)) {
        let how = if alike(pattern).len() <= MOST_GROUPS {
            "Letters in the order of the names"
        } else {
            "Of several letters, the one in the step counts"
        };
        lines.push((Role::Note, how.into()));
    }
    let is_double = |text: &String| has_letters && pattern.fold.is_some() && text.contains(", ");
    if pattern
        .labels
        .iter()
        .any(|l| l.kind == LabelKind::Seam && is_double(&l.texts[0]))
    {
        lines.push((Role::Note, "Second letters are for the other half".into()));
    }
    lines
}

/// The pieces of a pattern that have the same letters everywhere, such as the two layers of a leg, by
/// their places in its list.
fn alike(pattern: &CutPattern) -> Vec<Vec<usize>> {
    let texts = |i: usize| pattern.labels.iter().map(move |l| l.texts.get(i));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..pattern.all_pieces().len() {
        match groups.iter_mut().find(|g| texts(g[0]).eq(texts(i))) {
            Some(group) => group.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
}

/// With more groups of pieces than this, their letters are not listed one by one.
const MOST_GROUPS: usize = 3;

/// The text of each group of pieces, or one for all when it is the same.
fn all_texts(texts: &[String], groups: &[Vec<usize>]) -> String {
    if texts.iter().all(|t| *t == texts[0]) {
        return texts[0].clone();
    }
    let mut shown: Vec<&str> = groups.iter().map(|g| texts[g[0]].as_str()).collect();
    if groups.len() > MOST_GROUPS {
        let mut known = std::collections::BTreeSet::new();
        shown.retain(|text| known.insert(*text));
    }
    shown.join(" / ")
}

/// The colors of a piece inside its sewing line, and of its allowance.
pub(crate) fn fills(style: &Style, color: Paint) -> (Paint, Paint) {
    let allowance = match style.pieces.allowance {
        Allowance::Paint(paint) => paint,
        Allowance::Tint => {
            let toward = style.page.color.0.unwrap_or([255; 3]);
            Paint(color.0.map(|c| mixed(c, toward, 0.55)))
        }
    };
    (color, allowance)
}

/// One pattern with everything that is printed on it, in one size or in several.
pub(crate) fn pattern(nest: &Nest, look: &Look, color: Paint, design: &str) -> Drawing {
    pattern_across(nest, look, color, design, &[])
}

/// The same for a pattern that is printed on several pages, with texts and letters clear of the
/// borders between them.
pub(crate) fn pattern_across(
    nest: &Nest,
    look: &Look,
    color: Paint,
    design: &str,
    borders: &[[Point; 2]],
) -> Drawing {
    if nest.sizes.len() > 1 {
        return nested(nest, look, color, design, borders);
    }
    let pattern = nest.base();
    let style = &look.style;
    // Keeps the outer half of the cut line's pen on the page.
    let pad = style.lines.cut.width / 2.0;
    let (width, height) = pattern.size_mm();
    let low = pattern.cut_line.iter().fold(pattern.cut_line[0], |low, p| {
        Point::new(low.x.min(p.x), low.y.min(p.y))
    });
    let pattern = moved(pattern, Vec2::new(pad, pad) - low.to_vec2());
    let mut sketch = Sketch {
        look,
        out: Drawing {
            width_mm: width + 2.0 * pad,
            height_mm: height + 2.0 * pad,
            ..Drawing::default()
        },
        room: Room::new(pattern.sewing_line.clone()),
    };
    for border in borders {
        sketch.room.block(border);
    }
    let (inside, allowance) = fills(style, color);
    sketch
        .out
        .area(pattern.cut_line.clone(), "allowance", allowance);
    sketch
        .out
        .area(pattern.sewing_line.clone(), "piece", inside);
    if style.show.sewing_line {
        sketch.sewing_line(&pattern);
    }
    let is_whole = pattern.fold.is_none();
    sketch
        .out
        .line(pattern.cut_line.clone(), is_whole, "cut", &style.lines.cut);
    if let Some(ends) = pattern.fold {
        sketch.fold(ends);
    }
    sketch.notches(&pattern);
    sketch.dots(&pattern);
    if style.show.marks {
        sketch.marks(&pattern);
    }
    sketch.labels(&pattern);
    sketch.notch_owners(&pattern);
    sketch.openings(&pattern);
    if style.show.marks && style.show.notes {
        sketch.mark_names(&pattern);
    }
    sketch.title(nest, design);
    if style.show.grain {
        sketch.grain();
    }
    sketch.edges(&pattern);
    sketch.out
}

pub(crate) fn moved(pattern: &CutPattern, by: Vec2) -> CutPattern {
    let mut out = pattern.clone();
    let lines = out.cut_line.iter_mut().chain(&mut out.sewing_line);
    let marks = out.marks.iter_mut().flat_map(|(_, mark)| mark);
    let straps = out
        .caught
        .iter_mut()
        .flat_map(|s| s.line.iter_mut().chain([&mut s.foot]));
    let hems = out.dart_hems.iter_mut().flatten();
    let pleats = out
        .pleats
        .iter_mut()
        .flat_map(|p| p.fold.iter_mut().chain(&mut p.onto));
    let marks = marks.chain(straps).chain(hems).chain(pleats);
    let darts = out.darts.iter_mut().flatten();
    let fold = out.fold.iter_mut().flatten();
    let notches = out
        .notches
        .iter_mut()
        .chain(out.own_notches.iter_mut().map(|(_, notch)| notch))
        .flat_map(|n| [&mut n.outer, &mut n.inner]);
    let labels = out.labels.iter_mut().map(|l| &mut l.at);
    let places = out.openings.iter_mut().chain(&mut out.edges);
    let labels = labels.chain(places.map(|p| &mut p.at));
    for p in lines
        .chain(marks)
        .chain(darts)
        .chain(fold)
        .chain(notches)
        .chain(labels)
        .chain(&mut out.dots)
    {
        *p += by;
    }
    out
}

#[cfg(test)]
mod tests {
    use seamwright_kernel::cut_patterns;
    use seamwright_lang::evaluate;

    use super::*;

    /// Two legs of two layers are cut from one pattern, and each leg has its own seam.
    #[test]
    fn the_layers_of_a_leg_share_a_letter() {
        let design = evaluate(
            "legs.star",
            r#"
load("@blocks/shapes.star", "rectangle")
f = material("f", construction = "woven", usable_width = 1 * m, origin = assumed_from("a test"))
shape = rectangle("leg", f, 6 * cm, 9 * cm)
for side in ["left", "right"]:
    a, b = [piece(side + layer, shape, mirrored = layer == "_in") for layer in ["_out", "_in"]]
    seam(side, [a.left, a.bottom, a.right], [b.left, b.bottom, b.right], allowance = 7 * mm)
"#,
        )
        .expect("it runs");
        let patterns = cut_patterns(&design);
        let [pattern] = &patterns[..] else {
            panic!("{} patterns", patterns.len());
        };
        assert_eq!(pattern.pieces.len(), 4);
        let groups = alike(pattern);
        assert_eq!(groups.len(), 2);
        let seams = pattern.labels.iter().filter(|l| l.kind == LabelKind::Seam);
        let texts: Vec<String> = seams.map(|l| all_texts(&l.texts, &groups)).collect();
        assert_eq!(texts, ["A / B"; 3]);
    }
}
