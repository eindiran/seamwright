//! Layers that are laid on each other, such as batting on a cover: which side of each is up, where the
//! loose ones lie, and whether they belong there.
//!
//! Pieces that a later seam holds lie as that seam says. What no seam holds, such as batting that is
//! cut to the finished size, is loose, and goes against the wrong side of the piece beside it.

use std::collections::BTreeSet;

use kurbo::{Point, Rect, Vec2};
use seamwright_model::{
    Code, Construction, Design, Diagnostic, Face, Finish, Layer, Operation, Seam, SeamKind,
};

use crate::check::reach_outside;
use crate::order::Work;
use crate::outline::{sewing_line, signed_area};
use crate::toy::is_felt;

/// A layer of a stack.
#[derive(Debug, Clone, PartialEq)]
pub struct StackLayer<'a> {
    pub piece: &'a str,
    /// `None` for a loose layer, which has no right side that matters.
    pub side: Option<Face>,
    /// For a loose layer: the piece that it lies on, and where the point (0, 0) of its panel lies on
    /// the panel of that piece, both as they are drawn.
    pub on: Option<(&'a str, Vec2)>,
}

/// Whether a piece is batting that seams hold: it is the same from both sides, and all of its edges are
/// in seams that join two other layers or more. Felt that stands out of a seam is not, such as spikes.
#[must_use]
pub fn is_batting(design: &Design, piece: &str) -> bool {
    if !is_filling(design, piece) {
        return false;
    }
    let layers = design.seams.values().flat_map(|s| padding_of(design, s));
    let own = layers.flat_map(|l| &l.runs).filter(|r| r.piece == piece);
    let held: BTreeSet<&str> = own.map(|r| r.edge.as_str()).collect();
    let panel = design.panel_of(piece);
    panel.is_some_and(|p| p.outline.iter().all(|edge| held.contains(edge.as_str())))
}

/// The layers of a seam that only pad the others. Felt pads two layers of cloth, and is the cloth
/// where batting pads it.
fn padding_of<'a>(design: &Design, seam: &'a Seam) -> Vec<&'a Layer> {
    let pads = |without_felt: bool| -> Option<Vec<&Layer>> {
        let is_pad = |l: &&Layer| {
            l.runs.iter().all(|r| {
                let material = design.panel_of(&r.piece).map(|p| &p.material);
                let is_felt = material.is_some_and(|m| is_felt(m));
                is_filling(design, &r.piece) && !(without_felt && is_felt)
            })
        };
        let pads: Vec<&Layer> = seam.layers.iter().filter(is_pad).collect();
        (pads.len() + 2 <= seam.layers.len()).then_some(pads)
    };
    pads(false).or_else(|| pads(true)).unwrap_or_default()
}

/// The layers of a seam that have a right side, with their places in it. All of them when batting
/// leaves less than two.
#[must_use]
pub fn fabric_layers<'a>(design: &Design, seam: &'a Seam) -> Vec<(usize, &'a Layer)> {
    let all = || seam.layers.iter().enumerate();
    let is_fabric = |(_, l): &(usize, &Layer)| !l.runs.iter().all(|r| is_batting(design, &r.piece));
    let fabrics: Vec<_> = all().filter(is_fabric).collect();
    if fabrics.len() < 2 {
        all().collect()
    } else {
        fabrics
    }
}

/// A seam whose layers all lie the same way up. Where it opens, a wrong side comes beside a right one.
pub(crate) fn all_one_way(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    let is_flat = matches!(
        seam.kind,
        SeamKind::Plain | SeamKind::French | SeamKind::FlatFelled
    );
    if !is_flat || seam.zip.is_some() {
        return None;
    }
    let fabrics = fabric_layers(design, seam);
    let (_, first) = fabrics.first()?;
    if !fabrics.iter().all(|(_, l)| l.face == first.face) {
        return None;
    }
    let pieces: Vec<String> = fabrics
        .iter()
        .map(|(_, l)| format!("\"{}\"", l.runs[0].piece))
        .collect();
    let side = if first.face == Face::Up { "up" } else { "down" };
    let message = format!(
        "all layers of seam \"{name}\" lie with their right side {side}: {}. When it is opened, one of them shows its wrong side",
        pieces.join(" and ")
    );
    Some(Diagnostic::warning(Code::Stacking, message).with_help(
        "leave face = out for right sides together. For one layer on top of the other, kind = \"lapped\"",
    ))
}

/// Batting that a seam holds between two right sides, which ends up outside.
pub(crate) fn check_seam(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    let fabrics = fabric_layers(design, seam);
    let pair = fabrics
        .windows(2)
        .find(|w| w[0].1.face == Face::Up && w[1].1.face == Face::Down && w[0].0 + 1 < w[1].0)?;
    if seam.is_edge_bound() || seam.kind.is_within_piece() {
        return None;
    }
    let piece = |layer: &Layer| layer.runs[0].piece.clone();
    let between = piece(&seam.layers[pair[0].0 + 1]);
    let (below, above) = (piece(pair[0].1), piece(pair[1].1));
    let message = format!(
        "\"{between}\" lies between the right sides of \"{below}\" and \"{above}\" in seam \"{name}\", so it is outside once the work is turned"
    );
    Some(
        Diagnostic::warning(Code::Stacking, message).with_help(format!(
            "batting goes against a wrong side: list it before {below}, or after {above}"
        )),
    )
}

/// How the pieces of a `stack()` or `fuse()` step lie, from the bottom. Empty for other steps.
#[must_use]
pub fn stack_layers(design: &Design, step: usize) -> Vec<StackLayer<'_>> {
    let sewn = design.steps[..step.min(design.steps.len())].iter();
    let sewn = sewn.filter_map(|s| match &s.operation {
        Operation::Sew { seam } => Some(seam.as_str()),
        _ => None,
    });
    match design.steps.get(step).map(|s| &s.operation) {
        Some(Operation::Stack { pieces, .. }) => {
            let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
            layers(design, &pieces, &sewn.collect())
        }
        Some(Operation::Fuse { piece, onto }) => vec![
            StackLayer {
                piece: onto,
                side: Some(Face::Down),
                on: None,
            },
            StackLayer {
                piece,
                side: None,
                on: Some((onto, place(design, piece, onto))),
            },
        ],
        _ => Vec::new(),
    }
}

fn layers<'a>(design: &Design, pieces: &[&'a str], sewn: &BTreeSet<&str>) -> Vec<StackLayer<'a>> {
    let is_loose = loose(design, pieces);
    let held: Vec<usize> = (0..pieces.len()).filter(|i| !is_loose[*i]).collect();
    let sides = sides(design, pieces, &held, sewn);
    let nearest = |i: usize| {
        let below = held.iter().rev().find(|h| **h < i);
        below.or_else(|| held.first()).copied()
    };
    let layer = |i: usize| StackLayer {
        piece: pieces[i],
        side: held.iter().position(|h| *h == i).map(|at| sides[at]),
        on: (is_loose[i]).then(|| nearest(i)).flatten().map(|h| {
            // Batting lies against the wrong side, which is above it where the next piece is right
            // side up.
            let above = held.iter().find(|h| **h > i).copied();
            let is_up = |h: usize| held.iter().position(|o| *o == h).map(|at| sides[at]);
            let host = above.filter(|h| is_up(*h) == Some(Face::Up)).unwrap_or(h);
            (pieces[host], place(design, pieces[i], pieces[host]))
        }),
    };
    let mut layers: Vec<StackLayer> = (0..pieces.len()).map(layer).collect();
    lay_beside(design, &mut layers);
    layers
}

/// Loose layers that are together as wide or as high as the piece below them lie beside each other, in
/// the order in which they are listed: from the left, or from the bottom.
fn lay_beside(design: &Design, layers: &mut [StackLayer]) {
    const SLACK_MM: f64 = 12.0;
    let hosts: BTreeSet<&str> = layers.iter().filter_map(|l| Some(l.on?.0)).collect();
    let is_near = |a: f64, b: f64| (a - b).abs() < SLACK_MM;
    for host in hosts {
        let Some(below) = bounds(design, host) else {
            continue;
        };
        let mut on: Vec<&mut StackLayer> = layers
            .iter_mut()
            .filter(|l| l.on.is_some_and(|(h, _)| h == host))
            .collect();
        let sizes: Vec<Rect> = on.iter().filter_map(|l| bounds(design, l.piece)).collect();
        if on.len() < 2 || sizes.len() < on.len() {
            continue;
        }
        let (wide, high) = (Rect::width, Rect::height);
        let fills = |along: fn(&Rect) -> f64, across: fn(&Rect) -> f64| {
            is_near(sizes.iter().map(along).sum(), along(&below))
                && sizes.iter().all(|s| is_near(across(s), across(&below)))
        };
        let is_across = fills(wide, high);
        if !is_across && !fills(high, wide) {
            continue;
        }
        let mut corner = below.origin();
        for (layer, size) in on.iter_mut().zip(&sizes) {
            layer.on = Some((host, corner - size.origin()));
            if is_across {
                corner.x += size.width();
            } else {
                corner.y += size.height();
            }
        }
    }
}

/// Which pieces of a stack nothing else holds. When that is so for all of them, only batting and the
/// like is loose. A piece with a hem is no filling, such as a pocket.
fn loose(design: &Design, pieces: &[&str]) -> Vec<bool> {
    let is_held = |piece: &str| {
        let runs = design.seams.values().flat_map(|s| &s.layers);
        let mut runs = runs.flat_map(|l| &l.runs);
        let is_stitched =
            |o: &Operation| matches!(o, Operation::SewOn { piece: p, .. } if p == piece);
        let is_worked = |f: &Finish| !matches!(f, Finish::Raw { .. });
        runs.any(|r| r.piece == piece)
            || design.steps.iter().any(|s| is_stitched(&s.operation))
            || design.pieces[piece].finishes.values().any(is_worked)
    };
    let out: Vec<bool> = pieces.iter().map(|p| !is_held(p)).collect();
    if out.contains(&false) {
        return out;
    }
    pieces.iter().map(|p| is_filling(design, p)).collect()
}

fn is_filling(design: &Design, piece: &str) -> bool {
    let material = design.panel_of(piece).map(|p| &p.material);
    let material = material.and_then(|m| design.materials.get(m));
    material.is_some_and(|m| m.construction == Construction::Nonwoven)
}

/// The sides of the pieces that are not loose, in the order of `held`.
fn sides(design: &Design, pieces: &[&str], held: &[usize], sewn: &BTreeSet<&str>) -> Vec<Face> {
    let other = |face: Face| match face {
        Face::Up => Face::Down,
        Face::Down => Face::Up,
    };
    // The seam that holds most of them. In one that is sewn already, the pieces lie side by side.
    let later = design.seams.iter();
    let later =
        later.filter(|(name, s)| !sewn.contains(name.as_str()) && !s.kind.is_within_piece());
    let found = later.map(|(_, seam)| {
        let level = |i: &usize| {
            let holds = |l: &seamwright_model::Layer| l.runs.iter().any(|r| r.piece == pieces[*i]);
            seam.layers.iter().position(holds)
        };
        let at: Vec<Option<usize>> = held.iter().map(level).collect();
        (seam, at)
    });
    let shared = |at: &[Option<usize>]| at.iter().flatten().collect::<BTreeSet<_>>().len();
    let best = found.max_by_key(|(_, at)| shared(at));
    if let Some((seam, at)) = best.filter(|(_, at)| shared(at) > 1) {
        let known: Vec<usize> = at.iter().flatten().copied().collect();
        let is_reversed = known.first() > known.last();
        let side = |layer: &Option<usize>| match layer.map(|i| seam.layers[i].face) {
            Some(face) if is_reversed => other(face),
            Some(face) => face,
            None => Face::Up,
        };
        return at.iter().map(side).collect();
    }
    // The wrong side goes toward the batting.
    let is_loose = |i: usize| i < pieces.len() && !held.contains(&i);
    let is_backing = |i: usize| i == 0 && is_loose(i + 1);
    let side = |i: &usize| if is_backing(*i) { Face::Down } else { Face::Up };
    held.iter().map(side).collect()
}

fn bounds(design: &Design, piece: &str) -> Option<Rect> {
    let line = sewing_line(design.panel_of(piece)?);
    let points = line.iter().map(|p| Rect::from_points(*p, *p));
    points.reduce(|a, b| a.union(b))
}

/// Where a loose layer lies: as both panels are drawn when that is inside the other one, else in its
/// middle.
fn place(design: &Design, piece: &str, onto: &str) -> Vec2 {
    let (Some(own), Some(below)) = (bounds(design, piece), bounds(design, onto)) else {
        return Vec2::ZERO;
    };
    if below.inflate(1.0, 1.0).contains_rect(own) {
        Vec2::ZERO
    } else {
        below.center() - own.center()
    }
}

/// How far the loose layers of a stack stay behind the piece that they lie on, on its left, right,
/// lower, and upper side as it is drawn.
#[must_use]
pub fn left_bare<'a>(design: &Design, stack: &[StackLayer<'a>]) -> Vec<(&'a str, [f64; 4])> {
    let mut covered: Vec<(&str, Rect)> = Vec::new();
    for layer in stack {
        let Some((host, at)) = layer.on else { continue };
        let Some(own) = bounds(design, layer.piece).map(|r| r + at) else {
            continue;
        };
        match covered.iter_mut().find(|(piece, _)| *piece == host) {
            Some((_, all)) => *all = all.union(own),
            None => covered.push((host, own)),
        }
    }
    let gaps = covered.into_iter().filter_map(|(host, own)| {
        let all = bounds(design, host)?;
        let sides = [
            own.x0 - all.x0,
            all.x1 - own.x1,
            own.y0 - all.y0,
            all.y1 - own.y1,
        ];
        Some((host, sides.map(|gap| gap.max(0.0))))
    });
    gaps.collect()
}

/// The sides from [`left_bare`] in words, for those where more is bare than nobody would notice.
#[must_use]
pub fn bare_sides(gaps: [f64; 4]) -> Vec<(&'static str, f64)> {
    /// Batting is often cut a little smaller, so that it does not bulge in the corners.
    const SHORT_MM: f64 = 12.0;
    let names = ["left", "right", "bottom", "top"];
    let sides = names.into_iter().zip(gaps);
    sides.filter(|(_, gap)| *gap > SHORT_MM).collect()
}

/// What is wrong with a stack at this point of the work. `is_bare` is for batting that is smaller than
/// the work on purpose.
pub(crate) fn check(
    work: &Work,
    design: &Design,
    pieces: &[String],
    is_bare: bool,
) -> Vec<Diagnostic> {
    let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
    let layers = layers(design, &pieces, &work.sewn);
    let mut found = Vec::new();
    for (i, layer) in layers.iter().enumerate() {
        let Some((host, _)) = layer.on else { continue };
        if let Some(seam) = work.shuts_in(host) {
            let message = format!(
                "\"{}\" is laid on \"{host}\", but \"{seam}\" has closed the work around it, so that nothing gets inside any more",
                layer.piece
            );
            let help = format!(
                "stack it before sew(\"{seam}\"), or before close(\"{seam}\") to push it in through the opening"
            );
            found.push(Diagnostic::error(Code::StepOrder, message).with_help(help));
            continue;
        }
        let side = |l: &&StackLayer| l.side;
        let below = layers[..i].iter().rev().find(|l| l.side.is_some());
        let above = layers[i + 1..].iter().find(|l| l.side.is_some());
        let on_right = below.filter(|l| side(l) == Some(Face::Up));
        let under_right = above.filter(|l| side(l) == Some(Face::Down));
        if let Some(seen) = on_right.or(under_right) {
            let message = format!(
                "\"{}\" lies on the right side of \"{}\", so it is outside when the work is done",
                layer.piece, seen.piece
            );
            let help = format!(
                "it goes against a wrong side. The first name lies lowest: stack([{}, {}])",
                layer.piece, seen.piece
            );
            found.push(Diagnostic::warning(Code::Stacking, message).with_help(help));
        }
        found.extend(size(work, design, layer.piece, host));
    }
    if found.is_empty() && !is_bare {
        found.extend(too_short(work, design, &layers));
    }
    if found.is_empty() {
        found.extend(unlike(work, design, &layers, is_bare));
    }
    found
}

/// Batting that is as wide and as high as the piece it lies on, but has another outline, such as a
/// square on a round mat.
fn unlike(
    work: &Work,
    design: &Design,
    layers: &[StackLayer],
    is_bare: bool,
) -> Option<Diagnostic> {
    /// Rounded corners are cut or left bare by this much without a thought.
    const LOOSE_MM: f64 = 20.0;
    let hosts: BTreeSet<&str> = layers.iter().filter_map(|l| Some(l.on?.0)).collect();
    let line = |piece: &str| Some(sewing_line(design.panel_of(piece)?));
    hosts.into_iter().find_map(|host| {
        let on = || {
            let on = layers.iter().filter_map(|l| Some((l.piece, l.on?)));
            on.filter(|(_, (h, _))| *h == host)
                .map(|(piece, (_, at))| (piece, at))
        };
        if work.beside(host).len() > 1 {
            return None;
        }
        let below = design.panel_of(host)?;
        let over = on().filter_map(|(piece, at)| {
            let moved: Vec<Point> = line(piece)?.iter().map(|p| *p + at).collect();
            Some((piece, reach_outside(below, &moved)))
        });
        let (first, over) = over.max_by(|a, b| a.1.total_cmp(&b.1))?;
        let bare = |p: &Point| {
            let from = |(piece, at): (&str, Vec2)| {
                let panel = design.panel_of(piece);
                panel.map_or(f64::INFINITY, |panel| reach_outside(panel, &[*p - at]))
            };
            on().map(from).fold(f64::INFINITY, f64::min)
        };
        let bare = line(host)?.iter().map(bare).fold(0.0, f64::max);
        let what = if over > allowance(design, host) + LOOSE_MM {
            format!("reaches up to {over:.0} mm over the edge of \"{host}\"")
        } else if bare > LOOSE_MM && !is_bare {
            format!("leaves up to {bare:.0} mm at the edge of \"{host}\" bare")
        } else {
            return None;
        };
        let message = format!("\"{first}\" has another outline, and {what}");
        Some(Diagnostic::warning(Code::Stacking, message).with_help(
            "cut the batting by the same outline: a panel of the same shape, in the batting",
        ))
    })
}

/// The widest allowance of a piece in its seams.
fn allowance(design: &Design, piece: &str) -> f64 {
    let seams = design.seams.values().flat_map(|s| &s.layers);
    let here = seams.filter(|l| l.runs.iter().any(|r| r.piece == piece));
    here.map(|l| l.allowance_mm).fold(0.0, f64::max)
}

/// Batting that does not reach the edges of the work.
fn too_short(work: &Work, design: &Design, layers: &[StackLayer]) -> Vec<Diagnostic> {
    let is_alone = |host: &&str| work.beside(host).len() < 2;
    let gaps = left_bare(design, layers).into_iter();
    let gaps = gaps.filter(|(host, _)| is_alone(host));
    let told = gaps.filter_map(|(host, gaps)| {
        let sides = bare_sides(gaps);
        let names = sides.iter().map(|(side, mm)| format!("{mm:.0} mm at the {side}"));
        let names: Vec<String> = names.collect();
        let laid = layers.iter().filter(|l| l.on.is_some_and(|(h, _)| h == host));
        let laid: Vec<String> = laid.map(|l| format!("\"{}\"", l.piece)).collect();
        let verb = if laid.len() == 1 { "leaves" } else { "leave" };
        (!sides.is_empty()).then(|| {
            let message = format!(
                "{} {verb} {} of \"{host}\" bare",
                laid.join(" and "),
                names.join(" and ")
            );
            Diagnostic::warning(Code::Stacking, message).with_help(
                "make the batting as large as the finished work, or list parts that lie side by side in one stack(). Where a part stays without it, say which: stack([...], bare_for = \"the flap\")",
            )
        })
    });
    told.collect()
}

/// A loose layer that is larger than what it lies on, or that covers hardly any of it.
fn size(work: &Work, design: &Design, piece: &str, host: &str) -> Option<Diagnostic> {
    /// Batting that reaches this far beyond the cut edge is trimmed without a thought.
    const OVER_MM: f64 = 5.0;
    /// With less than this share of the other piece, it can lie in many places.
    const SMALL: f64 = 0.1;
    let area = |name: &str| {
        let panel = design.panel_of(name);
        panel.map_or(0.0, |p| signed_area(&sewing_line(p)).abs())
    };
    // Pieces that are joined already lie beside each other under one layer.
    let beside: Vec<&str> = work.beside(host);
    let whole: f64 = beside.iter().map(|p| area(p)).sum();
    let (own, below) = (bounds(design, piece)?, bounds(design, host)?);
    let room = 2.0 * (allowance(design, host) + OVER_MM);
    let fits = |wide: f64, high: f64| own.width() <= wide + room && own.height() <= high + room;
    let sizes = |r: Rect| format!("{:.0} x {:.0} mm", r.width(), r.height());
    let (wide, high) = (below.width(), below.height());
    let is_over = if beside.len() > 1 {
        area(piece) > whole * (1.0 + SMALL) + room * (wide + high)
    } else {
        !fits(wide, high)
    };
    if is_over {
        let message = format!(
            "\"{piece}\" is {}, and \"{host}\", on which it is laid, {}",
            sizes(own),
            sizes(below)
        );
        let help = if beside.len() < 2 && fits(high, wide) {
            "turn the panel by 90 degrees: a layer lies as its panel is drawn"
        } else {
            "make both alike. A layer that no seam holds is cut to the finished size, or is made a layer of the seam"
        };
        return Some(Diagnostic::warning(Code::Stacking, message).with_help(help));
    }
    let share = area(piece) / whole.max(1e-9);
    (share < SMALL).then(|| {
        let message = format!(
            "\"{piece}\" covers {:.0} percent of \"{host}\", and the step does not say where it lies",
            (100.0 * share).max(1.0)
        );
        let help = format!(
            "give it the size of \"{host}\", or say where it goes: sew_on({piece}, onto = {host}, at = (4 * cm, 2 * cm), edges = [...])"
        );
        Diagnostic::warning(Code::Stacking, message).with_help(help)
    })
}
