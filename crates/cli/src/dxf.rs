//! Patterns as DXF in the old release 12, which nearly every program reads: a file for each part, as a
//! cutting service takes them, or one file with layers, as garment CAD programs exchange them.
//!
//! The layers have the numbers that ASTM D6673 gives them, after a published overview of it. The files were
//! not checked against the standard.

use std::collections::BTreeMap;
use std::fmt::{Display, Write as _};

use kurbo::{Point, Vec2};
use seamwright_kernel::{CutPart, CutPattern, whole_patterns};

use crate::range::{SizeRange, Sized};
use crate::room::Room;

/// The layers of the file for garment CAD. The outline and the texts that programs read are on one.
mod layer {
    pub const CUT: &str = "1";
    pub const TURN_POINTS: &str = "2";
    pub const CURVE_POINTS: &str = "3";
    pub const NOTCHES: &str = "4";
    pub const GRADE: &str = "5";
    pub const GRAIN: &str = "7";
    /// Drawn on the fabric, and not cut.
    pub const INSIDE: &str = "8";
    pub const SEW: &str = "14";
    pub const NOTES: &str = "15";
    pub const ALL: [&str; 9] = [
        CUT,
        TURN_POINTS,
        CURVE_POINTS,
        NOTCHES,
        GRADE,
        GRAIN,
        INSIDE,
        SEW,
        NOTES,
    ];
}

/// The height of letters.
const TEXT_MM: f64 = 5.0;

/// The outline of a part as the only thing in its file, because everything in it is cut.
pub(crate) fn part(part: &CutPart) -> String {
    let mut out = Dxf::new(&["CUT"]);
    out.section("ENTITIES");
    out.polyline("CUT", &part.outline, true);
    out.end()
}

/// All pieces in all sizes, each in a block, beside each other.
pub(crate) fn garment(range: &SizeRange, program: &str) -> String {
    /// Between two pieces.
    const APART_MM: f64 = 50.0;
    let of_sizes: Vec<(&Sized, Vec<CutPattern>)> = range
        .sizes
        .iter()
        .map(|s| (s, whole_patterns(&s.design)))
        .collect();
    let base = range.base();
    // The sizes of a piece lie on each other, as they are drawn.
    let mut spans: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for pattern in of_sizes.iter().flat_map(|(_, patterns)| patterns) {
        let xs = || pattern.cut_line.iter().map(|p| p.x);
        let (low, high) = (
            xs().fold(f64::INFINITY, f64::min),
            xs().fold(f64::NEG_INFINITY, f64::max),
        );
        let span = spans.entry(&pattern.title).or_insert((low, high));
        *span = (span.0.min(low), span.1.max(high));
    }
    let mut x = 0.0;
    let mut places: BTreeMap<&str, f64> = BTreeMap::new();
    for (title, (low, high)) in spans {
        places.insert(title, x - low);
        x += high - low + APART_MM;
    }
    // All sizes of a piece are compared at one line, which is the grain line of the sample size.
    let sample = whole_patterns(&base.design);
    let references: BTreeMap<&str, (Point, Point)> = sample
        .iter()
        .map(|p| (p.title.as_str(), grain_line(p)))
        .collect();
    let mut out = Dxf::new(&layer::ALL);
    let mut inserts = Vec::new();
    out.section("BLOCKS");
    for (sized, patterns) in &of_sizes {
        let size = sized.size.as_ref().map(|(name, _)| name.as_str());
        let is_sample = size == base.size.as_ref().map(|(name, _)| name.as_str());
        for pattern in patterns {
            let name = block_name(&pattern.title, inserts.len());
            out.pair(0, "BLOCK");
            out.pair(8, layer::CUT);
            out.pair(2, &name);
            out.pair(70, 0);
            out.point(Point::ZERO);
            out.pair(3, &name);
            piece(&mut out, pattern, size, is_sample);
            if size.is_some()
                && let Some((from, to)) = references.get(pattern.title.as_str())
            {
                out.line(layer::GRADE, *from, *to);
            }
            out.pair(0, "ENDBLK");
            out.pair(8, layer::CUT);
            inserts.push((name, places[pattern.title.as_str()]));
        }
    }
    out.pair(0, "ENDSEC");
    out.section("ENTITIES");
    for (name, x) in inserts {
        out.pair(0, "INSERT");
        out.pair(8, layer::CUT);
        out.pair(2, name);
        out.point(Point::new(x, 0.0));
    }
    let mut style = vec![
        format!("Style Name: {}", base.design.name),
        format!("Author: {program}"),
    ];
    if let Some((name, _)) = &base.size {
        style.push(format!("Sample Size: {name}"));
    }
    style.push("Units: METRIC".into());
    out.texts(layer::CUT, Point::new(0.0, -50.0), &style);
    out.end()
}

fn piece(out: &mut Dxf, pattern: &CutPattern, size: Option<&str>, is_sample: bool) {
    /// The arms of the cross at a mark.
    const ARM_MM: f64 = 4.0;
    out.polyline(layer::CUT, &pattern.cut_line, true);
    out.polyline(layer::SEW, &pattern.sewing_line, true);
    for notch in &pattern.notches {
        let into = notch.inner - notch.outer;
        // The same as a line, for programs that do not know the point.
        out.line(layer::INSIDE, notch.outer, notch.inner);
        if is_sample {
            out.notch(notch.outer, into);
        }
    }
    if is_sample {
        for (point, is_corner) in corners(&pattern.cut_line) {
            let on = if is_corner {
                layer::TURN_POINTS
            } else {
                layer::CURVE_POINTS
            };
            out.pair(0, "POINT");
            out.pair(8, on);
            out.point(point);
        }
    }
    let grain = grain_line(pattern);
    out.line(layer::GRAIN, grain.0, grain.1);
    for dart in &pattern.darts {
        out.polyline(layer::INSIDE, dart, false);
    }
    for pleat in &pattern.pleats {
        out.line(layer::INSIDE, pleat.fold[0], pleat.fold[1]);
        out.line(layer::INSIDE, pleat.onto[0], pleat.onto[1]);
    }
    for strap in &pattern.caught {
        out.polyline(layer::INSIDE, &strap.line, false);
        out.text(layer::NOTES, strap.foot, &strap.name);
    }
    for (name, mark) in &pattern.marks {
        if let [place] = mark[..] {
            // A cross that is drawn. A drill hole would show.
            for arm in [Vec2::new(ARM_MM, 0.0), Vec2::new(0.0, ARM_MM)] {
                out.line(layer::INSIDE, place - arm, place + arm);
            }
        } else {
            out.polyline(layer::INSIDE, mark, false);
        }
        if let Some(first) = mark.first() {
            out.text(layer::NOTES, *first + Vec2::new(TEXT_MM, TEXT_MM), name);
        }
    }
    let turned = pattern.mirrored.len();
    let mut texts = vec![
        format!("Piece Name: {}", pattern.title),
        format!("Size: {}", size.unwrap_or("ONE")),
    ];
    texts.extend(size.map(|name| format!("Size Name: {name}")));
    texts.push(format!(
        "Quantity: {},{}",
        (pattern.pieces.len() - turned) * pattern.make,
        turned * pattern.make
    ));
    texts.push("Fold: N".into());
    texts.push(format!("Material: {}", pattern.material));
    let middle = Room::new(pattern.sewing_line.clone()).bounds().center();
    out.texts(layer::CUT, middle, &texts);
}

fn grain_line(pattern: &CutPattern) -> (Point, Point) {
    let room = Room::new(pattern.sewing_line.clone());
    let middle = room.bounds().center();
    let in_the_middle = (middle, middle + Vec2::new(0.0, 4.0 * TEXT_MM));
    room.upright(2.0 * TEXT_MM).unwrap_or(in_the_middle)
}

/// The points of a closed line, and whether it turns there. The others are on a curve.
fn corners(line: &[Point]) -> impl Iterator<Item = (Point, bool)> {
    /// A curve is made of short sides that turn by less than this.
    const TURN_DEG: f64 = 15.0;
    let count = line.len();
    (0..count).map(move |i| {
        let (before, here, after) = (
            line[(i + count - 1) % count],
            line[i],
            line[(i + 1) % count],
        );
        let (a, b) = (here - before, after - here);
        let turn = a.cross(b).atan2(a.dot(b)).to_degrees();
        (here, turn.abs() > TURN_DEG)
    })
}

/// A name that release 12 allows: few letters, and none but these.
fn block_name(title: &str, number: usize) -> String {
    let known = title
        .to_ascii_uppercase()
        .replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let short: String = known.chars().take(24).collect();
    format!("{short}_{}", number + 1)
}

/// Pairs of a group code and a value, each on a line of its own.
struct Dxf {
    out: String,
}

impl Dxf {
    fn new(layers: &[&str]) -> Self {
        let mut dxf = Self { out: String::new() };
        dxf.section("HEADER");
        for (name, code, value) in [
            ("$ACADVER", 1, "AC1009"),
            // Millimeters.
            ("$INSUNITS", 70, "4"),
            ("$MEASUREMENT", 70, "1"),
        ] {
            dxf.pair(9, name);
            dxf.pair(code, value);
        }
        dxf.pair(0, "ENDSEC");
        dxf.section("TABLES");
        dxf.pair(0, "TABLE");
        dxf.pair(2, "LTYPE");
        dxf.pair(70, 1);
        for (code, value) in [
            (0, "LTYPE"),
            (2, "CONTINUOUS"),
            (70, "0"),
            (3, "Solid line"),
            (72, "65"),
            (73, "0"),
            (40, "0.0"),
        ] {
            dxf.pair(code, value);
        }
        dxf.pair(0, "ENDTAB");
        dxf.pair(0, "TABLE");
        dxf.pair(2, "LAYER");
        dxf.pair(70, layers.len());
        for (i, name) in layers.iter().enumerate() {
            dxf.pair(0, "LAYER");
            dxf.pair(2, name);
            dxf.pair(70, 0);
            dxf.pair(62, i % 7 + 1);
            dxf.pair(6, "CONTINUOUS");
        }
        dxf.pair(0, "ENDTAB");
        dxf.pair(0, "ENDSEC");
        dxf
    }

    /// Old programs on Windows expect both characters at the end of a line.
    fn pair(&mut self, code: u16, value: impl Display) {
        let _ = write!(self.out, "{code:>3}\r\n{value}\r\n"); // A String takes everything.
    }

    fn section(&mut self, name: &str) {
        self.pair(0, "SECTION");
        self.pair(2, name);
    }

    fn end(mut self) -> String {
        self.pair(0, "ENDSEC");
        self.pair(0, "EOF");
        self.out
    }

    fn point(&mut self, p: Point) {
        // No minus in front of a zero.
        let rounded = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
        self.pair(10, format_args!("{:.3}", rounded(p.x)));
        self.pair(20, format_args!("{:.3}", rounded(p.y)));
        self.pair(30, "0.0");
    }

    fn line(&mut self, on: &str, from: Point, to: Point) {
        self.pair(0, "LINE");
        self.pair(8, on);
        self.point(from);
        self.pair(11, format_args!("{:.3}", to.x));
        self.pair(21, format_args!("{:.3}", to.y));
        self.pair(31, "0.0");
    }

    fn polyline(&mut self, on: &str, points: &[Point], is_closed: bool) {
        self.pair(0, "POLYLINE");
        self.pair(8, on);
        self.pair(66, 1);
        self.point(Point::ZERO);
        self.pair(70, u8::from(is_closed));
        for (i, p) in points.iter().enumerate() {
            // A point that comes twice stops some cutters.
            if i > 0 && p.distance(points[i - 1]) < 0.002 {
                continue;
            }
            self.pair(0, "VERTEX");
            self.pair(8, on);
            self.point(*p);
        }
        self.pair(0, "SEQEND");
        self.pair(8, on);
    }

    /// A point on the cut line, with the depth, the width, and the direction of the cut.
    fn notch(&mut self, at: Point, into: Vec2) {
        self.pair(0, "POINT");
        self.pair(8, layer::NOTCHES);
        self.pair(10, format_args!("{:.3}", at.x));
        self.pair(20, format_args!("{:.3}", at.y));
        self.pair(30, format_args!("{:.3}", into.hypot()));
        self.pair(39, "0.0");
        let angle = into.atan2().to_degrees().rem_euclid(360.0);
        self.pair(50, format_args!("{angle:.2}"));
    }

    fn text(&mut self, on: &str, at: Point, text: &str) {
        self.pair(0, "TEXT");
        self.pair(8, on);
        self.point(at);
        self.pair(40, format_args!("{TEXT_MM:.1}"));
        let plain = text.replace(|c: char| !(' '..='~').contains(&c), "_");
        self.pair(1, plain);
    }

    fn texts(&mut self, on: &str, at: Point, texts: &[String]) {
        for (text, down) in texts.iter().zip(std::iter::successors(Some(0.0), |y| {
            Some(y + 1.6 * TEXT_MM)
        })) {
            self.text(on, at - Vec2::new(0.0, down), text);
        }
    }
}
