//! A pattern in several sizes on top of each other, each with a line of its own.

use kurbo::{Point, Vec2};
use seamwright_kernel::{CutPattern, signed_area};

use crate::drawing::{Drawing, Look, Sketch, fills, moved};
use crate::range::Nest;
use crate::room::Room;
use crate::style::{Paint, Role};

/// How far a place is from the nearest of some closed lines.
fn distance(place: Point, lines: &[&Vec<Point>]) -> f64 {
    let sides = lines
        .iter()
        .flat_map(|l| l.iter().zip(l.iter().cycle().skip(1)));
    let to = |(a, b): (&Point, &Point)| {
        let along = *b - *a;
        let share = (place - *a).dot(along) / along.hypot2().max(1e-12);
        place.distance(a.lerp(*b, share.clamp(0.0, 1.0)))
    };
    sides.map(to).fold(f64::INFINITY, f64::min)
}

/// Draws the sizes where their panels have the same origin. The words and letters are placed for
/// the smallest one, so that they lie inside every size.
pub(crate) fn nested(
    nest: &Nest,
    look: &Look,
    color: Paint,
    design: &str,
    borders: &[[Point; 2]],
) -> Drawing {
    let pad = look.style.lines.cut.width / 2.0;
    let points = || nest.sizes.iter().flat_map(|(_, p)| &p.cut_line);
    let corner = |pick: fn(f64, f64) -> f64, start: f64| {
        points().fold(Point::new(start, start), |c, p| {
            Point::new(pick(c.x, p.x), pick(c.y, p.y))
        })
    };
    let low = corner(f64::min, f64::INFINITY);
    let high = corner(f64::max, f64::NEG_INFINITY);
    let by = Vec2::new(pad, pad) - low.to_vec2();
    let shapes: Vec<(&str, usize, CutPattern)> = nest
        .sizes
        .iter()
        .filter_map(|(size, p)| {
            size.as_ref()
                .map(|(name, i)| (name.as_str(), *i, moved(p, by)))
        })
        .collect();
    let area = |p: &CutPattern| signed_area(&p.sewing_line).abs();
    let smallest = shapes
        .iter()
        .map(|s| &s.2)
        .min_by(|a, b| area(a).total_cmp(&area(b)));
    let smallest = smallest.expect("a nest has sizes");

    let looks: Vec<Look> = shapes
        .iter()
        .map(|(_, place, _)| Look {
            style: look.style.for_size(*place),
            fonts: look.fonts.clone(),
        })
        .collect();
    let mut sketch = Sketch {
        look,
        out: Drawing {
            width_mm: high.x - low.x + 2.0 * pad,
            height_mm: high.y - low.y + 2.0 * pad,
            ..Drawing::default()
        },
        room: Room::new(smallest.sewing_line.clone()),
    };
    for border in borders {
        sketch.room.block(border);
    }
    let (inside, _) = fills(&look.style, color);
    for (_, _, shape) in &shapes {
        sketch.out.area(shape.cut_line.clone(), "piece", inside);
    }
    // The smallest size comes last, so that an edge that all have in common is in its plain line.
    for ((_, _, shape), own) in shapes.iter().zip(&looks).rev() {
        let is_whole = shape.fold.is_none();
        let lines = &own.style.lines;
        sketch
            .out
            .line(shape.cut_line.clone(), is_whole, "cut", &lines.cut);
        sketch.room.block(&shape.cut_line);
        for dart in &shape.darts {
            sketch.out.line(dart.to_vec(), false, "dart", &lines.dart);
        }
        if let Some(ends) = shape.fold {
            sketch.out.line(ends.to_vec(), false, "fold", &lines.fold);
        }
        sketch.look = own;
        sketch.notches(shape);
        sketch.dots(shape);
        if own.style.show.marks {
            sketch.marks(shape);
        }
        sketch.look = look;
    }
    if let Some(ends) = smallest.fold {
        sketch.fold(ends);
    }
    if look.style.show.sizes {
        notch_names(&mut sketch, &shapes, &looks);
        tags(&mut sketch, &shapes, &looks);
    }
    sketch.labels(smallest);
    sketch.notch_owners(smallest);
    sketch.openings(smallest);
    // The gap of each other size, where there is room beside its own line.
    for ((_, _, shape), own) in shapes.iter().zip(&looks).skip(1) {
        sketch.look = own;
        sketch.more_openings(shape, smallest);
    }
    sketch.look = look;
    if look.style.show.marks && look.style.show.notes {
        sketch.mark_names(smallest);
    }
    sketch.title(nest, design);
    if look.style.show.grain {
        sketch.grain();
    }
    sketch.edges(smallest);
    sketch.out
}

/// The names of the sizes at notches on a line that several sizes have in common. Elsewhere the
/// line tells whose notch it is.
fn notch_names(sketch: &mut Sketch, shapes: &[(&str, usize, CutPattern)], looks: &[Look]) {
    const NEAR_MM: f64 = 1.0;
    for (i, ((name, _, shape), own)) in shapes.iter().zip(looks).enumerate() {
        let others: Vec<&CutPattern> = shapes
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, s)| &s.2)
            .collect();
        for notch in &shape.notches {
            let has_same = |other: &&CutPattern| {
                other
                    .notches
                    .iter()
                    .any(|n| n.outer.distance(notch.outer) < NEAR_MM)
            };
            let is_shared = others
                .iter()
                .any(|o| distance(notch.outer, &[&o.cut_line]) < NEAR_MM);
            // A notch in the same place on every size is everybody's.
            if !is_shared || others.iter().all(has_same) {
                continue;
            }
            let inward = notch.inner - notch.outer;
            let inward = inward / inward.hypot().max(1e-9);
            let height = sketch.look.capital(Role::Note);
            let first = notch.outer + inward * sketch.look.style.notches.size;
            let mut places = (0..5_u8).map(|k| first + inward * (1.8 * height * f64::from(k)));
            // Another size's notch may be close by, so the name can stand further in.
            let _ = places.any(|p| sketch.name_ahead(p, inward, name, own));
        }
    }
}

/// The name of each size on its line, where the line is clear of the others.
fn tags(sketch: &mut Sketch, shapes: &[(&str, usize, CutPattern)], looks: &[Look]) {
    /// From one name to the next on the same line, so that most pages show one.
    const APART_MM: f64 = 150.0;
    const STEP_MM: f64 = 4.0;
    let look = sketch.look;
    let capital = look.capital(Role::Note);
    for (i, ((name, _, shape), own)) in shapes.iter().zip(looks).enumerate() {
        let others: Vec<&Vec<Point>> = shapes
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, s)| &s.2.cut_line)
            .collect();
        let line = &shape.cut_line;
        let mut places: Vec<(f64, Point, Vec2)> = Vec::new();
        let count = if shape.fold.is_some() {
            line.len() - 1
        } else {
            line.len()
        };
        for k in 0..count {
            let (a, b) = (line[k], line[(k + 1) % line.len()]);
            let length = a.distance(b);
            let along = (b - a) / length.max(1e-9);
            let mut at = STEP_MM / 2.0;
            while at < length {
                let place = a + along * at;
                // Clear by the height of the name is enough. From there on, any place is as good.
                let clear = distance(place, &others).min(1.6 * capital);
                places.push((clear, place, along.turn_90()));
                at += STEP_MM;
            }
        }
        places.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut taken: Vec<Point> = Vec::new();
        for (clear, place, inward) in places {
            // On top of another size's line, a name would not say which one it means.
            if clear < 0.8 * capital && !taken.is_empty() {
                break;
            }
            if taken.iter().any(|t| t.distance(place) < APART_MM) {
                continue;
            }
            if sketch.tag(place, inward, name, own) {
                taken.push(place);
            }
        }
    }
}
