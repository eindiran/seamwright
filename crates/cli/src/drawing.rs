//! Lines and text in millimeters, which the SVG and PDF writers both draw from.

use kurbo::{Point, Vec2};
use seamwright_kernel::CutPattern;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pen {
    Cut,
    Sew,
    Mark,
    Thin,
}

impl Pen {
    pub fn width_mm(self) -> f64 {
        match self {
            Self::Cut => 0.6,
            Self::Sew | Self::Mark => 0.3,
            Self::Thin => 0.25,
        }
    }

    /// Lengths of dash and gap.
    pub fn dash_mm(self) -> Option<(f64, f64)> {
        match self {
            Self::Sew => Some((4.0, 2.0)),
            Self::Mark => Some((1.0, 1.5)),
            Self::Cut | Self::Thin => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchor {
    Start,
    Middle,
}

#[derive(Debug, Clone)]
pub(crate) enum Mark {
    Line {
        points: Vec<Point>,
        closed: bool,
        pen: Pen,
    },
    Text {
        /// On the baseline.
        at: Point,
        size_mm: f64,
        text: String,
        anchor: Anchor,
    },
}

/// Marks on a page with its origin at the lower left and y pointing up.
#[derive(Debug, Clone, Default)]
pub struct Drawing {
    pub width_mm: f64,
    pub height_mm: f64,
    pub(crate) marks: Vec<Mark>,
}

impl Drawing {
    pub(crate) fn line(&mut self, points: Vec<Point>, closed: bool, pen: Pen) {
        self.marks.push(Mark::Line {
            points,
            closed,
            pen,
        });
    }

    pub(crate) fn text(
        &mut self,
        at: Point,
        size_mm: f64,
        anchor: Anchor,
        text: impl Into<String>,
    ) {
        self.marks.push(Mark::Text {
            at,
            size_mm,
            text: text.into(),
            anchor,
        });
    }

    /// A text beside a line, on the side that `toward` points to.
    fn label(&mut self, on_line: Point, toward: Vec2, text: String) {
        const SIZE_MM: f64 = 4.0;
        let half_width = text_width(&text, SIZE_MM) / 2.0;
        let reach = toward.x.abs() * (half_width + 2.5) + toward.y.abs() * SIZE_MM;
        // From the middle of the letters down to their baseline.
        let at = on_line + toward * reach - Vec2::new(0.0, SIZE_MM * 0.35);
        self.text(at, SIZE_MM, Anchor::Middle, text);
    }

    fn place(&mut self, other: Self, by: Vec2) {
        self.marks
            .extend(other.marks.into_iter().map(|mark| match mark {
                Mark::Line {
                    points,
                    closed,
                    pen,
                } => {
                    let points = points.into_iter().map(|p| p + by).collect();
                    Mark::Line {
                        points,
                        closed,
                        pen,
                    }
                }
                Mark::Text {
                    at,
                    size_mm,
                    text,
                    anchor,
                } => Mark::Text {
                    at: at + by,
                    size_mm,
                    text,
                    anchor,
                },
            }));
    }
}

/// One pattern with everything that is printed on it.
pub(crate) fn pattern(pattern: &CutPattern) -> Drawing {
    /// Keeps the outer half of the cut line's pen on the page.
    const PAD_MM: f64 = 1.0;
    let xs = || pattern.cut_line.iter().map(|p| p.x);
    let ys = || pattern.cut_line.iter().map(|p| p.y);
    let low = Point::new(
        xs().fold(f64::INFINITY, f64::min),
        ys().fold(f64::INFINITY, f64::min),
    );
    let shift = Vec2::new(PAD_MM, PAD_MM) - low.to_vec2();
    let moved = |points: &[Point]| points.iter().map(|p| *p + shift).collect::<Vec<_>>();
    let (width, height) = pattern.size_mm();
    let mut out = Drawing {
        width_mm: width + 2.0 * PAD_MM,
        height_mm: height + 2.0 * PAD_MM,
        marks: Vec::new(),
    };
    let is_whole = pattern.fold.is_none();
    out.line(moved(&pattern.cut_line), is_whole, Pen::Cut);
    out.line(moved(&pattern.sewing_line), is_whole, Pen::Sew);
    if let Some(ends) = pattern.fold {
        fold_edge(&mut out, ends.map(|p| p + shift));
    }
    for notch in &pattern.notches {
        out.line(moved(&[notch.outer, notch.inner]), false, Pen::Cut);
    }
    for label in &pattern.labels {
        let same = label.texts.iter().all(|t| *t == label.texts[0]);
        let text = if same {
            label.texts[0].clone()
        } else {
            label.texts.join(" / ")
        };
        out.label(label.at + shift, label.inward, text);
    }
    for (name, mark) in &pattern.marks {
        let points = moved(mark);
        if let [place] = points[..] {
            for arm in [Vec2::new(3.0, 0.0), Vec2::new(0.0, 3.0)] {
                out.line(vec![place - arm, place + arm], false, Pen::Thin);
            }
            if !name.is_empty() {
                let beside = place + Vec2::new(4.0, -1.2);
                out.text(beside, 3.5, Anchor::Start, name.clone());
            }
        } else if let [first, second, ..] = points[..] {
            out.label(
                first.lerp(second, 0.25),
                right_of(second - first),
                name.clone(),
            );
            out.line(points, false, Pen::Mark);
        }
    }
    let (left, right) = pattern
        .sewing_line
        .iter()
        .map(|p| p.x + shift.x)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
    let lines = title(pattern);
    let longest = lines.iter().map(|l| text_width(l, 1.0)).fold(1.0, f64::max);
    let size = ((right - left) * 0.5 / longest).min(5.0);
    // A pattern too small for its own title carries it on the right, outside the cut line.
    let (x, size, anchor) = if size < MIN_TITLE_MM {
        let x = out.width_mm + 3.0;
        out.width_mm = x + longest * MIN_TITLE_MM;
        (x, MIN_TITLE_MM, Anchor::Start)
    } else {
        grain_arrow(&mut out, left + (right - left) * 0.2);
        (left + (right - left) * 0.57, size, Anchor::Middle)
    };
    let middle = Point::new(x, out.height_mm * 0.55);
    for (line, i) in lines.into_iter().zip(0_u8..) {
        out.text(
            middle - Vec2::new(0.0, 1.5 * size * f64::from(i)),
            size,
            anchor,
            line,
        );
    }
    out
}

/// The edge that lies on a fold of the fabric, with arrows that point to it. The piece is to its
/// left, seen from the first end.
fn fold_edge(out: &mut Drawing, [from, to]: [Point; 2]) {
    out.line(vec![from, to], false, Pen::Thin);
    let inward = -right_of(to - from);
    let along = (to - from) / (to - from).hypot().max(1e-9);
    for share in [0.15, 0.85] {
        let tip = from.lerp(to, share);
        let back = tip + inward * 12.0;
        out.line(vec![back, tip], false, Pen::Thin);
        let barbs = [1.0, -1.0].map(|side| tip + inward * 4.0 + along * (2.0 * side));
        out.line(vec![barbs[0], tip, barbs[1]], false, Pen::Thin);
    }
    let beside = from.lerp(to, 0.85) + inward * 4.0 - along * 6.0;
    out.label(beside, inward, "on the fold".into());
}

/// Titles smaller than this are hard to read on paper.
const MIN_TITLE_MM: f64 = 2.5;

fn right_of(direction: Vec2) -> Vec2 {
    let length = direction.hypot().max(1e-9);
    Vec2::new(direction.y, -direction.x) / length
}

/// Helvetica averages about half its size per letter.
fn text_width(text: &str, size_mm: f64) -> f64 {
    let letters = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    f64::from(letters) * size_mm * 0.52
}

fn grain_arrow(out: &mut Drawing, x: f64) {
    let (bottom, top) = (out.height_mm * 0.3, out.height_mm * 0.7);
    out.line(
        vec![Point::new(x, bottom), Point::new(x, top)],
        false,
        Pen::Thin,
    );
    for (tip, back) in [(top, -4.0), (bottom, 4.0)] {
        let barbs = [
            Point::new(x - 2.0, tip + back),
            Point::new(x, tip),
            Point::new(x + 2.0, tip + back),
        ];
        out.line(barbs.to_vec(), false, Pen::Thin);
    }
    let middle = Point::new(x + 2.5, f64::midpoint(bottom, top));
    out.text(middle, 3.0, Anchor::Start, "grain");
}

fn title(pattern: &CutPattern) -> Vec<String> {
    let count = pattern.pieces.len();
    let cut = match pattern.mirrored {
        // Unfolded, a piece is the same turned over.
        _ if pattern.fold.is_some() => format!("cut {count} on the fold from {}", pattern.material),
        0 => format!("cut {count} from {}", pattern.material),
        m if m == count => format!("cut {count} from {}, pattern turned over", pattern.material),
        m => format!(
            "cut {} as drawn and {m} turned over from {}",
            count - m,
            pattern.material
        ),
    };
    let mut lines = vec![pattern.panel.clone(), cut];
    if pattern.pieces != [pattern.panel.as_str()] {
        lines.push(pattern.pieces.join(" / "));
    }
    if pattern
        .labels
        .iter()
        .any(|l| l.texts.iter().any(|t| *t != l.texts[0]))
    {
        lines.push("letters are in the same order as the names".into());
    }
    if pattern.fold.is_some() && pattern.labels.iter().any(|l| l.texts[0].contains(", ")) {
        lines.push("where there are two letters, the second is for the other half".into());
    }
    lines
}

/// All patterns on one sheet, in rows.
#[must_use]
pub fn sheet(patterns: &[CutPattern]) -> Drawing {
    const GAP_MM: f64 = 15.0;
    const ROW_MM: f64 = 1000.0;
    let mut out = Drawing::default();
    let (mut x, mut y, mut row_height) = (GAP_MM, GAP_MM, 0.0_f64);
    for drawn in patterns.iter().map(pattern) {
        if x > GAP_MM && x + drawn.width_mm > ROW_MM {
            x = GAP_MM;
            y += row_height + GAP_MM;
            row_height = 0.0;
        }
        row_height = row_height.max(drawn.height_mm);
        let (width, at) = (drawn.width_mm, Vec2::new(x, y));
        out.place(drawn, at);
        x += width + GAP_MM;
        out.width_mm = out.width_mm.max(x);
        out.height_mm = y + row_height + GAP_MM;
    }
    out
}
