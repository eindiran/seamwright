//! All patterns together: a header, a key to the lines, and the pieces in rows.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Rect, Vec2};
use seamwright_kernel::CutPattern;

use crate::drawing::{Anchor, Drawing, LINE, Look, fills, pattern};
use crate::style::{Line, Paint, Role, Style};

/// The color of each material that the patterns use.
pub(crate) fn colors(patterns: &[CutPattern], style: &Style) -> BTreeMap<String, Paint> {
    let used: BTreeSet<&str> = patterns.iter().map(|p| p.material.as_str()).collect();
    let colors = style.material_colors(used.into_iter());
    colors
        .into_iter()
        .map(|(name, color)| (name.to_owned(), color))
        .collect()
}

/// Boxes in rows, from the top left, with the tallest first.
pub(crate) struct Rows {
    /// The top left corner of each box, with y pointing down. In the order of the boxes given.
    pub corners: Vec<Vec2>,
    pub size: Vec2,
}

pub(crate) fn rows(sizes: &[Vec2], width: f64, gap: f64) -> Rows {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|a, b| sizes[*b].y.total_cmp(&sizes[*a].y));
    let mut corners = vec![Vec2::ZERO; sizes.len()];
    let (mut at, mut row_height, mut widest) = (Vec2::ZERO, 0.0_f64, 0.0_f64);
    for i in order {
        if at.x > 0.0 && at.x + sizes[i].x > width {
            at = Vec2::new(0.0, at.y + row_height + gap);
            row_height = 0.0;
        }
        corners[i] = at;
        row_height = row_height.max(sizes[i].y);
        at.x += sizes[i].x;
        widest = widest.max(at.x);
        at.x += gap;
    }
    Rows {
        corners,
        size: Vec2::new(widest, at.y + row_height),
    }
}

/// One entry of the key: a sample, and what it is.
struct Entry {
    sample: Sample,
    text: String,
}

enum Sample {
    Line(&'static str, Line),
    Fabric(Paint, Paint),
}

fn entries(patterns: &[CutPattern], style: &Style) -> Vec<Entry> {
    let lines = &style.lines;
    let line = |class, line: &Line, text: &str| Entry {
        sample: Sample::Line(class, line.clone()),
        text: text.to_owned(),
    };
    let mut out = vec![line("cut", &lines.cut, "Cut")];
    if style.show.sewing_line {
        out.push(line("sew", &lines.sew, "Sew"));
    }
    if patterns.iter().any(|p| p.fold.is_some()) {
        out.push(line("fold", &lines.fold, "Fold of the fabric"));
    }
    if style.show.grain {
        out.push(line("grain", &lines.grain, "Grain"));
    }
    for (name, color) in colors(patterns, style) {
        let (inside, allowance) = fills(style, color);
        if color.0.is_some() {
            out.push(Entry {
                sample: Sample::Fabric(inside, allowance),
                text: name,
            });
        }
    }
    out
}

/// The key to the lines and colors, in rows that are at most this wide.
pub(crate) fn legend(patterns: &[CutPattern], look: &Look, width: f64) -> Drawing {
    let size = look.style.text.body.size;
    let (sample_width, row) = (3.6 * size, 2.0 * size);
    let entries = entries(patterns, &look.style);
    let mut places: Vec<Vec2> = Vec::new();
    let mut at = Vec2::ZERO;
    let mut widest = 0.0_f64;
    for entry in &entries {
        let needed = sample_width + 0.8 * size + look.width(Role::Body, &entry.text);
        if at.x > 0.0 && at.x + needed > width {
            at = Vec2::new(0.0, at.y + row);
        }
        places.push(at);
        widest = widest.max(at.x + needed);
        at.x += needed + 2.4 * size;
    }
    let mut out = Drawing {
        width_mm: widest,
        height_mm: at.y + row,
        ..Drawing::default()
    };
    for (entry, place) in entries.into_iter().zip(places) {
        let middle = Point::new(place.x, out.height_mm - place.y - row / 2.0);
        match entry.sample {
            Sample::Line(class, line) => {
                out.line(
                    vec![middle, middle + Vec2::new(sample_width, 0.0)],
                    false,
                    class,
                    &line,
                );
            }
            Sample::Fabric(inside, allowance) => {
                let border = 0.25 * size;
                let area = Rect::new(0.0, -0.6 * size, sample_width, 0.6 * size) + middle.to_vec2();
                out.area(corners(area), "allowance", allowance);
                out.area(corners(area.inset(-border)), "piece", inside);
                let outline = Line {
                    dash: Vec::new(),
                    ..look.style.lines.cut.clone()
                };
                out.line(corners(area), true, "legend", &outline);
            }
        }
        let baseline =
            middle + Vec2::new(sample_width + 0.8 * size, -look.capital(Role::Body) / 2.0);
        out.text(look, Role::Body, baseline, Anchor::Start, 0.0, &entry.text);
    }
    out
}

fn corners(area: Rect) -> Vec<Point> {
    vec![
        Point::new(area.x0, area.y0),
        Point::new(area.x1, area.y0),
        Point::new(area.x1, area.y1),
        Point::new(area.x0, area.y1),
    ]
}

/// All patterns at true size.
#[must_use]
pub fn sheet(design: &str, patterns: &[CutPattern], look: &Look) -> Drawing {
    /// Wider than high, like a screen.
    const ASPECT: f64 = 1.5;
    let style = &look.style;
    let gap = style.page.gap;
    let colors = colors(patterns, style);
    let drawn: Vec<Drawing> = patterns
        .iter()
        .map(|p| pattern(p, look, colors[&p.material], design))
        .collect();
    let sizes: Vec<Vec2> = drawn
        .iter()
        .map(|d| Vec2::new(d.width_mm, d.height_mm))
        .collect();
    let area: f64 = sizes.iter().map(|s| (s.x + gap) * (s.y + gap)).sum();
    let widest = sizes.iter().map(|s| s.x).fold(0.0, f64::max);
    let rows = rows(&sizes, widest.max((area * ASPECT).sqrt()), gap);

    let mut out = Drawing {
        background: style.page.color.0,
        ..Drawing::default()
    };
    let name = style.header.show.then(|| look.capital(Role::Header));
    let name_width = name.map_or(0.0, |_| look.width(Role::Header, design));
    let width = rows.size.x.max(name_width);
    let key = (style.header.show && style.header.legend).then(|| legend(patterns, look, width));
    let below = 0.6 * style.text.header.size;
    let header = name.map_or(0.0, |h| h + gap) + key.as_ref().map_or(0.0, |k| k.height_mm + below);
    out.width_mm = width.max(key.as_ref().map_or(0.0, |k| k.width_mm)) + 2.0 * gap;
    out.height_mm = header + rows.size.y + 2.0 * gap;

    let mut y = out.height_mm - gap;
    if let Some(capital) = name {
        y -= capital;
        out.text(
            look,
            Role::Header,
            Point::new(gap, y),
            Anchor::Start,
            0.0,
            design,
        );
    }
    if let Some(key) = key {
        y -= below + key.height_mm;
        out.place(key, 1.0, Vec2::new(gap, y));
    }
    let top = out.height_mm - gap - header;
    for (drawn, corner) in drawn.into_iter().zip(rows.corners) {
        let at = Vec2::new(gap + corner.x, top - corner.y - drawn.height_mm);
        out.place(drawn, 1.0, at);
    }
    out
}

/// All patterns as a picture whose longer side has `size_px` pixels. Texts, lines, and boxes are
/// larger than on paper, so that they can still be read.
#[must_use]
pub fn picture(design: &str, patterns: &[CutPattern], look: &Look, size_px: u16) -> Drawing {
    /// Smaller letters are hard to read on a screen.
    const LETTER_PX: f64 = 13.0;
    let plain = sheet(design, patterns, look);
    let mm_per_px = plain.width_mm.max(plain.height_mm) / f64::from(size_px);
    let smallest = look.style.text.note.size.min(look.style.text.body.size);
    let scale = (LETTER_PX * mm_per_px / smallest).clamp(1.0, 5.0);
    let look = Look {
        style: look.style.scaled(scale),
        fonts: look.fonts.clone(),
    };
    sheet(design, patterns, &look)
}

/// The height of some lines of text.
pub(crate) fn text_height(look: &Look, role: Role, lines: usize) -> f64 {
    let lines = f64::from(u32::try_from(lines).unwrap_or(u32::MAX));
    lines * look.style.text.of(role).size * LINE
}
