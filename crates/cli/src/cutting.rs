//! The pages of the PDF that show how the pieces lie on each fabric.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;
use std::fmt::Write;

use kurbo::{Point, Rect, Vec2};
use seamwright_kernel::{FabricLayout, Lain, fabric_layouts};

use crate::drawing::{Anchor, Drawing, LINE, Look};
use crate::ink::{Sides, WHITE};
use crate::range::Sized;
use crate::style::{Line, Paint, Rgb, Role, lightness};

const MARGIN_MM: f64 = 14.0;
const GAP_MM: f64 = 9.0;
/// What is no wider than this is a tape.
const TAPE_MM: f64 = 100.0;
/// Room for the arrow beside the fabric.
const ARROW_MM: f64 = 8.0;

/// The pages, for some designs together in one size each. No fabric is drawn whose width is not known.
/// `above` is a page with other text and what of its height is free, which comes first.
pub(crate) fn pages(
    designs: &[&Sized],
    look: &Look,
    colors: &BTreeMap<String, Sides>,
    size: Vec2,
    above: Option<(Drawing, f64)>,
) -> Vec<Drawing> {
    /// With this share of a page left, the layout goes on below the text.
    const SHARED: f64 = 0.55;
    let all: Vec<_> = designs
        .iter()
        .map(|s| (&s.design, &s.patterns[..]))
        .collect();
    let mut layouts = fabric_layouts(&all);
    // Lengths of a tape follow each other, and need no drawing.
    layouts.retain(|layout| layout.width_mm > TAPE_MM);
    if layouts.is_empty() {
        return above.map(|(page, _)| page).into_iter().collect();
    }
    let width = size.x - 2.0 * MARGIN_MM;
    let full = size.y - 2.0 * MARGIN_MM;
    let mut out = Vec::new();
    let (mut page, mut y) = match above {
        Some((page, y)) if y > SHARED * full => (page, y),
        Some((page, _)) => {
            out.push(page);
            (Drawing::default(), size.y - MARGIN_MM)
        }
        None => (Drawing::default(), size.y - MARGIN_MM),
    };
    y -= look.capital(Role::Title);
    let title = Point::new(MARGIN_MM, y);
    page.text(look, Role::Title, title, Anchor::Start, 0.0, "Lay out");
    y -= 3.0;
    let mut how = "The fabric lies in one layer with its right side up, and its grain along the arrow. Turn the pattern over for a piece in the pale color.".to_owned();
    let shown = designs.iter().filter_map(|s| s.size.as_ref());
    let mut shown: Vec<&str> = shown.map(|(name, _)| name.as_str()).collect();
    shown.dedup();
    if !shown.is_empty() {
        // A String takes all.
        let _ = write!(
            how,
            " The pieces are drawn in size {}.",
            shown.join(" and ")
        );
    }
    let line = look.style.text.body.size * LINE;
    for text in look.wrap(Role::Body, &how, width) {
        y -= line;
        page.text(
            look,
            Role::Body,
            Point::new(MARGIN_MM, y),
            Anchor::Start,
            0.0,
            &text,
        );
    }
    y -= GAP_MM;
    for (i, layout) in layouts.iter().enumerate() {
        let material = |s: &&Sized| s.design.materials.get(&layout.material).cloned();
        let one_way = designs.iter().find_map(material).is_some_and(|m| m.one_way);
        let names = |piece: &Lain| {
            let own = designs[piece.design];
            let pattern = &own.patterns[piece.pattern];
            let is_turned = |name: &&String| pattern.mirrored.contains(name);
            let mut names = pattern.pieces.iter();
            let alike = |n: &&String| is_turned(n) == piece.is_turned_over;
            let alike: Vec<&String> = names.by_ref().filter(alike).collect();
            let title = alike
                .get(piece.copy % alike.len().max(1))
                .map_or(&pattern.title, |name| *name);
            let has_it = |s: &&&Sized| s.design.pieces.contains_key(title);
            if designs.iter().filter(has_it).count() > 1 {
                format!("{title}, {}", own.design.name)
            } else {
                title.clone()
            }
        };
        let sides = colors.get(&layout.material).copied();
        let sides = sides.unwrap_or_else(|| Sides::new(Paint(None)));
        // The first one lies below the text when most of the page is left for it.
        let rest = y - MARGIN_MM;
        let is_first = i == 0 && rest > 0.35 * full;
        let high = if is_first || (out.is_empty() && rest > 0.7 * full) {
            rest
        } else {
            full
        };
        let drawn = fabric(look, layout, sides, one_way, &names, Vec2::new(width, high));
        if y - drawn.height_mm < MARGIN_MM {
            out.push(std::mem::take(&mut page));
            y = size.y - MARGIN_MM;
        }
        y -= drawn.height_mm;
        page.place(drawn, 1.0, Vec2::new(MARGIN_MM, y));
        y -= GAP_MM;
    }
    out.push(page);
    out
}

/// One fabric with its pieces, no larger than `most`.
fn fabric(
    look: &Look,
    layout: &FabricLayout,
    sides: Sides,
    is_one_way: bool,
    name: &dyn Fn(&Lain) -> String,
    most: Vec2,
) -> Drawing {
    let style = &look.style;
    let heading = 2.0 * look.capital(Role::Body);
    let cloth = layout.washed_mm;
    // A piece can be wider than its fabric, which is a finding of its own.
    let reach = layout.pieces.iter().flat_map(|p| &p.cut_line);
    let widest = reach.map(|p| p.x).fold(cloth.x, f64::max);
    let room = Vec2::new(most.x - ARROW_MM, most.y - heading);
    let scale = (room.x / widest).min(room.y / cloth.y);
    let mut out = Drawing {
        width_mm: most.x,
        height_mm: cloth.y * scale + heading,
        ..Drawing::default()
    };
    let text = format!(
        "{}: {:.0} cm of a width of {:.0} cm",
        layout.material,
        (layout.length_mm / 50.0).ceil() * 5.0,
        layout.width_mm / 10.0
    );
    let top = Point::new(0.0, out.height_mm - look.capital(Role::Body));
    out.text(look, Role::Body, top, Anchor::Start, 0.0, &text);

    let at = |p: Point| Point::new(ARROW_MM + p.x * scale, p.y * scale);
    let corners = [
        (0.0, 0.0),
        (cloth.x, 0.0),
        (cloth.x, cloth.y),
        (0.0, cloth.y),
    ];
    let corners = corners.map(|(x, y)| at(Point::new(x, y))).to_vec();
    let thin = Line {
        width: 0.18,
        dash: Vec::new(),
        ..style.lines.cut.clone()
    };
    out.line(
        corners,
        true,
        "fabric",
        &Line {
            color: style.lines.grain.color,
            ..thin.clone()
        },
    );
    for piece in &layout.pieces {
        let outline: Vec<Point> = piece.cut_line.iter().map(|p| at(*p)).collect();
        let color = if piece.is_turned_over {
            sides.wrong
        } else {
            sides.right
        };
        let name = name(piece);
        let is_told = piece.is_turned_over && sides.right != sides.wrong;
        let turned = is_told.then(|| format!("{name}, turned over"));
        let names = turned.into_iter().chain([name]);
        lay(look, outline, color, names, &thin, &mut out);
    }

    // Which way the grain runs, and the pile or print when there is one.
    let (low, high) = (0.0, (cloth.y * scale).min(26.0));
    let x = ARROW_MM * 0.4;
    let tip = 1.5;
    out.line(
        vec![Point::new(x, low), Point::new(x, high)],
        false,
        "grain",
        &style.lines.grain,
    );
    let mut head = |y: f64, way: f64| {
        let points = vec![
            Point::new(x - 0.45 * tip, y - way * tip),
            Point::new(x, y),
            Point::new(x + 0.45 * tip, y - way * tip),
        ];
        out.area(points, "grain", style.lines.grain.color);
    };
    head(high, 1.0);
    if !is_one_way {
        head(low, -1.0);
    }
    out
}

/// One piece, with the first of its names that fits along its longer side.
fn lay(
    look: &Look,
    outline: Vec<Point>,
    color: Rgb,
    mut names: impl Iterator<Item = String>,
    line: &Line,
    out: &mut Drawing,
) {
    let first = Rect::from_points(outline[0], outline[0]);
    let around = outline.iter().fold(first, |all, p| all.union_pt(*p));
    out.area(outline.clone(), "lain", Paint(Some(color)));
    out.line(outline, true, "cut", line);
    let (width, height) = (around.width(), around.height());
    let capital = look.capital(Role::Note);
    let needed = |name: &String| look.width(Role::Note, name) / 0.9;
    // Turned by a quarter, only the name itself is worth it.
    let fits = |name: &String| {
        let is_long = name.contains(", turned over");
        needed(name) <= if is_long { width } else { width.max(height) }
    };
    let Some(name) = names.find(fits) else {
        return;
    };
    let needed = needed(&name);
    if width.min(height) < 2.5 * capital {
        return;
    }
    let angle = if needed <= width { 0.0 } else { FRAC_PI_2 };
    let down = Vec2::from_angle(angle - FRAC_PI_2) * (capital / 2.0);
    let mut ink = Look {
        style: look.style.clone(),
        fonts: look.fonts.clone(),
    };
    if lightness(color) < 0.5 {
        ink.style.text.note.color = Paint(Some(WHITE));
    }
    let place = around.center() + down;
    out.text(&ink, Role::Note, place, Anchor::Middle, angle, &name);
}
